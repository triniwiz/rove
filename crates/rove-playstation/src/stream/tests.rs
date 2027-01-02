use std::net::{Ipv4Addr, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};

use rove_core::Buttons;

use super::keys::{Incoming, Protection};
use super::*;

const TAG: u32 = 0xa1b2_c3d4;
const KEYFRAME_DATA: &[u8] = b"\0\0\0\x01\x65picture";

struct Console {
    socket: UdpSocket,
    app_tag: u32,
    sequence: u32,
    position: u64,
    outgoing: Option<Protection>,
    incoming: Option<Incoming>,
}

impl Console {
    fn control(&mut self, kind: u8, body: &[u8]) {
        let mut packet = vec![0];
        packet.extend(self.app_tag.to_be_bytes());
        packet.extend([0; 8]);
        packet.extend([kind, 1]);
        packet.extend((body.len() as u16 + 4).to_be_bytes());
        packet.extend(body);
        self.send(packet, 0);
    }

    fn data(&mut self, kind: u8, payload: &[u8]) {
        let mut body = self.sequence.to_be_bytes().to_vec();
        self.sequence += 1;
        body.extend([0, 1, 0, 0, kind]);
        body.extend(payload);
        self.control(0, &body);
    }

    fn media(&mut self, mut header: Vec<u8>, payload: &[u8]) {
        header.extend(payload);
        self.send(header, payload.len());
    }

    fn send(&mut self, mut packet: Vec<u8>, encrypted: usize) {
        if let Some(outgoing) = &mut self.outgoing {
            self.position += 2000;
            let start = packet.len() - encrypted;
            outgoing.apply(self.position, &mut packet[start..]);
            outgoing.seal(self.position, &mut packet);
        }
        self.socket.send(&packet).unwrap();
    }

    fn receive(&mut self) -> Vec<u8> {
        let mut packet = vec![0; 2048];
        let length = self.socket.recv(&mut packet).unwrap();
        packet.truncate(length);
        if let Some(incoming) = &mut self.incoming {
            let position = incoming.check(&mut packet).expect("a right tag");
            if matches!(packet[0], 1 | 6) {
                incoming.apply(position, &mut packet[12..]);
            }
        }
        packet
    }

    fn message(&mut self) -> Vec<u8> {
        loop {
            let packet = self.receive();
            if packet[0] == 0 && packet[13] == 0 {
                let sequence = &packet[17..21];
                self.control(3, &[sequence, &[0; 8]].concat());
                return packet[26..].to_vec();
            }
        }
    }

    fn message_of(&mut self, kind: u64) -> Vec<u8> {
        loop {
            let message = self.message();
            if Fields::read(&message).unwrap().number(1) == Some(kind) {
                return message;
            }
        }
    }
}

fn media(kind: u8, index: u16, frame: u16, unit: u32) -> Vec<u8> {
    let mut header = vec![kind];
    header.extend(index.to_be_bytes());
    header.extend(frame.to_be_bytes());
    header.extend(unit.to_be_bytes());
    header.resize(if kind == 2 { 21 } else { 20 }, 0);
    header
}

