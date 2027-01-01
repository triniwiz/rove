use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::prelude::{Engine, BASE64_STANDARD};

use rove_core::VideoCodec;

use crate::answer::{read_answer, Answer};
use crate::crypto::{decrypt, encrypt, initial_vector, Key};
use crate::pairing::Pairing;
use crate::stream::random;
use crate::{hex, Error, Refusal, Result, Values};

const PORT: u16 = 9295;
const WAIT: Duration = Duration::from_secs(5);
const STARTING: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(30);
const LONGEST_MESSAGE: usize = 64 * 1024;
const DEVICE: [u8; 10] = [0x00, 0x18, 0, 0, 0, 0x07, 0x00, 0x40, 0x00, 0x80];

const DISPLAY: u16 = 0x01;
const DUALSENSE: u16 = 0x11;
const DUALSENSE_FEATURES: u16 = 0x13;
const PIN_WANTED: u16 = 0x04;
const PIN_RESULT: u16 = 0x05;
const HOME: u16 = 0x14;
const SESSION_ID: u16 = 0x33;
const REST: u16 = 0x50;
const HEARTBEAT: u16 = 0xfe;
const HEARTBEAT_REPLY: u16 = 0x1fe;
const PIN: u16 = 0x8004;

const DUALSENSE_DETAILS: [u8; 16] =
    [0xa0, 0xab, 0x51, 0xbd, 0xd1, 0x7e, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Ready(String),
    PinWanted { wrong: bool },
    Hidden(bool),
}

#[derive(Clone)]
pub(crate) struct Keys {
    vector_key: Key,
    nonce: [u8; 16],
    pub(crate) key: Key,
}

impl Keys {
    fn new(values: &Values, pairing: &Pairing, nonce: [u8; 16]) -> Self {
        let nonce_row = usize::from(nonce[0] / 8) * 16;
        let key_row = usize::from(nonce[7] / 8) * 16;
        Self {
            vector_key: values.vector_key,
            nonce: std::array::from_fn(|i| {
                nonce[i].wrapping_sub(45 + i as u8) ^ values.session_nonce[nonce_row + i]
            }),
            key: std::array::from_fn(|i| {
                pairing.secret[i].wrapping_add(24 + i as u8) ^ nonce[i] ^ values.session_key[key_row + i]
            }),
        }
    }
}

impl Keys {
    pub(crate) fn first_vector(&self) -> [u8; 16] {
        initial_vector(&self.vector_key, &self.nonce, 0)
    }
}

struct Direction {
    keys: Keys,
    counter: u64,
}

impl Direction {
    fn new(keys: &Keys) -> Self {
        Self { keys: keys.clone(), counter: 0 }
    }

    fn vector(&mut self) -> [u8; 16] {
        let vector = initial_vector(&self.keys.vector_key, &self.keys.nonce, self.counter);
        self.counter += 1;
        vector
    }

    fn seal(&mut self, data: &[u8]) -> Vec<u8> {
        let mut data = data.to_vec();
        if !data.is_empty() {
            let vector = self.vector();
            encrypt(&self.keys.key, vector, &mut data);
        }
        data
    }

    fn open(&mut self, mut data: Vec<u8>) -> Vec<u8> {
        if !data.is_empty() {
            let vector = self.vector();
            decrypt(&self.keys.key, vector, &mut data);
        }
        data
    }

    fn message(&mut self, kind: u16, payload: &[u8]) -> Vec<u8> {
        let payload = self.seal(payload);
        let mut message = (payload.len() as u32).to_be_bytes().to_vec();
        message.extend(kind.to_be_bytes());
        message.extend([0; 2]);
        message.extend(payload);
        message
    }
}

fn take_message(data: &mut Vec<u8>) -> Result<Option<(u16, Vec<u8>)>> {
    if data.len() < 8 {
        return Ok(None);
    }
    let length = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if length > LONGEST_MESSAGE {
        return Err(Error::Answer("a message is too long"));
    }
    if data.len() < 8 + length {
        return Ok(None);
    }
    let kind = u16::from_be_bytes([data[4], data[5]]);
    let rest = data.split_off(8 + length);
    let payload = std::mem::replace(data, rest).split_off(8);
    Ok(Some((kind, payload)))
}

