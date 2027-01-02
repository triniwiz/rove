use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rove_core::{EndReason, StreamEvent, VideoCodec};
use serde_json::json;
use str0m::change::SdpOffer;
use str0m::channel::ChannelId;
use str0m::format::Codec;
use str0m::media::{Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcError};

use crate::{Error, Result};

const FAREWELL: Duration = Duration::from_millis(200);
pub const TURNED_OFF: &str = "the PlayStation was turned off";
const LONGEST_WAIT: Duration = Duration::from_millis(500);

enum Command {
    Packet { from: SocketAddr, data: Vec<u8> },
    Event(StreamEvent),
}

#[derive(Clone)]
pub struct Relay(Sender<Command>);

pub struct Answer {
    pub sdp: String,
    pub candidates: Vec<String>,
}

impl Relay {
    pub fn answer(
        console: IpAddr,
        offer: &str,
        candidates: &[String],
        want_keyframe: impl Fn() + Send + 'static,
    ) -> Result<(Self, Answer)> {
        let socket = UdpSocket::bind((towards(console)?, 0))?;
        let local = socket.local_addr()?;
        let mut rtc = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .build(Instant::now());
        let own = Candidate::host(local, "udp").map_err(|e| Error::Player(e.to_string()))?;
        let line = own.to_sdp_string();
        rtc.add_local_candidate(own);
        let offer = SdpOffer::from_sdp_string(offer).map_err(|e| Error::Player(e.to_string()))?;
        let sdp = rtc.sdp_api().accept_offer(offer)?.to_sdp_string();
        for candidate in candidates {
            match Candidate::from_sdp_string(candidate) {
                Ok(candidate) => rtc.add_remote_candidate(candidate),
                Err(e) => log::debug!("skipped a candidate: {e}"),
            }
        }

        let (commands, queue) = channel();
        let socket = Arc::new(socket);
        let (reading, packets) = (socket.clone(), commands.clone());
        reading.set_read_timeout(Some(LONGEST_WAIT))?;
        let alive = Arc::new(());
        let watched = Arc::downgrade(&alive);
        std::thread::Builder::new().name("rove-relay-udp".into()).spawn(move || {
            let mut data = vec![0; 2048];
            while watched.strong_count() > 0 {
                let Ok((length, from)) = reading.recv_from(&mut data) else { continue };
                if packets.send(Command::Packet { from, data: data[..length].to_vec() }).is_err() {
                    return;
                }
            }
        })?;
        let player = Player { rtc, socket, local, audio: None, video: None, events: None, connected: false };
        std::thread::Builder::new().name("rove-relay".into()).spawn(move || {
            let _alive = alive;
            if let Err(e) = player.run(queue, want_keyframe) {
                log::warn!("relay: {e}");
            }
        })?;
        Ok((Self(commands), Answer { sdp, candidates: vec![line] }))
    }

    pub fn send(&self, event: StreamEvent) {
        self.0.send(Command::Event(event)).ok();
    }
}

fn towards(console: IpAddr) -> Result<IpAddr> {
    let any: SocketAddr = if console.is_ipv4() { ([0; 4], 0).into() } else { ([0u16; 8], 0).into() };
    let socket = UdpSocket::bind(any)?;
    socket.connect((console, 9))?;
    Ok(socket.local_addr()?.ip())
}

struct Player {
    rtc: Rtc,
    socket: Arc<UdpSocket>,
    local: SocketAddr,
    audio: Option<Mid>,
    video: Option<Mid>,
    events: Option<ChannelId>,
    connected: bool,
}