fn console(version_accepted: bool, play: impl FnOnce(Console) + Send + 'static) -> SocketAddr {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut hello = [0; 64];
        let (length, app) = socket.recv_from(&mut hello).unwrap();
        assert_eq!((length, hello[13], &hello[1..5]), (33, 1, &[0; 4][..]));
        socket.connect(app).unwrap();
        let app_tag = u32::from_be_bytes(hello[17..21].try_into().unwrap());
        let mut console =
            Console { socket, app_tag, sequence: TAG, position: 0, outgoing: None, incoming: None };
        let cookie = [9; 32];
        let tag = TAG.to_be_bytes();
        console.control(2, &[&tag[..], &[0, 1, 0x90, 0, 0, 100, 0, 100], &tag, &cookie].concat());
        let answer = console.receive();
        assert_eq!((answer[13], &answer[1..5], &answer[17..]), (10, &tag[..], &cookie[..]));
        console.control(11, &[]);

        let request = console.message();
        let request = Fields::read(&request).unwrap().message(2).unwrap();
        assert_eq!((request.number(1), request.text(2)), (Some(12), Some("the session")));
        let document: serde_json::Value = serde_json::from_str(request.text(3).unwrap()).unwrap();
        let handshake = document["handshakeKey"].as_str().unwrap();
        let agreement = keys::tests::with_handshake(0x22, handshake);
        let (theirs, ours) = agreement.finish(request.bytes(5).unwrap(), request.bytes(6).unwrap()).unwrap();
        let reply = Message::default()
            .number(1, 12)
            .number(2, 1)
            .number(3, 1)
            .number(4, version_accepted.into())
            .bytes(5, b"the session")
            .bytes(8, &agreement.public())
            .bytes(9, &agreement.signature());
        console.data(0, &Message::of(CONNECT_REPLY).message(3, reply).0);
        if !version_accepted {
            return;
        }
        console.outgoing = Some(ours);
        let size = Message::default().number(1, 1280).number(2, 720).bytes(3, b"header");
        let info = Message::default().message(1, size).bytes(2, &[0; 14]);
        console.data(0, &Message::of(STREAM_INFO).message(15, info).0);
        loop {
            let packet = console.receive();
            if packet[0] == 0 && packet[13] == 0 {
                assert_eq!(packet[26..], Message::of(STREAM_INFO_ACK).0);
                break;
            }
        }
        console.incoming = Some(Incoming::new(theirs));
        play(console);
    });
    address
}

struct App {
    shared: Arc<Shared>,
    events: Receiver<StreamEvent>,
    ended: Receiver<Result<EndReason>>,
}

fn open(address: SocketAddr, shared: &Shared) -> Result<Stream> {
    Stream::open(address, "the session", &Config::default(), |document| document, shared)
}

fn app(address: SocketAddr) -> App {
    let (to_events, events) = channel();
    let (to_ended, ended): (Sender<Result<EndReason>>, _) = channel();
    let shared = Arc::new(Shared::default());
    let running = shared.clone();
    std::thread::spawn(move || {
        let mut sink = move |event| {
            to_events.send(event).ok();
        };
        let stream = open(address, &running).unwrap();
        to_ended.send(stream.run(&Config::default(), &running, &mut sink)).unwrap();
    });
    App { shared, events, ended }
}

impl App {
    fn wait<T>(&self, wanted: impl Fn(StreamEvent) -> Option<T>) -> T {
        loop {
            let event = self.events.recv_timeout(Duration::from_secs(5)).unwrap();
            if let Some(found) = wanted(event) {
                return found;
            }
        }
    }
}

#[test]
fn streams_from_a_console() {
    let app = app(console(true, |mut console| {
        let pad = console.message_of(CONTROLLER);
        assert_eq!(pad, [0x08, 0x15, 0xb2, 0x01, 0x04, 0x10, 0x01, 0x18, 0x06]);
        console.media(media(2, 0, 1, 0), &[b"\0\0", KEYFRAME_DATA].concat());
        console.media(media(3, 0, 1, 0x0000_0401), b"opus");
        console.data(7, &[0, 255, 0]);
        let pressed = loop {
            let packet = console.receive();
            if packet[0] == 1 {
                break packet;
            }
        };
        assert_eq!(pressed[1..4], [0, 0, 0]);
        assert_eq!(pressed[12..], [0x80, 0x88, 0xff]);
        console.media(media(2, 2, 3, 0), b"\0\0\0\0\0\x01\x41later");
        let lost = console.message_of(CORRUPT_FRAMES);
        assert_eq!(lost, [0x08, 5, 0x32, 4, 0x08, 2, 0x10, 2]);
        console.message_of(KEYFRAME);
        console.message_of(HEARTBEAT);
        let bye = Message::default().bytes(1, b"Server shutting down");
        console.data(0, &Message::of(DISCONNECT).message(10, bye).0);
    }));
    let frame = app.wait(|event| match event {
        StreamEvent::Video(frame) => Some(frame),
        _ => None,
    });
    assert_eq!(&*frame.data, [b"header", KEYFRAME_DATA].concat());
    assert!(frame.keyframe);
    let sound = app.wait(|event| match event {
        StreamEvent::Audio(sound) => Some(sound),
        _ => None,
    });
    assert_eq!(&*sound.data, b"opus");
    let rumble = app.wait(|event| match event {
        StreamEvent::Rumble(rumble) => Some(rumble),
        _ => None,
    });
    assert_eq!((rumble.low_frequency, rumble.high_frequency), (1.0, 0.0));
    let session = PlayStationSession(app.shared.clone());
    session.send_gamepad(GamepadState { buttons: Buttons::A, ..Default::default() });
    let ended = app.ended.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(ended.unwrap(), EndReason::TurnedOff);
}