struct Writer {
    stream: TcpStream,
    direction: Direction,
}

#[derive(Clone)]
pub struct Controls(Arc<Mutex<Writer>>);

impl Controls {
    pub fn answer_pin(&self, pin: &str) -> Result<()> {
        self.send(PIN, pin.as_bytes())
    }

    pub fn home(&self) -> Result<()> {
        let mut payload = [0; 16];
        payload[1] = 0xff;
        self.send(HOME, &payload)
    }

    pub(crate) fn dualsense(&self) -> Result<()> {
        self.send(DUALSENSE_FEATURES, &[0, 0x40, 0])?;
        self.send(DUALSENSE, &DUALSENSE_DETAILS)
    }

    pub fn rest(&self) -> Result<()> {
        self.send(REST, &[])
    }

    pub fn close(&self) {
        let writer = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.stream.shutdown(Shutdown::Both);
    }

    fn send(&self, kind: u16, payload: &[u8]) -> Result<()> {
        let mut writer = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let message = writer.direction.message(kind, payload);
        Ok(writer.stream.write_all(&message)?)
    }
}

pub struct Session {
    stream: TcpStream,
    incoming: Direction,
    unread: Vec<u8>,
    controls: Controls,
    ready: bool,
    asking: bool,
    until: Instant,
}

impl Session {
    pub fn open(address: IpAddr, pairing: &Pairing, codec: VideoCodec, values: &Values) -> Result<Self> {
        Self::open_at((address, PORT).into(), pairing, codec, values)
    }

    pub fn open_at(
        console: SocketAddr,
        pairing: &Pairing,
        codec: VideoCodec,
        values: &Values,
    ) -> Result<Self> {
        let mut stream = connect(console)?;
        write!(
            stream,
            "GET /sie/ps5/rp/sess/init HTTP/1.1\r\nHost: {console}\r\nUser-Agent: remoteplay Windows\r\n\
             Connection: close\r\nContent-Length: 0\r\nRP-Registkey: {}\r\nRp-Version: 1.0\r\n\r\n",
            hex::encode(pairing.registration_text())
        )?;
        let nonce = accepted(read_answer(&mut stream)?)?
            .bytes("rp-nonce")
            .and_then(|nonce| nonce.try_into().ok())
            .ok_or(Error::Answer("no nonce"))?;
        drop(stream);

        let keys = Keys::new(values, pairing, nonce);
        let mut device = [0; 32];
        device[..10].copy_from_slice(&DEVICE);
        random(&mut device[10..26])?;
        let mut outgoing = Direction::new(&keys);
        let request = control_request(console, pairing, codec, &device, &mut outgoing);
        let mut stream = connect(console)?;
        stream.write_all(request.as_bytes())?;
        let answer = accepted(read_answer(&mut stream)?)?;
        let mut incoming = Direction::new(&keys);
        if let Some(model) = answer.bytes("rp-server-type") {
            let model = incoming.open(model);
            log::debug!("console type {:?}", model.first());
        }
        let writer = Writer { stream: stream.try_clone()?, direction: outgoing };
        Ok(Self {
            stream,
            incoming,
            unread: answer.rest,
            controls: Controls(Arc::new(Mutex::new(writer))),
            ready: false,
            asking: false,
            until: Instant::now() + STARTING,
        })
    }

    pub(crate) fn keys(&self) -> Keys {
        self.incoming.keys.clone()
    }

    pub fn controls(&self) -> Controls {
        self.controls.clone()
    }

