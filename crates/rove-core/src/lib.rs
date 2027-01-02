//! What every remote play backend has in common.
//!
//! A backend signs in and finds consoles in its own way, then hands back a [`Session`]. From there
//! on the rest of the app can't tell backends apart: encoded video and Opus audio come out through
//! an [`EventSink`], and controller state goes in through [`Session::send_gamepad`].

mod gamepad;
mod gate;

pub use gamepad::{Buttons, GamepadState, Rumble};
pub use gate::{GateDecision, KeyframeGate};

use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    H265,
}

/// One encoded picture, in Annex B format (NAL units separated by start codes).
#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub codec: VideoCodec,
    pub data: Arc<[u8]>,
    /// Presentation time in microseconds, on the stream's own clock.
    pub timestamp_us: u64,
    pub keyframe: bool,
    /// When the first packet of the frame arrived.
    pub received_at: Instant,
}

/// One Opus packet: 48 kHz stereo.
#[derive(Debug, Clone)]
pub struct AudioPacket {
    pub data: Arc<[u8]>,
    /// Presentation time in microseconds, on the stream's own clock.
    pub timestamp_us: u64,
    /// False when packets before this one were lost, so the decoder can conceal the gap.
    pub contiguous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// Waiting for the console to wake up and get ready.
    Provisioning,
    /// The console is ready; setting up the media connection.
    Connecting,
    Streaming,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StreamStats {
    pub fps: f32,
    pub video_kbps: f32,
    pub frames_received: u64,
    /// Frames held back after a loss, while waiting for a keyframe.
    pub frames_dropped: u64,
    pub round_trip_ms: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndReason {
    /// [`Session::stop`] was called, or the session was dropped.
    Stopped,
    /// The connection was lost, or the console ended the session.
    Disconnected,
    TurnedOff,
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    State(SessionState),
    Video(VideoFrame),
    Audio(AudioPacket),
    VideoSize {
        width: u32,
        height: u32,
    },
    Rumble(Rumble),
    Stats(StreamStats),
    /// Always the last event of a session.
    Ended(EndReason),
}

/// Receives a session's events on the session's own thread. Media is delivered here too, so an
/// implementation must hand work off rather than block.
pub trait EventSink: Send + 'static {
    fn on_event(&mut self, event: StreamEvent);
}

impl<F: FnMut(StreamEvent) + Send + 'static> EventSink for F {
    fn on_event(&mut self, event: StreamEvent) {
        self(event)
    }
}

/// A running stream. Dropping it stops the stream.
pub trait Session: Send + Sync {
    /// Sends the controller's full state. Call it whenever the state changes.
    fn send_gamepad(&self, state: GamepadState);

    /// Asks for a picture that decodes on its own, for example after the decoder was reset.
    fn request_keyframe(&self);

    /// Ends the stream. Returns immediately; [`StreamEvent::Ended`] follows.
    fn stop(&self);
}