#[test]
fn says_goodbye_when_stopped() {
    let (told, heard) = channel();
    let app = app(console(true, move |mut console| {
        told.send(console.message_of(DISCONNECT)).unwrap();
    }));
    app.wait(|event| matches!(event, StreamEvent::State(SessionState::Streaming)).then_some(()));
    app.shared.stop.store(true, Ordering::Relaxed);
    let bye = heard.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(reason(&Fields::read(&bye).unwrap()), "Client Disconnecting");
    assert!(matches!(app.ended.recv_timeout(Duration::from_secs(5)).unwrap(), Err(Error::Stopped)));
}

#[test]
fn says_when_the_console_refuses() {
    let result = open(console(false, |_| {}), &Shared::default());
    assert!(matches!(result, Err(Error::NotAccepted(_))));
}

#[test]
fn counts_lost_packets() {
    let mut count = Count::default();
    for index in [0xfffe_u16, 0xffff, 2, 1, 3] {
        count.add(&[&[2][..], &index.to_be_bytes()].concat());
    }
    assert_eq!(count.take(), (5, 1));
    assert_eq!(count.take(), (0, 0));
}

#[test]
fn evens_out_picture_times() {
    for fps in [60, 30] {
        let mut clock = Clock::new(60);
        let times: Vec<u64> = (0..600)
            .map(|i| {
                let jitter = [0, 3, 1, 7, 2][i as usize % 5];
                clock.time(i + 1, Duration::from_micros(i * 1_000_000 / fps + jitter * 1000))
            })
            .collect();
        let step = 1e6 / fps as f64;
        for pair in times[400..].windows(2) {
            assert!(((pair[1] - pair[0]) as f64 - step).abs() < 700.0, "{fps}: {pair:?}");
        }
        assert!((times[599] as f64 - 599.0 * step - 2600.0).abs() < 3000.0);
    }
    let mut clock = Clock::new(60);
    clock.time(1, Duration::ZERO);
    assert_eq!(clock.time(2, Duration::from_secs(3)), 3_000_000);
}

#[test]
fn insists_while_a_console_wakes_up() {
    fn slow<T>() -> Result<T> {
        Err(std::io::Error::from(std::io::ErrorKind::WouldBlock).into())
    }
    let mut answers = vec![Ok(7), Err(Error::Refused(Refusal::Busy)), slow()];
    assert_eq!(insist(|| answers.pop().unwrap(), || Ok(())).unwrap(), 7);
    let mut tries = 0;
    let silent = insist::<()>(|| (tries += 1, slow()).1, || Ok(()));
    assert!(matches!(silent, Err(Error::Silent)));
    assert_eq!(tries, BUSY_TRIES);
    assert!(matches!(insist::<()>(|| Err(Error::NotPaired), || panic!("waited")), Err(Error::NotPaired)));
    assert!(matches!(insist::<()>(slow, || Err(Error::Stopped)), Err(Error::Stopped)));
}

#[test]
fn takes_a_windows_timeout_for_one() {
    let pending = || std::io::Error::from_raw_os_error(997);
    assert_eq!(crate::error::timed_out(&pending()), cfg!(windows));
    assert_eq!(matches!(pending().into(), Error::Silent), cfg!(windows));
}
