use std::net::{Ipv4Addr, TcpListener};

use super::*;
use crate::values::made_up;

const NONCE: [u8; 16] = *b"0123456789abcdef";
const ID: &str = "1700000000ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ab";

fn pairing() -> Pairing {
    Pairing {
        id: "0A0B0C0D0E0F".into(),
        name: "Den".into(),
        registration: *b"1a2b3c4d\0\0\0\0\0\0\0\0",
        secret: *b"fedcba9876543210",
    }
}

fn head(app: &mut TcpStream) -> String {
    let mut data = Vec::new();
    while !data.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        app.read_exact(&mut byte).unwrap();
        data.push(byte[0]);
    }
    String::from_utf8(data).unwrap()
}

struct Console {
    app: TcpStream,
    unread: Vec<u8>,
    incoming: Direction,
    outgoing: Direction,
}

impl Console {
    fn send(&mut self, kind: u16, payload: &[u8]) {
        let message = self.outgoing.message(kind, payload);
        for part in message.chunks(5) {
            self.app.write_all(part).unwrap();
        }
    }

    fn receive(&mut self) -> (u16, Vec<u8>) {
        loop {
            if let Some((kind, payload)) = take_message(&mut self.unread).unwrap() {
                return (kind, self.incoming.open(payload));
            }
            let mut part = [0; 64];
            let length = self.app.read(&mut part).unwrap();
            assert_ne!(length, 0);
            self.unread.extend_from_slice(&part[..length]);
        }
    }
}

fn console(play: impl FnOnce(Console) + Send + 'static) -> SocketAddr {
    let requests = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = requests.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut app, _) = requests.accept().unwrap();
        let request = head(&mut app);
        assert!(request.starts_with("GET /sie/ps5/rp/sess/init HTTP/1.1\r\n"));
        assert!(request.contains("\r\nRP-Registkey: 3161326233633464\r\n"));
        write!(app, "HTTP/1.1 200 OK\r\nRP-Nonce: {}\r\n\r\n", BASE64_STANDARD.encode(NONCE)).unwrap();
        drop(app);

        let (mut app, _) = requests.accept().unwrap();
        let request = head(&mut app);
        assert!(request.starts_with("GET /sie/ps5/rp/sess/ctrl HTTP/1.1\r\n"));
        let keys = Keys::new(&made_up(), &pairing(), NONCE);
        let mut incoming = Direction::new(&keys);
        let mut header = |name: &str| {
            let value = request.split(&format!("\r\n{name}: ")).nth(1).unwrap().lines().next().unwrap();
            incoming.open(BASE64_STANDARD.decode(value).unwrap())
        };
        assert_eq!(header("RP-Auth"), pairing().registration);
        let device = header("RP-Did");
        assert_eq!((&device[..10], &device[26..], device.len()), (&DEVICE[..], &[0; 6][..], 32));
        assert_eq!(header("RP-OSType"), b"Win10.0.0\0");
        assert_eq!(header("RP-StartBitrate"), [0; 4]);
        assert_eq!(header("RP-StreamingType"), [2, 0, 0, 0]);
        let mut outgoing = Direction::new(&keys);
        let model = BASE64_STANDARD.encode(outgoing.seal(&[2; 16]));
        let mut answer = format!("HTTP/1.1 200 OK\r\nRP-Server-Type: {model}\r\n\r\n").into_bytes();
        answer.extend(outgoing.message(HEARTBEAT, &[]));
        app.write_all(&answer).unwrap();
        play(Console { app, unread: Vec::new(), incoming, outgoing });
    });
    address
}

fn open(address: SocketAddr) -> Result<Session> {
    Session::open_at(address, &pairing(), VideoCodec::H265, &made_up())
}

fn sent_id() -> Vec<u8> {
    [&[ID.len() as u8], ID.as_bytes()].concat()
}

#[test]
fn opens_a_session() {
    let mut session = open(console(|mut console| {
        assert_eq!(console.receive(), (HEARTBEAT_REPLY, Vec::new()));
        console.send(0x0999, b"something new");
        console.send(SESSION_ID, &sent_id());
        console.send(DISPLAY, &[1, 0]);
        assert_eq!(console.receive(), (HOME, [&[0, 0xff][..], &[0; 14]].concat()));
        assert_eq!(console.receive(), (REST, Vec::new()));
    }))
    .unwrap();
    assert_eq!(session.next_event().unwrap(), Some(Event::Ready(ID.into())));
    assert_eq!(session.next_event().unwrap(), Some(Event::Hidden(true)));
    session.controls().home().unwrap();
    session.controls().rest().unwrap();
    assert_eq!(session.next_event().unwrap(), None);
}

#[test]
fn asks_for_the_pin() {
    let mut session = open(console(|mut console| {
        assert_eq!(console.receive().0, HEARTBEAT_REPLY);
        console.send(PIN_WANTED, &[]);
        assert_eq!(console.receive(), (PIN, b"1111".to_vec()));
        console.send(PIN_RESULT, &[1]);
        assert_eq!(console.receive(), (PIN, b"1234".to_vec()));
        console.send(PIN_RESULT, &[0]);
        console.send(SESSION_ID, &sent_id());
    }))
    .unwrap();
    assert_eq!(session.next_event().unwrap(), Some(Event::PinWanted { wrong: false }));
    session.controls().answer_pin("1111").unwrap();
    assert_eq!(session.next_event().unwrap(), Some(Event::PinWanted { wrong: true }));
    session.controls().answer_pin("1234").unwrap();
    assert_eq!(session.next_event().unwrap(), Some(Event::Ready(ID.into())));
    session.controls().close();
    assert_eq!(session.next_event().unwrap(), None);
}

#[test]
fn says_why_it_was_refused() {
    for (reason, pair_again) in [("80108b09", true), ("80108b10", false)] {
        let requests = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = requests.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut app, _) = requests.accept().unwrap();
            head(&mut app);
            write!(app, "HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: {reason}\r\n\r\n").unwrap();
        });
        match open(address) {
            Err(Error::NotPaired) => assert!(pair_again),
            Err(Error::Refused(Refusal::Busy)) => assert!(!pair_again),
            _ => panic!("{reason}"),
        }
    }
}

#[test]
fn makes_its_own_id_when_the_sent_one_is_odd() {
    assert_eq!(session_id(&sent_id()).unwrap(), ID);
    for odd in [&b""[..], b"\x00", b"\x03ab", b"\x03a+b"] {
        assert!(session_id(odd).unwrap().len() > 70);
    }
}

#[test]
fn refuses_messages_that_are_too_long() {
    assert!(take_message(&mut vec![0xff; 8]).is_err());
    assert_eq!(take_message(&mut vec![0, 0, 0, 1, 0, 5, 0, 0]).unwrap(), None);
}
