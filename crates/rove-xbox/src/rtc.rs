//! The WebRTC connection: one thread owns it, and everything reaches that thread through a channel.

use std::net::{SocketAddr, UdpSocket};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rove_core::{
    AudioPacket, EndReason, EventSink, GamepadState, KeyframeGate, SessionState, StreamEvent, StreamStats,
    VideoCodec, VideoFrame,
};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::channel::{ChannelConfig, ChannelId};
use str0m::format::Codec;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

use crate::input::FrameTiming;
use crate::sdp::MidMap;
use crate::signalling::StopFlag;
use crate::{net, Conversation, Error, Outgoing, Payload, Result, CHANNELS};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the connection may be gone before the session ends: Wi-Fi roaming takes a few seconds.
const RECONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub enum Command {
    Packet { local: SocketAddr, from: SocketAddr, data: Vec<u8> },
    Gamepad(GamepadState),
    Keyframe,
    Stop,
}

pub struct Offer {
    /// For the console: with browser-style media IDs.
    pub sdp: String,
    pub candidates: Vec<String>,
    mids: MidMap,
    pending: SdpPendingOffer,
}

pub struct Connection {
    rtc: Rtc,
    sockets: Vec<Arc<UdpSocket>>,
    channels: Vec<(ChannelId, &'static str)>,
    video: Mid,
    started: Instant,
    conversation: Conversation,
    gate: KeyframeGate,
    stats: StatsCounter,
    connected: bool,
    lost_at: Option<Instant>,
}

impl Connection {
    pub fn offer(
        size: (u32, u32),
        stun_server: Option<&str>,
        include_loopback: bool,
    ) -> Result<(Self, Offer)> {
        let mut config = Rtc::builder()
            .set_crypto_provider(crypto())
            .clear_codecs()
            .enable_opus(true, false)
            .set_stats_interval(Some(Duration::from_secs(1)));
        // Best profile first: Main, Constrained Baseline, Baseline.
        for (pt, rtx, profile) in [(102, 103, 0x4d001f), (104, 105, 0x42e01f), (106, 107, 0x42001f)] {
            config.codec_config().add_h264(pt.into(), Some(rtx.into()), true, profile);
        }
        let mut rtc = config.build(Instant::now());

        let sockets = net::bind_sockets(include_loopback)?;
        let mut candidates = Vec::new();
        let mut add = |rtc: &mut Rtc, candidate: Candidate| {
            if let Some(c) = rtc.add_local_candidate(candidate) {
                candidates.push(c.to_sdp_string());
            }
        };
        for socket in &sockets {
            let candidate = Candidate::host(socket.local_addr()?, "udp");
            add(&mut rtc, candidate.map_err(|e| Error::Rtc(e.to_string()))?);
        }
        if let Some((server, socket)) = stun_server.zip(sockets.first()) {
            let base = socket.local_addr()?;
            match net::public_address(socket, server) {
                Some(public) if public != base => {
                    if let Ok(candidate) = Candidate::server_reflexive(public, base, "udp") {
                        add(&mut rtc, candidate);
                    }
                }
                Some(_) => {}
                None => log::warn!("no answer from the STUN server; only the local network will work"),
            }
        }

        let mut change = rtc.sdp_api();
        change.add_media(MediaKind::Audio, Direction::SendRecv, None, None, None);
        let video = change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
        let channels = CHANNELS
            .iter()
            .map(|(label, protocol)| {
                let id = change.add_channel_with_config(ChannelConfig {
                    label: (*label).into(),
                    protocol: (*protocol).into(),
                    ..Default::default()
                });
                (id, *label)
            })
            .collect();
        let (offer, pending) = change.apply().ok_or(Error::Rtc("empty offer".into()))?;
        let (mids, sdp) = MidMap::rename_offer(&offer.to_sdp_string());

        let connection = Self {
            rtc,
            sockets: sockets.into_iter().map(Arc::new).collect(),
            channels,
            video,
            started: Instant::now(),
            conversation: Conversation::new(size.0, size.1),
            gate: Default::default(),
            stats: StatsCounter::new(),
            connected: false,
            lost_at: None,
        };
        Ok((connection, Offer { sdp, candidates, mids, pending }))
    }

