use std::collections::HashMap;
use std::io::Read;

use base64::prelude::{Engine, BASE64_STANDARD};

use crate::{Error, Refusal, Result};

const LONGEST: u64 = 64 * 1024;

pub struct Answer {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    pub rest: Vec<u8>,
}

impl Answer {
    pub fn bytes(&self, header: &str) -> Option<Vec<u8>> {
        BASE64_STANDARD.decode(self.headers.get(header)?).ok()
    }

    pub fn refusal(&self) -> Refusal {
        let reason = self.headers.get("rp-application-reason").and_then(|v| u32::from_str_radix(v, 16).ok());
        Refusal::new(self.status, reason)
    }
}

pub fn read_answer(stream: &mut impl Read) -> Result<Answer> {
    let mut stream = stream.take(LONGEST);
    let mut data = Vec::new();
    let mut part = [0; 2048];
    let end = loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        more(&mut stream, &mut part, &mut data)?;
    };
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.strip_prefix("HTTP/1.")?.split(' ').nth(1)?.parse().ok())
        .ok_or(Error::Answer("no status"))?;
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = data.split_off(end + 4);
    while body.len() < length {
        more(&mut stream, &mut part, &mut body)?;
    }
    let rest = body.split_off(length);
    Ok(Answer { status, headers, body, rest })
}

fn more(stream: &mut impl Read, part: &mut [u8], data: &mut Vec<u8>) -> Result<()> {
    match stream.read(part)? {
        0 => Err(Error::Answer("it ended early")),
        length => {
            data.extend_from_slice(&part[..length]);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_answers_that_arrive_in_parts() {
        struct Slow(Vec<u8>);
        impl Read for Slow {
            fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                to[0] = self.0.remove(0);
                Ok(1)
            }
        }
        let text =
            b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason:80108b02\r\ncontent-length: 3\r\n\r\nabcdef";
        let read = read_answer(&mut Slow(text.to_vec())).unwrap();
        assert_eq!((read.status, read.refusal()), (403, Refusal::WrongAccount));
        assert_eq!((read.body.as_slice(), read.rest.as_slice()), (&b"abc"[..], &b""[..]));
        let read = read_answer(&mut &b"HTTP/1.1 200 OK\r\nRP-Nonce: AAEC\r\n\r\nmore"[..]).unwrap();
        assert_eq!((read.bytes("rp-nonce"), read.rest.as_slice()), (Some(vec![0, 1, 2]), &b"more"[..]));
        assert_eq!(read.bytes("other"), None);
        for text in
            ["", "HTTP/1.1 200 OK\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc", "nonsense\r\n\r\n"]
        {
            assert!(matches!(read_answer(&mut Slow(text.into())), Err(Error::Answer(_))), "{text:?}");
        }
    }
}
