mod audio;
mod fec;
mod haptics;
mod keys;
mod launch;
mod link;
mod pad;
mod proto;
mod video;

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rove_core::{
    AudioPacket, EndReason, EventSink, GamepadState, KeyframeGate, Rumble, Session as StreamSession,
    SessionState, StreamEvent, StreamStats, VideoCodec, VideoFrame,
};

pub(crate) use keys::random;

use audio::{Layout, Sounds};
use haptics::Haptics;
use keys::Agreement;
use link::{Link, Outbox, Received};
use proto::{Fields, Message};
use video::{is_keyframe, Frame, Frames, Unit};

use crate::pairing::Pairing;
use crate::session::{Controls, Event, Session};
use crate::wake::wake;
use crate::{Error, Refusal, Result, Values};

const PORT: u16 = 9296;
const VERSION: u64 = 12;
const STARTING: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(5);
const HEARTBEAT_EVERY: Duration = Duration::from_secs(1);
const CONGESTION_EVERY: Duration = Duration::from_millis(200);
const STATS_EVERY: Duration = Duration::from_secs(1);
const SILENCE: Duration = Duration::from_secs(5);
const BUSY_TRIES: u32 = 5;
const BUSY_PAUSE: Duration = Duration::from_secs(2);
const SOUND_US: u64 = 10_000;
const CLOCK_GAIN: f64 = 0.05;
const CLOCK_STEP_GAIN: f64 = 0.001;
const CLOCK_LIMIT_US: f64 = 100_000.0;

const CONNECT: u64 = 0;
const CONNECT_REPLY: u64 = 1;
const HEARTBEAT: u64 = 3;
const CORRUPT_FRAMES: u64 = 5;
const DISCONNECT: u64 = 8;
const STREAM_INFO: u64 = 13;
const STREAM_INFO_ACK: u64 = 14;
const QUALITY: u64 = 16;
const CONTROLLER: u64 = 21;
const KEYFRAME: u64 = 25;
const DUALSENSE: u64 = 6;
const RUMBLE: u8 = 7;
const SHUTTING_DOWN: &str = "Server shutting down";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub codec: VideoCodec,
    pub pin: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { width: 1920, height: 1080, fps: 60, bitrate_kbps: 15_000, codec: VideoCodec::H264, pin: None }
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    keyframe: AtomicBool,
    closed: AtomicBool,
    pin_wanted: AtomicBool,
    controls: Mutex<Option<Controls>>,
    outbox: Mutex<Option<Outbox>>,
}

impl Shared {
    fn running(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(Error::Stopped);
        }
        Ok(())
    }

    fn pause(&self, pause: Duration) -> Result<()> {
        let until = Instant::now() + pause;
        while Instant::now() < until {
            self.running()?;
            std::thread::sleep(Duration::from_millis(50));
        }
        self.running()
    }
}

pub struct PlayStationSession(Arc<Shared>);

impl PlayStationSession {
    pub fn start(
        address: IpAddr,
        pairing: Pairing,
        values: Values,
        config: Config,
        mut sink: impl EventSink,
    ) -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let session = Self(shared.clone());
        std::thread::Builder::new().name("rove-playstation".into()).spawn(move || {
            let result = play(address, &pairing, &values, &config, &shared, &mut sink);
            shared.outbox.lock().unwrap_or_else(PoisonError::into_inner).take();
            shared.controls.lock().unwrap_or_else(PoisonError::into_inner).take();
            let pin_wanted = matches!(result, Err(Error::PinWanted { .. }));
            shared.pin_wanted.store(pin_wanted, Ordering::Relaxed);
            sink.on_event(StreamEvent::Ended(match result {
                Ok(reason) => reason,
                Err(Error::Stopped) => EndReason::Stopped,
                Err(Error::Silent) => EndReason::Disconnected,
                Err(e) => EndReason::Failed(e.to_string()),
            }));
        })?;
        Ok(session)
    }

    pub fn pin_wanted(&self) -> bool {
        self.0.pin_wanted.load(Ordering::Relaxed)
    }

    pub fn rest(&self) -> Result<()> {
        match &*self.0.controls.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(controls) => controls.rest(),
            None => Err(Error::Silent),
        }
    }
}