impl Player {
    fn run(mut self, queue: Receiver<Command>, want_keyframe: impl Fn()) -> Result<()> {
        let mut closing: Option<Instant> = None;
        let mut next = self.drain(&want_keyframe)?;
        while self.rtc.is_alive() {
            let now = Instant::now();
            if closing.is_some_and(|at| now >= at) {
                self.rtc.close().ok();
                self.drain(&want_keyframe)?;
                return Ok(());
            }
            let wait = next.saturating_duration_since(now).min(LONGEST_WAIT);
            match queue.recv_timeout(closing.map_or(wait, |at| wait.min(at - now))) {
                Ok(Command::Packet { from, data }) => {
                    if let Ok(contents) = data.as_slice().try_into() {
                        let receive =
                            Receive { proto: Protocol::Udp, source: from, destination: self.local, contents };
                        self.rtc.handle_input(Input::Receive(Instant::now(), receive))?;
                    }
                }
                Ok(Command::Event(event)) => {
                    if matches!(event, StreamEvent::Ended(_)) {
                        closing = Some(now + FAREWELL);
                    }
                    self.forward(event)?;
                }
                Err(RecvTimeoutError::Timeout) => self.rtc.handle_input(Input::Timeout(Instant::now()))?,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            next = self.drain(&want_keyframe)?;
        }
        Ok(())
    }

    fn drain(&mut self, want_keyframe: &impl Fn()) -> Result<Instant> {
        loop {
            match self.rtc.poll_output()? {
                Output::Timeout(at) => return Ok(at),
                Output::Transmit(packet) => {
                    if let Err(e) = self.socket.send_to(&packet.contents, packet.destination) {
                        log::trace!("relay to {}: {e}", packet.destination);
                    }
                }
                Output::Event(Event::Connected) => {
                    self.connected = true;
                    want_keyframe();
                }
                Output::Event(Event::KeyframeRequest(_)) => want_keyframe(),
                Output::Event(Event::MediaAdded(media)) => match media.kind {
                    MediaKind::Audio => self.audio = Some(media.mid),
                    MediaKind::Video => self.video = Some(media.mid),
                },
                Output::Event(Event::ChannelOpen(id, _)) => self.events = Some(id),
                Output::Event(_) => {}
            }
        }
    }

    fn forward(&mut self, event: StreamEvent) -> Result<()> {
        let told = match event {
            StreamEvent::Video(frame) => {
                let time = MediaTime::from_90khz(frame.timestamp_us * 9 / 100);
                let codec = match frame.codec {
                    VideoCodec::H264 => Codec::H264,
                    VideoCodec::H265 => Codec::H265,
                };
                return self.write(self.video, codec, frame.received_at, time, &frame.data);
            }
            StreamEvent::Audio(sound) => {
                let time = MediaTime::new(sound.timestamp_us * 48 / 1000, Frequency::FORTY_EIGHT_KHZ);
                return self.write(self.audio, Codec::Opus, Instant::now(), time, &sound.data);
            }
            StreamEvent::VideoSize { width, height } => {
                json!({ "type": "videoSize", "width": width, "height": height })
            }
            StreamEvent::Rumble(rumble) => json!({
                "type": "rumble",
                "gamepad": rumble.gamepad,
                "lowFrequency": rumble.low_frequency,
                "highFrequency": rumble.high_frequency,
                "leftTrigger": rumble.left_trigger,
                "rightTrigger": rumble.right_trigger,
                "durationMs": rumble.duration_ms,
            }),
            StreamEvent::Ended(reason) => {
                let turned_off = reason == EndReason::TurnedOff;
                let message = match reason {
                    EndReason::Failed(message) => message,
                    EndReason::TurnedOff => TURNED_OFF.into(),
                    EndReason::Stopped | EndReason::Disconnected => {
                        "the connection to the console was lost".into()
                    }
                };
                json!({ "type": "ended", "message": message, "turnedOff": turned_off })
            }
            StreamEvent::Stats(stats) => json!({ "type": "stats", "lost": stats.frames_dropped }),
            StreamEvent::State(_) => return Ok(()),
        };
        if let Some(mut channel) = self.events.and_then(|id| self.rtc.channel(id)) {
            channel.write(false, told.to_string().as_bytes())?;
        }
        Ok(())
    }

    fn write(
        &mut self,
        to: Option<Mid>,
        codec: Codec,
        now: Instant,
        time: MediaTime,
        data: &[u8],
    ) -> Result<()> {
        let Some(writer) = to.filter(|_| self.connected).and_then(|mid| self.rtc.writer(mid)) else {
            return Ok(());
        };
        let Some(kind) = writer.payload_params().find(|p| p.spec().codec == codec).map(|p| p.pt()) else {
            return Err(Error::Player(format!("it can't play {codec:?}")));
        };
        Ok(writer.write(kind, now, time, data)?)
    }
}

impl From<RtcError> for Error {
    fn from(error: RtcError) -> Self {
        Error::Player(error.to_string())
    }
}

#[cfg(test)]
mod tests;