    pub fn accept(&mut self, offer: Offer, answer: &str) -> Result<()> {
        let answer = SdpAnswer::from_sdp_string(&offer.mids.restore_answer(answer))
            .map_err(|e| Error::Rtc(format!("the console's SDP: {e}")))?;
        self.rtc.sdp_api().accept_answer(offer.pending, answer)?;
        Ok(())
    }

    /// Runs until the stream ends.
    pub fn run(
        mut self,
        remote: Vec<Candidate>,
        commands: Receiver<Command>,
        packets: Sender<Command>,
        stop: &Arc<StopFlag>,
        sink: &mut dyn EventSink,
    ) -> Result<EndReason> {
        for socket in &self.sockets {
            read_packets(socket.clone(), packets.clone(), stop.clone())?;
        }
        drop(packets);

        let mut deadline = self.drain(sink)?;
        for candidate in remote {
            self.rtc.add_remote_candidate(candidate);
            deadline = self.drain(sink)?;
        }

        loop {
            if stop.is_set() {
                return Ok(EndReason::Stopped);
            }
            let now = Instant::now();
            if !self.rtc.is_alive() || self.lost_at.is_some_and(|t| now - t > RECONNECT_TIMEOUT) {
                return Ok(EndReason::Disconnected);
            }
            if !self.connected && now - self.started > CONNECT_TIMEOUT {
                return Err(Error::Timeout("connecting to the console"));
            }

            let wait = deadline.saturating_duration_since(now).min(Duration::from_millis(500));
            match commands.recv_timeout(wait) {
                Ok(Command::Packet { local, from, data }) => {
                    // Anyone can send to our ports, so a malformed packet isn't an error.
                    if let Ok(contents) = data.as_slice().try_into() {
                        let receive =
                            Receive { proto: Protocol::Udp, source: from, destination: local, contents };
                        self.rtc.handle_input(Input::Receive(Instant::now(), receive))?;
                    }
                }
                Ok(Command::Gamepad(state)) => {
                    let now = self.ms(Instant::now());
                    self.conversation.gamepad(state, now);
                }
                Ok(Command::Keyframe) => self.request_keyframe(),
                Ok(Command::Stop) => {
                    self.rtc.close().ok();
                    self.drain(sink).ok();
                    return Ok(EndReason::Stopped);
                }
                Err(RecvTimeoutError::Timeout) => self.rtc.handle_input(Input::Timeout(Instant::now()))?,
                Err(RecvTimeoutError::Disconnected) => return Ok(EndReason::Stopped),
            }
            deadline = self.drain(sink)?;
        }
    }

    /// Handles everything str0m has to say, and returns when it next wants to be called.
    fn drain(&mut self, sink: &mut dyn EventSink) -> Result<Instant> {
        loop {
            match self.rtc.poll_output()? {
                Output::Transmit(t) => {
                    let socket = self.sockets.iter().find(|s| s.local_addr().is_ok_and(|a| a == t.source));
                    if let Some(socket) = socket {
                        // Some candidates are unreachable by nature; ICE copes with the loss.
                        if let Err(e) = socket.send_to(&t.contents, t.destination) {
                            log::trace!("send to {}: {e}", t.destination);
                        }
                    }
                }
                Output::Event(event) => self.event(event, sink),
                // str0m allows one write per poll cycle.
                Output::Timeout(at) => match self.conversation.take() {
                    Some(Outgoing { channel, payload }) => {
                        let id = self.channels.iter().find(|(_, label)| *label == channel).map(|(id, _)| *id);
                        if let Some(mut channel) = id.and_then(|id| self.rtc.channel(id)) {
                            match payload {
                                Payload::Text(text) => channel.write(false, text.as_bytes())?,
                                Payload::Binary(data) => channel.write(true, &data)?,
                            };
                        }
                    }
                    None => return Ok(at),
                },
            }
        }
    }