impl StreamSession for PlayStationSession {
    fn send_gamepad(&self, state: GamepadState) {
        if let Some(outbox) = &*self.0.outbox.lock().unwrap_or_else(PoisonError::into_inner) {
            outbox.lock().gamepad(Instant::now(), state);
        }
    }

    fn request_keyframe(&self) {
        self.0.keyframe.store(true, Ordering::Relaxed);
    }

    fn stop(&self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for PlayStationSession {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Closing(Controls);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn play(
    address: IpAddr,
    pairing: &Pairing,
    values: &Values,
    config: &Config,
    shared: &Arc<Shared>,
    sink: &mut dyn EventSink,
) -> Result<EndReason> {
    sink.on_event(StreamEvent::State(SessionState::Provisioning));
    let address = wake(address, pairing)?.address;
    shared.running()?;
    let mut session = open_session(address, pairing, values, config, shared)?;
    let _closing = Closing(session.controls());
    sink.on_event(StreamEvent::State(SessionState::Connecting));
    let id = wait_until_ready(&mut session, config)?;
    session.controls().dualsense()?;
    shared.running()?;
    let keys = session.keys();
    *shared.controls.lock().unwrap_or_else(PoisonError::into_inner) = Some(session.controls());
    let watched = shared.clone();
    std::thread::Builder::new().name("rove-playstation-control".into()).spawn(move || {
        loop {
            match session.next_event() {
                Ok(Some(event)) => log::debug!("{event:?}"),
                Ok(None) => break,
                Err(e) => {
                    log::debug!("control connection: {e}");
                    break;
                }
            }
        }
        watched.closed.store(true, Ordering::Relaxed);
    })?;
    let hide = |document| launch::hide(document, &keys);
    Stream::open((address, PORT).into(), &id, config, hide, shared)?.run(config, shared, sink)
}

fn open_session(
    address: IpAddr,
    pairing: &Pairing,
    values: &Values,
    config: &Config,
    shared: &Shared,
) -> Result<Session> {
    insist(|| Session::open(address, pairing, config.codec, values), || shared.pause(BUSY_PAUSE))
}

fn insist<T>(mut open: impl FnMut() -> Result<T>, mut pause: impl FnMut() -> Result<()>) -> Result<T> {
    for _ in 1..BUSY_TRIES {
        match open() {
            Err(e @ (Error::Refused(Refusal::Busy) | Error::Silent | Error::Network(_))) => {
                log::debug!("trying again: {e}");
                pause()?;
            }
            result => return result,
        }
    }
    open()
}

fn wait_until_ready(session: &mut Session, config: &Config) -> Result<String> {
    loop {
        match (session.next_event()?, &config.pin) {
            (Some(Event::Ready(id)), _) => return Ok(id),
            (Some(Event::PinWanted { wrong: false }), Some(pin)) => session.controls().answer_pin(pin)?,
            (Some(Event::PinWanted { wrong }), _) => return Err(Error::PinWanted { wrong }),
            (Some(Event::Hidden(_)), _) => {}
            (None, _) => return Err(Error::Silent),
        }
    }
}

#[derive(Default)]
struct Count {
    last: Option<u16>,
    received: u32,
    expected: u32,
}

impl Count {
    fn add(&mut self, packet: &[u8]) {
        let index = u16::from_be_bytes([packet[1], packet[2]]);
        self.received += 1;
        let step = self.last.map_or(1, |last| index.wrapping_sub(last) as i16);
        if step > 0 {
            self.expected += step as u32;
            self.last = Some(index);
        }
    }

    fn take(&mut self) -> (u32, u32) {
        let result = (self.received, self.expected.saturating_sub(self.received));
        self.received = 0;
        self.expected = 0;
        result
    }
}

struct Profile {
    width: u32,
    height: u32,
    header: Vec<u8>,
}

struct Stream {
    link: Link,
    outbox: Outbox,
    profiles: Vec<Profile>,
}

impl Stream {
    fn open(
        console: SocketAddr,
        id: &str,
        config: &Config,
        hide: impl Fn(String) -> String,
        shared: &Shared,
    ) -> Result<Self> {
        let mut link = Link::open(console)?;
        let outbox = link.outbox();
        let agreement = Agreement::new()?;
        let request = Message::default()
            .number(1, VERSION)
            .bytes(2, id.as_bytes())
            .bytes(3, hide(launch::document(config, &agreement.handshake)).as_bytes())
            .bytes(4, &[0; 4])
            .bytes(5, &agreement.public())
            .bytes(6, &agreement.signature());
        outbox.lock().message(1, Message::of(CONNECT).message(2, request));
        let until = Instant::now() + STARTING;
        let mut early = None;
        loop {
            shared.running()?;
            let now = Instant::now();
            if now >= until {
                return Err(Error::Silent);
            }
            outbox.lock().tick(now)?;
            let Some(Received::Data { kind: 0, payload }) = link.receive(TICK)? else { continue };
            let Some(message) = Fields::read(&payload) else { continue };
            match message.number(1) {
                Some(CONNECT_REPLY) => {
                    let reply = message.message(3).ok_or(Error::Answer("the reply is empty"))?;
                    let (outgoing, incoming) = accept(&reply, &agreement)?;
                    link.protect(outgoing, incoming);
                }
                Some(STREAM_INFO) => early = Some(payload.clone()),
                Some(DISCONNECT) => return Err(Error::NotAccepted(reason(&message))),
                kind => log::debug!("message {kind:?} while connecting"),
            }
            if let Some(payload) = early.take_if(|_| link.is_protected()) {
                let info = Fields::read(&payload).and_then(|message| message.message(15));
                let profiles = profiles(&info.ok_or(Error::Answer("the stream info is malformed"))?)?;
                outbox.lock().message(9, Message::of(STREAM_INFO_ACK));
                return Ok(Self { link, outbox, profiles });
            }
        }
    }

    fn run(mut self, config: &Config, shared: &Shared, sink: &mut dyn EventSink) -> Result<EndReason> {
        let controller = Message::default().number(2, 1).number(3, DUALSENSE);
        self.outbox.lock().message(1, Message::of(CONTROLLER).message(22, controller));
        *shared.outbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.outbox.clone());
        sink.on_event(StreamEvent::State(SessionState::Streaming));
        let result = self.pump(config, shared, sink);
        if matches!(result, Err(Error::Stopped)) {
            let farewell = Message::default().bytes(1, b"Client Disconnecting");
            self.outbox.lock().message(1, Message::of(DISCONNECT).message(10, farewell));
            let until = Instant::now() + Duration::from_millis(100);
            while Instant::now() < until {
                self.link.receive(TICK)?;
            }
        }
        result
    }

    fn pump(&mut self, config: &Config, shared: &Shared, sink: &mut dyn EventSink) -> Result<EndReason> {
        let start = Instant::now();
        let mut picture = Picture::new(config, start);
        let (mut sounds, mut vibrations) = (Sounds::default(), Sounds::default());
        let mut haptics = Haptics::default();
        let (mut video_count, mut audio_count) = (Count::default(), Count::default());
        let (mut heartbeat, mut congestion, mut stats, mut heard) = (start, start, start, start);
        let mut round_trip_ms = None;
        loop {
            shared.running()?;
            let received = self.link.receive(TICK)?;
            let now = Instant::now();
            if received.is_some() {
                heard = now;
            } else if now.duration_since(heard) >= SILENCE || shared.closed.load(Ordering::Relaxed) {
                return Ok(EndReason::Disconnected);
            }
            match received {
                Some(Received::Media { position, mut packet }) if packet[0] & 0xf == 2 => {
                    video_count.add(&packet);
                    picture.bytes += packet.len() as u64;
                    if let Some((unit, start)) = Unit::read(&packet) {
                        self.link.open_media(position, &mut packet[start..]);
                        picture.frames.add(now, unit, &packet[start..]);
                    }
                }
                Some(Received::Media { position, mut packet }) => {
                    audio_count.add(&packet);
                    if let Some(layout) = Layout::read(&packet) {
                        let payload = layout.payload(&mut packet);
                        self.link.open_media(position, payload);
                        if layout.haptics {
                            for part in vibrations.add(&layout, payload) {
                                if let Some(rumble) = haptics.add(now, &part.data) {
                                    sink.on_event(StreamEvent::Rumble(rumble));
                                }
                            }
                        } else {
                            for sound in sounds.add(&layout, payload) {
                                sink.on_event(StreamEvent::Audio(AudioPacket {
                                    data: sound.data.into(),
                                    timestamp_us: sound.number * SOUND_US,
                                    contiguous: sound.contiguous,
                                }));
                            }
                        }
                    }
                }
                Some(Received::Data { kind: 0, payload }) => {
                    let Some(message) = Fields::read(&payload) else { continue };
                    match message.number(1) {
                        Some(HEARTBEAT) => self.outbox.lock().message(1, Message::of(HEARTBEAT)),
                        Some(DISCONNECT) => {
                            let reason = reason(&message);
                            log::info!("the console ended the stream: {reason}");
                            return Ok(if reason == SHUTTING_DOWN {
                                EndReason::TurnedOff
                            } else {
                                EndReason::Disconnected
                            });
                        }
                        Some(QUALITY) => {
                            let quality = message.message(17);
                            round_trip_ms =
                                quality.and_then(|q| q.number(5)).map(|ms| f64::from_bits(ms) as f32);
                        }
                        kind => log::debug!("message {kind:?}"),
                    }
                }
                Some(Received::Data { kind: RUMBLE, payload }) if payload.len() >= 3 => {
                    sink.on_event(StreamEvent::Rumble(Rumble {
                        low_frequency: f32::from(payload[1]) / 255.0,
                        high_frequency: f32::from(payload[2]) / 255.0,
                        duration_ms: u16::MAX,
                        ..Rumble::default()
                    }));
                }
                Some(Received::Data { kind, .. }) => log::trace!("data of type {kind}"),
                None => {}
            }
            while let Some(frame) = picture.frames.take(now) {
                picture.show(now, frame, &self.profiles, &self.outbox, sink);
            }
            let mut outbox = self.outbox.lock();
            if shared.keyframe.swap(false, Ordering::Relaxed) {
                outbox.message(2, Message::of(KEYFRAME));
            }
            if now.duration_since(heartbeat) >= HEARTBEAT_EVERY {
                heartbeat = now;
                outbox.message(1, Message::of(HEARTBEAT));
            }
            if now.duration_since(congestion) >= CONGESTION_EVERY {
                congestion = now;
                let (video, audio) = (video_count.take(), audio_count.take());
                let small = |count: u32| count.min(u16::MAX.into()) as u16;
                outbox.congestion(small(video.0 + audio.0), small(video.1 + audio.1));
            }
            outbox.tick(now)?;
            drop(outbox);
            let passed = now.duration_since(stats);
            if passed >= STATS_EVERY {
                stats = now;
                let seconds = passed.as_secs_f32();
                sink.on_event(StreamEvent::Stats(StreamStats {
                    fps: picture.recent as f32 / seconds,
                    video_kbps: picture.bytes as f32 * 8.0 / 1000.0 / seconds,
                    frames_received: picture.received,
                    frames_dropped: picture.dropped,
                    round_trip_ms,
                }));
                picture.recent = 0;
                picture.bytes = 0;
            }
        }
    }
}

struct Clock {
    last: Option<(u64, f64)>,
    step: f64,
}

impl Clock {
    fn new(fps: u32) -> Self {
        Self { last: None, step: 1e6 / f64::from(fps.max(1)) }
    }

    fn time(&mut self, number: u64, arrived: Duration) -> u64 {
        let arrived = arrived.as_secs_f64() * 1e6;
        let time = match self.last {
            Some((last, time)) => {
                let frames = number.saturating_sub(last) as f64;
                let expected = time + self.step * frames;
                let late = arrived - expected;
                if late.abs() > CLOCK_LIMIT_US {
                    arrived.max(time + 1.0)
                } else {
                    self.step += late * CLOCK_STEP_GAIN / frames.max(1.0);
                    (expected + late * CLOCK_GAIN).max(time + 1.0)
                }
            }
            None => arrived,
        };
        self.last = Some((number, time));
        time as u64
    }
}

struct Picture {
    codec: VideoCodec,
    start: Instant,
    clock: Clock,
    frames: Frames,
    gate: KeyframeGate,
    profile: Option<usize>,
    recent: u32,
    bytes: u64,
    received: u64,
    dropped: u64,
}

impl Picture {
    fn new(config: &Config, start: Instant) -> Self {
        Self {
            codec: config.codec,
            start,
            clock: Clock::new(config.fps),
            frames: Frames::default(),
            gate: KeyframeGate::default(),
            profile: None,
            recent: 0,
            bytes: 0,
            received: 0,
            dropped: 0,
        }
    }

    fn show(
        &mut self,
        now: Instant,
        frame: Frame,
        profiles: &[Profile],
        outbox: &Outbox,
        sink: &mut dyn EventSink,
    ) {
        self.recent += 1;
        self.received += 1;
        if let Some((first, last)) = frame.lost {
            log::debug!("lost frames {first} to {last}");
            self.dropped += last + 1 - first;
            let range = Message::default().number(1, first & 0xffff).number(2, last & 0xffff);
            outbox.lock().message(2, Message::of(CORRUPT_FRAMES).message(6, range));
        }
        let timestamp_us =
            self.clock.time(frame.number, frame.received.saturating_duration_since(self.start));
        let keyframe = is_keyframe(self.codec, &frame.data);
        let decision = self.gate.on_frame(now, keyframe, frame.lost.is_none());
        if decision.request_keyframe {
            outbox.lock().message(2, Message::of(KEYFRAME));
        }
        if !decision.deliver {
            self.dropped += 1;
            return;
        }
        let Some(profile) = profiles.get(frame.profile) else { return };
        let changed = self.profile.replace(frame.profile) != Some(frame.profile);
        if changed {
            sink.on_event(StreamEvent::VideoSize { width: profile.width, height: profile.height });
        }
        let data = if changed || keyframe { [&profile.header[..], &frame.data].concat() } else { frame.data };
        sink.on_event(StreamEvent::Video(VideoFrame {
            codec: self.codec,
            data: data.into(),
            timestamp_us,
            keyframe,
            received_at: frame.received,
        }));
    }
}

fn accept(reply: &Fields, agreement: &Agreement) -> Result<(keys::Protection, keys::Protection)> {
    if reply.number(4) != Some(1) {
        return Err(Error::NotAccepted("it wants another version".into()));
    }
    if reply.number(3) != Some(1) {
        return Err(Error::NotAccepted("it didn't take the key".into()));
    }
    match (reply.bytes(8), reply.bytes(9)) {
        (Some(public), Some(signature)) => agreement.finish(public, signature),
        _ => Err(Error::Answer("the reply has no key")),
    }
}

fn profiles(info: &Fields) -> Result<Vec<Profile>> {
    let profiles: Vec<Profile> = info
        .all(1)
        .filter_map(|size| {
            let size = Fields::read(size)?;
            let length = |field| size.number(field)?.try_into().ok();
            Some(Profile { width: length(1)?, height: length(2)?, header: size.bytes(3)?.to_vec() })
        })
        .collect();
    if profiles.is_empty() {
        return Err(Error::Answer("the stream info has no picture"));
    }
    Ok(profiles)
}

fn reason(message: &Fields) -> String {
    message.message(10).and_then(|bye| bye.text(1).map(str::to_owned)).unwrap_or_default()
}

#[cfg(test)]
mod tests;
