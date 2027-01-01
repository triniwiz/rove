use std::collections::{BTreeMap, VecDeque};
use std::io::{self, ErrorKind};
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rove_core::GamepadState;
use socket2::SockRef;

use super::keys::{random, Incoming, Protection};
use super::pad::{Packet, Pad};
use super::proto::Message;
use crate::{Error, Result};

const WINDOW: [u8; 4] = [0, 1, 0x90, 0];
const STREAMS: [u8; 4] = [0, 100, 0, 100];
const HANDSHAKE_TRIES: u32 = 10;
const HANDSHAKE_WAIT: Duration = Duration::from_millis(500);
const RESEND_AFTER: Duration = Duration::from_millis(200);
const MOST_TRIES: u32 = 25;
const MOST_EARLY: i32 = 16;
const MOST_HELD: usize = 64;
const RECEIVE_BUFFERS: [usize; 3] = [4 << 20, 1 << 20, 1 << 18];

const DATA: u8 = 0;
const INIT: u8 = 1;
const INIT_ACK: u8 = 2;
const DATA_ACK: u8 = 3;
const COOKIE: u8 = 10;
const COOKIE_ACK: u8 = 11;
const HEADER: usize = 17;

pub struct Outgoing {
    socket: Arc<UdpSocket>,
    tag: u32,
    protection: Option<Protection>,
    position: u64,
    sequence: u32,
    waiting: VecDeque<Waiting>,
    pad: Pad,
}

struct Waiting {
    sequence: u32,
    packet: Vec<u8>,
    sent: Instant,
    tries: u32,
}

fn chunk(tag: u32, kind: u8, flags: u8, body: &[u8]) -> Vec<u8> {
    let mut packet = vec![0];
    packet.extend(tag.to_be_bytes());
    packet.extend([0; 8]);
    packet.extend([kind, flags]);
    packet.extend((body.len() as u16 + 4).to_be_bytes());
    packet.extend(body);
    packet
}

impl Outgoing {
    fn transmit(&self, packet: &[u8]) {
        if let Err(e) = self.socket.send(packet) {
            log::debug!("sending: {e}");
        }
    }

    fn seal(&mut self, packet: &mut [u8], encrypted: usize) {
        if let Some(protection) = &mut self.protection {
            let start = packet.len() - encrypted;
            protection.apply(self.position, &mut packet[start..]);
            protection.seal(self.position, packet);
            self.position += 16 + encrypted.next_multiple_of(16) as u64;
        }
    }

    pub fn message(&mut self, channel: u16, message: Message) {
        let sequence = self.sequence;
        self.sequence = sequence.wrapping_add(1);
        let mut body = sequence.to_be_bytes().to_vec();
        body.extend(channel.to_be_bytes());
        body.extend([0; 3]);
        body.extend(message.0);
        let mut packet = chunk(self.tag, DATA, 1, &body);
        self.seal(&mut packet, 0);
        self.transmit(&packet);
        self.waiting.push_back(Waiting { sequence, packet, sent: Instant::now(), tries: 1 });
    }

    fn acknowledge(&mut self, sequence: u32) {
        let body = [&sequence.to_be_bytes()[..], &WINDOW, &[0; 4]].concat();
        let mut packet = chunk(self.tag, DATA_ACK, 0, &body);
        self.seal(&mut packet, 0);
        self.transmit(&packet);
    }

    pub fn congestion(&mut self, received: u16, lost: u16) {
        let mut packet = vec![5, 0, 0];
        packet.extend(received.to_be_bytes());
        packet.extend(lost.to_be_bytes());
        packet.extend([0; 8]);
        self.seal(&mut packet, 0);
        self.transmit(&packet);
    }

    pub fn gamepad(&mut self, now: Instant, state: GamepadState) {
        if self.protection.is_some() {
            let packets = self.pad.update(now, state);
            self.feedback(packets);
        }
    }

