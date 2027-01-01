use std::collections::HashMap;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::str::FromStr;
use std::time::{Duration, Instant};

use base64::prelude::{Engine, BASE64_STANDARD};
use serde::{Deserialize, Serialize};

use crate::crypto::{decrypt, encrypt, initial_vector, Key};
use crate::{hex, Error, Refusal, Result, Values};

const PORT: u16 = 9295;
const WAIT: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(100);
const LONGEST_ANSWER: u64 = 64 * 1024;
const FILLER: [u8; 480] = [b'A'; 480];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountId(pub u64);

impl FromStr for AccountId {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let text = text.trim();
        if let Ok(number) = text.parse() {
            return Ok(Self(number));
        }
        let bytes = BASE64_STANDARD.decode(text).map_err(|_| Error::AccountId)?;
        Ok(Self(u64::from_le_bytes(bytes.try_into().map_err(|_| Error::AccountId)?)))
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&BASE64_STANDARD.encode(self.0.to_le_bytes()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code(u32);

impl FromStr for Code {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let digits: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::Code);
        }
        digits.parse().map(Self).map_err(|_| Error::Code)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    pub id: String,
    pub name: String,
    #[serde(with = "hex")]
    pub registration: [u8; 16],
    #[serde(with = "hex")]
    pub secret: [u8; 16],
}

impl fmt::Debug for Pairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pairing").field("id", &self.id).field("name", &self.name).finish_non_exhaustive()
    }
}

pub fn pair(address: IpAddr, account: AccountId, code: Code, values: &Values) -> Result<Pairing> {
    pair_at((address, PORT).into(), account, code, values)
}

pub fn pair_at(console: SocketAddr, account: AccountId, code: Code, values: &Values) -> Result<Pairing> {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|e| std::io::Error::other(e.to_string()))?;
    let exchange = Exchange::new(values, nonce, code, &FILLER);
    wait_for_link_screen(console)?;
    std::thread::sleep(PAUSE);
    let mut body = exchange.request(values, account);
    let mut request = format!(
        "POST /sie/ps5/rp/sess/rgst HTTP/1.1\r\n HTTP/1.1\r\nHOST: 10.0.2.15\r\n\
         User-Agent: remoteplay Windows\r\nConnection: close\r\nContent-Length: {}\r\nRP-Version: 1.0\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.append(&mut body);
    let mut stream = TcpStream::connect_timeout(&console, WAIT)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    stream.write_all(&request)?;
    exchange.answer(read_answer(stream)?)
}

fn wait_for_link_screen(console: SocketAddr) -> Result<()> {
    let any: SocketAddr = if console.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0u16; 8], 0).into() };
    let socket = UdpSocket::bind(any)?;
    socket.connect(console)?;
    let until = Instant::now() + WAIT;
    let mut answer = [0; 64];
    while Instant::now() < until {
        socket.set_read_timeout(Some(Duration::from_millis(500)))?;
        let result = socket.send(b"SRC3").and_then(|_| socket.recv(&mut answer));
        match result {
            Ok(length) if answer[..length].starts_with(b"RES3") => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset) => {
                return Err(Error::NotLinking)
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::NotLinking)
}

struct Answer {
    status: u16,
    reason: Option<u32>,
    body: Vec<u8>,
}

fn read_answer(stream: impl Read) -> Result<Answer> {
    let mut stream = stream.take(LONGEST_ANSWER);
    let mut data = Vec::new();
    let mut part = [0; 2048];
    loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..end]).into_owned();
            let mut lines = head.split("\r\n");
            let status = lines
                .next()
                .and_then(|line| line.strip_prefix("HTTP/1.")?.split(' ').nth(1)?.parse().ok())
                .ok_or(Error::Answer("no status"))?;
            let headers: HashMap<String, &str> = lines
                .filter_map(|line| line.split_once(':'))
                .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
                .collect();
            let length = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
            let body = &data[end + 4..];
            if body.len() >= length {
                let reason =
                    headers.get("rp-application-reason").and_then(|v| u32::from_str_radix(v, 16).ok());
                return Ok(Answer { status, reason, body: body[..length].to_vec() });
            }
        }
        match stream.read(&mut part)? {
            0 => return Err(Error::Answer("it ended early")),
            length => data.extend_from_slice(&part[..length]),
        }
    }
}

struct Exchange {
    key: Key,
    vector: [u8; 16],
    filler: [u8; 480],
}

impl Exchange {
    fn new(values: &Values, nonce: [u8; 16], code: Code, filler: &[u8; 480]) -> Self {
        let key_column = usize::from(filler[0x18d] % 32);
        let nonce_column = usize::from(filler[0] / 8);
        let mut key: Key = std::array::from_fn(|i| values.register_key[32 * i + key_column]);
        for (byte, part) in key[12..].iter_mut().zip(code.0.to_be_bytes()) {
            *byte ^= part;
        }
        let hidden: [u8; 16] = std::array::from_fn(|i| {
            (nonce[i] ^ values.register_nonce[32 * i + nonce_column]).wrapping_add(i as u8).wrapping_sub(45)
        });
        let mut filler = *filler;
        filler[0xc7..0xcf].copy_from_slice(&hidden[8..]);
        filler[0x191..0x199].copy_from_slice(&hidden[..8]);
        Self { key, vector: initial_vector(&values.vector_key, &nonce, 0), filler }
    }

    fn request(&self, values: &Values, account: AccountId) -> Vec<u8> {
        let mut secret =
            format!("Client-Type: {}\r\nNp-AccountId: {account}\r\n", values.client_type).into_bytes();
        encrypt(&self.key, self.vector, &mut secret);
        [&self.filler[..], &secret].concat()
    }

    fn answer(&self, answer: Answer) -> Result<Pairing> {
        if answer.status != 200 {
            return Err(Error::Refused(Refusal::new(answer.status, answer.reason)));
        }
        let mut text = answer.body;
        decrypt(&self.key, self.vector, &mut text);
        let text = String::from_utf8(text).map_err(|_| Error::Answer("it can't be decrypted"))?;
        let fields: HashMap<&str, &str> =
            text.lines().filter_map(|line| line.split_once(':')).map(|(k, v)| (k.trim(), v.trim())).collect();
        let field = |name| fields.get(name).copied();
        let mut registration = hex::decode(field("PS5-RegistKey").ok_or(Error::Answer("no registration"))?)
            .filter(|key| !key.is_empty() && key.len() <= 16)
            .ok_or(Error::Answer("the registration is malformed"))?;
        registration.resize(16, 0);
        let id = field("PS5-Mac")
            .filter(|mac| hex::decode_array::<6>(mac).is_some())
            .ok_or(Error::Answer("no console ID"))?
            .to_ascii_uppercase();
        Ok(Pairing {
            name: field("PS5-Nickname").filter(|n| !n.is_empty()).unwrap_or("PlayStation 5").to_owned(),
            registration: registration.try_into().expect("16 bytes"),
            secret: field("RP-Key").and_then(hex::decode_array).ok_or(Error::Answer("no secret"))?,
            id,
        })
    }
}

#[cfg(test)]
mod tests;