    fn event(&mut self, event: Event, sink: &mut dyn EventSink) {
        match event {
            Event::Connected => {
                self.connected = true;
                sink.on_event(StreamEvent::State(SessionState::Streaming));
            }
            Event::IceConnectionStateChange(state) => {
                log::info!("ICE: {state:?}");
                self.lost_at =
                    (self.connected && state == IceConnectionState::Disconnected).then(Instant::now);
            }
            Event::ChannelOpen(_, label) => {
                log::debug!("channel open: {label}");
                let now = self.ms(Instant::now());
                self.conversation.opened(&label, now);
            }
            Event::ChannelData(data) => {
                let now = self.ms(Instant::now());
                if let Some((_, label)) = self.channels.iter().find(|(id, _)| *id == data.id) {
                    if let Some(event) = self.conversation.received(label, &data.data, now) {
                        sink.on_event(event);
                    }
                }
            }
            Event::MediaData(data) => self.media(data, sink),
            Event::PeerStats(peer) => {
                let rtt = peer.rtt.or(peer.selected_candidate_pair.and_then(|p| p.current_round_trip_time));
                sink.on_event(StreamEvent::Stats(self.stats.take(rtt)));
            }
            _ => {}
        }
    }

    fn request_keyframe(&mut self) {
        if let Some(mut writer) = self.rtc.writer(self.video) {
            // Fails until the first video packet, when there's nothing to repair yet.
            writer.request_keyframe(None, KeyframeRequestKind::Pli).ok();
        }
        self.conversation.request_keyframe();
    }

    fn media(&mut self, data: MediaData, sink: &mut dyn EventSink) {
        let timestamp_us = (data.time.as_seconds() * 1e6) as u64;
        match data.params.spec().codec {
            Codec::Opus => sink.on_event(StreamEvent::Audio(AudioPacket {
                data: data.data,
                timestamp_us,
                contiguous: data.contiguous,
            })),
            Codec::H264 => {
                let now = Instant::now();
                let keyframe = data.is_keyframe();
                let decision = self.gate.on_frame(now, keyframe, data.contiguous);
                if decision.request_keyframe {
                    self.request_keyframe();
                }
                self.stats.frame(data.data.len(), decision.deliver);
                if !decision.deliver {
                    return;
                }
                let (rtp_time, received_at) = (data.time.numer() as u32, data.network_time);
                sink.on_event(StreamEvent::Video(VideoFrame {
                    codec: VideoCodec::H264,
                    data: data.data,
                    timestamp_us,
                    keyframe,
                    received_at,
                }));
                // Nothing reports back from the decoder, so this is when the frame was handed to it.
                let handed_over = self.ms(Instant::now());
                let timing = FrameTiming {
                    rtp_time,
                    first_packet_ms: self.ms(received_at) as u32,
                    submitted_ms: self.ms(now) as u32,
                    decoded_ms: handed_over as u32,
                    rendered_ms: handed_over as u32,
                };
                self.conversation.frame_shown(timing, handed_over);
            }
            other => log::debug!("ignored {other:?} media"),
        }
    }

    fn ms(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.started).as_secs_f64() * 1000.0
    }
}

fn crypto() -> Arc<str0m::config::CryptoProvider> {
    Arc::new(str0m::crypto::from_feature_flags())
}

fn read_packets(socket: Arc<UdpSocket>, packets: Sender<Command>, stop: Arc<StopFlag>) -> Result<()> {
    let local = socket.local_addr()?;
    socket.set_read_timeout(Some(Duration::from_millis(250)))?;
    std::thread::Builder::new().name("rove-udp".into()).spawn(move || {
        let mut buf = vec![0u8; 2048];
        while !stop.is_set() {
            // Timeouts, and errors a previous send caused (Windows reports those here).
            let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
            if packets.send(Command::Packet { local, from, data: buf[..n].to_vec() }).is_err() {
                return;
            }
        }
    })?;
    Ok(())
}

struct StatsCounter {
    since: Instant,
    frames: u32,
    bytes: usize,
    total: StreamStats,
}

impl StatsCounter {
    fn new() -> Self {
        Self { since: Instant::now(), frames: 0, bytes: 0, total: StreamStats::default() }
    }

    fn frame(&mut self, bytes: usize, delivered: bool) {
        self.frames += 1;
        self.bytes += bytes;
        self.total.frames_received += 1;
        self.total.frames_dropped += u64::from(!delivered);
    }

    fn take(&mut self, rtt: Option<Duration>) -> StreamStats {
        let seconds = self.since.elapsed().as_secs_f32().max(0.001);
        self.total.fps = self.frames as f32 / seconds;
        self.total.video_kbps = self.bytes as f32 * 8.0 / 1000.0 / seconds;
        self.total.round_trip_ms = rtt.map(|d| d.as_secs_f32() * 1000.0);
        (self.since, self.frames, self.bytes) = (Instant::now(), 0, 0);
        self.total
    }
}
