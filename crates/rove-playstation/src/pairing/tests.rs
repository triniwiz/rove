use std::net::{Ipv4Addr, TcpListener};

use super::*;

const NONCE: [u8; 16] = *b"0123456789abcdef";
const ACCOUNT: AccountId = AccountId(0x0123_4567_89ab_cdef);
const FIELDS: &str = "AP-Ssid: 001122\r\nPS5-Mac: 0a0b0c0d0e0f\r\nPS5-RegistKey: 3161326233633464\r\n\
    PS5-Nickname: Den: TV\r\nRP-KeyType: 2\r\nRP-Key: f0e1d2c3b4a5968778695a4b3c2d1e0f\r\n";

fn values() -> Values {
    Values {
        sign_in: None,
        client_type: "test-client".into(),
        vector_key: [7; 16],
        register_key: std::array::from_fn(|i| (i * 31 % 251) as u8),
        register_nonce: std::array::from_fn(|i| (i * 17 % 241) as u8),
    }
}

fn answer(status: u16, reason: Option<u32>, body: Vec<u8>) -> Answer {
    Answer { status, reason, body }
}

struct Received {
    nonce: [u8; 16],
    key: Key,
    text: String,
}

fn open(values: &Values, code: u32, body: &[u8]) -> Received {
    let hidden = [&body[0x191..0x199], &body[0xc7..0xcf]].concat();
    let nonce = std::array::from_fn(|i| {
        hidden[i].wrapping_add(45).wrapping_sub(i as u8) ^ values.register_nonce[32 * i + 8]
    });
    let mut key: Key = std::array::from_fn(|i| values.register_key[32 * i + 1]);
    let end = u32::from_be_bytes(key[12..].try_into().unwrap()) ^ code;
    key[12..].copy_from_slice(&end.to_be_bytes());
    let mut text = body[480..].to_vec();
    decrypt(&key, initial_vector(&values.vector_key, &nonce, 0), &mut text);
    Received { nonce, key, text: String::from_utf8_lossy(&text).into_owned() }
}

fn console(code: u32) -> SocketAddr {
    let (requests, search) = loop {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        if let Ok(udp) = UdpSocket::bind(tcp.local_addr().unwrap()) {
            break (tcp, udp);
        }
    };
    let address = requests.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut data = [0; 16];
        while let Ok((length, app)) = search.recv_from(&mut data) {
            assert_eq!(&data[..length], b"SRC3");
            search.send_to(b"noise", app).unwrap();
            search.send_to(b"RES3\0", app).unwrap();
        }
    });
    std::thread::spawn(move || {
        let (mut app, _) = requests.accept().unwrap();
        let mut data = Vec::new();
        let mut part = [0; 100];
        let body = loop {
            let length = app.read(&mut part).unwrap();
            data.extend_from_slice(&part[..length]);
            let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
            let head = std::str::from_utf8(&data[..end]).unwrap();
            assert!(head.starts_with("POST /sie/ps5/rp/sess/rgst HTTP/1.1\r\n"));
            let size: usize =
                head.split("Content-Length: ").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
            if data.len() >= end + 4 + size {
                break data[end + 4..].to_vec();
            }
        };
        let request = open(&values(), code, &body);
        if request.text != "Client-Type: test-client\r\nNp-AccountId: 782riWdFIwE=\r\n" {
            app.write_all(b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: 80108b09\r\n\r\n").unwrap();
            return;
        }
        let mut body = FIELDS.as_bytes().to_vec();
        encrypt(&request.key, initial_vector(&[7; 16], &request.nonce, 0), &mut body);
        write!(app, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
        for part in body.chunks(50) {
            app.write_all(part).unwrap();
            app.flush().unwrap();
        }
    });
    address
}

#[test]
fn pairs_with_a_console() {
    let pairing = pair_at(console(1_234_567), ACCOUNT, "0123 4567".parse().unwrap(), &values()).unwrap();
    assert_eq!((pairing.id.as_str(), pairing.name.as_str()), ("0A0B0C0D0E0F", "Den: TV"));
    assert_eq!(&pairing.registration, b"1a2b3c4d\0\0\0\0\0\0\0\0");
    assert_eq!(hex::encode(&pairing.secret), "f0e1d2c3b4a5968778695a4b3c2d1e0f");
    let stored = serde_json::to_string(&pairing).unwrap();
    assert_eq!(serde_json::from_str::<Pairing>(&stored).unwrap(), pairing);
    assert!(!format!("{pairing:?}").contains("f0e1"));
}

#[test]
fn says_when_the_code_is_wrong() {
    let error = pair_at(console(1_234_567), ACCOUNT, "76543210".parse().unwrap(), &values()).unwrap_err();
    assert!(matches!(error, Error::Refused(Refusal::WrongCode)), "{error}");
}

#[test]
fn says_when_no_code_is_shown() {
    let closed = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
    let error = pair_at(closed, ACCOUNT, Code(1), &values()).unwrap_err();
    assert!(matches!(error, Error::NotLinking), "{error}");
}

#[test]
fn refuses_broken_answers() {
    let values = values();
    let exchange = Exchange::new(&values, NONCE, Code(1), &FILLER);
    let sealed = |text: &str| {
        let mut body = text.as_bytes().to_vec();
        encrypt(&exchange.key, exchange.vector, &mut body);
        body
    };
    assert!(exchange.answer(answer(200, None, sealed(FIELDS))).is_ok());
    for (from, to) in [
        ("PS5-RegistKey: 3161326233633464", "PS5-RegistKey: 31613"),
        ("PS5-RegistKey", "Other"),
        ("PS5-Mac: 0a0b0c0d0e0f", "PS5-Mac: 0a"),
        ("RP-Key: f0e1", "RP-Key: f0"),
    ] {
        let result = exchange.answer(answer(200, None, sealed(&FIELDS.replace(from, to))));
        assert!(matches!(result, Err(Error::Answer(_))), "{from}");
    }
    assert!(matches!(exchange.answer(answer(200, None, vec![0; 200])), Err(Error::Answer(_))));
    for (reason, expected) in [(0x8010_8b02, Refusal::WrongAccount), (0x8010_8b10, Refusal::Busy)] {
        let result = exchange.answer(answer(403, Some(reason), Vec::new()));
        assert!(matches!(result, Err(Error::Refused(r)) if r == expected));
    }
}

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
    let text = b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason:80108b02\r\ncontent-length: 3\r\n\r\nabcdef";
    let read = read_answer(Slow(text.to_vec())).unwrap();
    assert_eq!((read.status, read.reason, read.body.as_slice()), (403, Some(0x8010_8b02), &b"abc"[..]));
    for text in
        ["", "HTTP/1.1 200 OK\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc", "nonsense\r\n\r\n"]
    {
        assert!(matches!(read_answer(Slow(text.into())), Err(Error::Answer(_))), "{text:?}");
    }
}

#[test]
fn reads_account_ids_and_codes() {
    assert_eq!("81985529216486895".parse::<AccountId>().unwrap(), ACCOUNT);
    assert_eq!(" 782riWdFIwE=\n".parse::<AccountId>().unwrap(), ACCOUNT);
    assert_eq!(ACCOUNT.to_string(), "782riWdFIwE=");
    for wrong in ["", "MyOnlineName", "-5", "AAAA", "99999999999999999999999"] {
        assert!(wrong.parse::<AccountId>().is_err(), "{wrong}");
    }
    assert_eq!("0000-0042".parse::<Code>().unwrap(), Code(42));
    for wrong in ["1234567", "123456789", "1234567a", "+1234567"] {
        assert!(wrong.parse::<Code>().is_err(), "{wrong}");
    }
}