    fn feedback(&mut self, packets: Vec<Packet>) {
        for Packet { kind, number, extra, payload } in packets {
            let mut packet = vec![kind];
            packet.extend(number.to_be_bytes());
            packet.push(extra);
            packet.extend([0; 8]);
            packet.extend(&payload);
            self.seal(&mut packet, payload.len());
            self.transmit(&packet);
        }
    }

    pub fn tick(&mut self, now: Instant) -> Result<()> {
        for waiting in &mut self.waiting {
            if now.duration_since(waiting.sent) >= RESEND_AFTER {
                if waiting.tries >= MOST_TRIES {
                    return Err(Error::Silent);
                }
                waiting.tries += 1;
                waiting.sent = now;
                if let Err(e) = self.socket.send(&waiting.packet) {
                    log::debug!("sending again: {e}");
                }
            }
        }
        if self.protection.is_some() {
            let packets = self.pad.tick(now);
            self.feedback(packets);
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Outbox(Arc<Mutex<Outgoing>>);

impl Outbox {
    pub fn lock(&self) -> MutexGuard<'_, Outgoing> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
pub enum Received {
    Data { kind: u8, payload: Vec<u8> },
    Media { position: u64, packet: Vec<u8> },
}

pub struct Link {
    socket: Arc<UdpSocket>,
    outbox: Outbox,
    tag: u32,
    expected: u32,
    early: BTreeMap<u32, (u8, Vec<u8>)>,
    incoming: Option<Incoming>,
    held: Vec<Vec<u8>>,
    ready: VecDeque<Received>,
    buffer: Box<[u8; 65536]>,
}

impl Link {
    pub fn open(console: SocketAddr) -> Result<Self> {
        let any: SocketAddr = if console.is_ipv4() { ([0; 4], 0).into() } else { ([0u16; 8], 0).into() };
        let socket = UdpSocket::bind(any)?;
        socket.connect(console)?;
        let _ = RECEIVE_BUFFERS.iter().any(|&size| SockRef::from(&socket).set_recv_buffer_size(size).is_ok());
        let mut tag = [0; 4];
        random(&mut tag)?;
        tag[0] |= 1;
        let tag = u32::from_be_bytes(tag);

        let first = [&tag.to_be_bytes()[..], &WINDOW, &STREAMS, &tag.to_be_bytes()].concat();
        let answer = ask(&socket, &chunk(0, INIT, 0, &first), tag, INIT_ACK)?;
        if answer.len() < 48 {
            return Err(Error::Answer("the greeting is too short"));
        }
        let number = |at: usize| u32::from_be_bytes(answer[at..at + 4].try_into().expect("4 bytes"));
        let (theirs, expected) = (number(0), number(12));
        ask(&socket, &chunk(theirs, COOKIE, 0, &answer[16..48]), tag, COOKIE_ACK)?;
        let socket = Arc::new(socket);
        let outgoing = Outgoing {
            socket: socket.clone(),
            tag: theirs,
            protection: None,
            position: 0,
            sequence: tag,
            waiting: VecDeque::new(),
            pad: Pad::default(),
        };
        Ok(Self {
            socket,
            outbox: Outbox(Arc::new(Mutex::new(outgoing))),
            tag,
            expected,
            early: BTreeMap::new(),
            incoming: None,
            held: Vec::new(),
            ready: VecDeque::new(),
            buffer: Box::new([0; 65536]),
        })
    }

    pub fn outbox(&self) -> Outbox {
        self.outbox.clone()
    }

    pub fn protect(&mut self, outgoing: Protection, incoming: Protection) {
        self.outbox.lock().protection = Some(outgoing);
        self.incoming = Some(Incoming::new(incoming));
        for packet in std::mem::take(&mut self.held) {
            self.sort(packet);
        }
    }

    pub fn is_protected(&self) -> bool {
        self.incoming.is_some()
    }

    pub fn open_media(&self, position: u64, payload: &mut [u8]) {
        if let Some(incoming) = &self.incoming {
            incoming.apply(position, payload);
        }
    }

    pub fn receive(&mut self, wait: Duration) -> io::Result<Option<Received>> {
        if self.ready.is_empty() {
            self.socket.set_read_timeout(Some(wait))?;
            match self.socket.recv(&mut self.buffer[..]) {
                Ok(length) => self.sort(self.buffer[..length].to_vec()),
                Err(e) if is_pause(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(self.ready.pop_front())
    }

    fn sort(&mut self, mut packet: Vec<u8>) {
        match packet.first().map(|kind| kind & 0xf) {
            Some(0) => self.control(packet),
            Some(2 | 3) => match &mut self.incoming {
                Some(incoming) => match incoming.check(&mut packet) {
                    Some(position) => self.ready.push_back(Received::Media { position, packet }),
                    None => log::debug!("dropped a media packet with a wrong tag"),
                },
                None => self.hold(packet),
            },
            kind => log::trace!("unknown packet {kind:?}"),
        }
    }

    fn hold(&mut self, packet: Vec<u8>) {
        if self.held.len() < MOST_HELD {
            self.held.push(packet);
        }
    }

    fn control(&mut self, mut packet: Vec<u8>) {
        let Some((kind, _)) = read_chunk(&packet, self.tag) else { return };
        let signed = packet[5..13] != [0; 8];
        if signed {
            let Some(incoming) = &mut self.incoming else { return self.hold(packet) };
            if incoming.check(&mut packet).is_none() {
                return log::debug!("dropped a control packet with a wrong tag");
            }
        }
        let body = &packet[HEADER..];
        match kind {
            DATA_ACK if body.len() >= 4 => {
                let sequence = u32::from_be_bytes(body[..4].try_into().expect("4 bytes"));
                self.outbox.lock().waiting.retain(|w| (sequence.wrapping_sub(w.sequence) as i32) < 0);
            }
            DATA if body.len() >= 9 => {
                let sequence = u32::from_be_bytes(body[..4].try_into().expect("4 bytes"));
                let ahead = sequence.wrapping_sub(self.expected) as i32;
                let trusted = signed || self.incoming.is_none();
                if packet[14] & 1 == 0 {
                    log::warn!("the console split a message");
                }
                if (0..MOST_EARLY).contains(&ahead) && trusted {
                    self.early.insert(sequence, (body[8], body[9..].to_vec()));
                    while let Some((kind, payload)) = self.early.remove(&self.expected) {
                        self.ready.push_back(Received::Data { kind, payload });
                        self.expected = self.expected.wrapping_add(1);
                    }
                }
                self.outbox.lock().acknowledge(self.expected.wrapping_sub(1));
            }
            kind => log::trace!("unknown chunk {kind}"),
        }
    }
}

fn is_pause(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::ConnectionReset
    )
}

fn read_chunk(packet: &[u8], tag: u32) -> Option<(u8, &[u8])> {
    let valid = packet.len() >= HEADER && packet[0] & 0xf == 0 && packet[1..5] == tag.to_be_bytes();
    valid.then(|| (packet[13], &packet[HEADER..]))
}

fn ask(socket: &UdpSocket, request: &[u8], tag: u32, wanted: u8) -> Result<Vec<u8>> {
    let mut answer = [0; 2048];
    for _ in 0..HANDSHAKE_TRIES {
        socket.send(request)?;
        let until = Instant::now() + HANDSHAKE_WAIT;
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
            socket.set_read_timeout(Some(left))?;
            match socket.recv(&mut answer) {
                Ok(length) => {
                    if let Some((kind, body)) = read_chunk(&answer[..length], tag) {
                        if kind == wanted {
                            return Ok(body.to_vec());
                        }
                    }
                }
                Err(e) if is_pause(&e) => break,
                Err(e) => return Err(e.into()),
            }
        }
    }
    Err(Error::Silent)
}