    pub fn next_event(&mut self) -> Result<Option<Event>> {
        let mut part = [0; 2048];
        loop {
            while let Some((kind, payload)) = take_message(&mut self.unread)? {
                let payload = self.incoming.open(payload);
                if self.ready || self.asking {
                    self.until = Instant::now() + SILENCE;
                }
                if let Some(event) = self.handle(kind, &payload)? {
                    return Ok(Some(event));
                }
            }
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Silent);
            }
            self.stream.set_read_timeout(Some(left))?;
            match self.stream.read(&mut part) {
                Ok(0) => return Ok(None),
                Ok(length) => self.unread.extend_from_slice(&part[..length]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted) => {
                    return Ok(None)
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn handle(&mut self, kind: u16, payload: &[u8]) -> Result<Option<Event>> {
        log::debug!("message {kind:#06x}, {} bytes", payload.len());
        Ok(match kind {
            HEARTBEAT => {
                self.controls.send(HEARTBEAT_REPLY, &[])?;
                None
            }
            SESSION_ID if !self.ready => {
                self.ready = true;
                self.asking = false;
                self.until = Instant::now() + SILENCE;
                Some(Event::Ready(session_id(payload)?))
            }
            PIN_WANTED => self.ask_pin(false),
            PIN_RESULT if payload.first() == Some(&0) => {
                self.asking = false;
                self.until = Instant::now() + STARTING;
                None
            }
            PIN_RESULT => self.ask_pin(true),
            DISPLAY => payload.first().map(|&hidden| Event::Hidden(hidden != 0)),
            _ => None,
        })
    }

    fn ask_pin(&mut self, wrong: bool) -> Option<Event> {
        self.asking = true;
        self.until = Instant::now() + SILENCE;
        Some(Event::PinWanted { wrong })
    }
}

fn connect(console: SocketAddr) -> Result<TcpStream> {
    let until = Instant::now() + WAIT;
    let stream = loop {
        match TcpStream::connect_timeout(&console, WAIT) {
            Ok(stream) => break stream,
            Err(e) if e.kind() != ErrorKind::ConnectionRefused => return Err(e.into()),
            Err(_) if Instant::now() >= until => return Err(Error::TurnedOff),
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

fn accepted(answer: Answer) -> Result<Answer> {
    if answer.status == 200 {
        return Ok(answer);
    }
    Err(match answer.refusal() {
        Refusal::WrongCode | Refusal::WrongAccount => Error::NotPaired,
        refusal => Error::Refused(refusal),
    })
}

fn control_request(
    console: SocketAddr,
    pairing: &Pairing,
    codec: VideoCodec,
    device: &[u8; 32],
    outgoing: &mut Direction,
) -> String {
    let mut sealed = |data: &[u8]| BASE64_STANDARD.encode(outgoing.seal(data));
    let registration = sealed(&pairing.registration);
    let device = sealed(device);
    let system = sealed(b"Win10.0.0\0");
    let bitrate = sealed(&[0; 4]);
    let codec: u32 = match codec {
        VideoCodec::H264 => 1,
        VideoCodec::H265 => 2,
    };
    let codec = sealed(&codec.to_le_bytes());
    format!(
        "GET /sie/ps5/rp/sess/ctrl HTTP/1.1\r\nHost: {console}\r\nUser-Agent: remoteplay Windows\r\n\
         Connection: keep-alive\r\nContent-Length: 0\r\nRP-Auth: {registration}\r\nRP-Version: 1.0\r\n\
         RP-Did: {device}\r\nRP-ControllerType: 3\r\nRP-ClientType: 11\r\nRP-OSType: {system}\r\n\
         RP-ConPath: 1\r\nRP-StartBitrate: {bitrate}\r\nRP-StreamingType: {codec}\r\n\r\n"
    )
}

fn session_id(payload: &[u8]) -> Result<String> {
    if let Some((&length, text)) = payload.split_first() {
        if usize::from(length) == text.len() && length > 0 && text.iter().all(u8::is_ascii_alphanumeric) {
            return Ok(String::from_utf8_lossy(text).into_owned());
        }
    }
    let mut own = [0; 48];
    random(&mut own)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    Ok(format!("{now}{}", BASE64_STANDARD.encode(own)))
}

#[cfg(test)]
mod tests;
