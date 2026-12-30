//! What the client and the console say to each other over the data channels, whichever WebRTC
//! library carries it. Feed in what happens on the channels, then send what [`Conversation::take`]
//! returns, in order.

use std::collections::VecDeque;

use rove_core::{GamepadState, StreamEvent};

use crate::channels;
use crate::input::{self, Encoder, FrameTiming, ServerReport};

/// Label and protocol of the data channels to create, all ordered and reliable. The console expects
/// all four; `chat` carries voice chat, which isn't used.
pub const CHANNELS: [(&str, &str); 4] =
    [channels::CHAT, channels::CONTROL, channels::INPUT, channels::MESSAGE];

#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    Text(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub channel: &'static str,
    pub payload: Payload,
}

pub struct Conversation {
    size: (u32, u32),
    encoder: Encoder,
    outbox: VecDeque<Outgoing>,
    /// `message`, `control`, `input`.
    open: [bool; 3],
    acknowledged: bool,
    ready: bool,
    pads_added: u32,
    early_pads: Vec<GamepadState>,
}

impl Conversation {
    /// `width` and `height` are the picture size to ask for.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            size: (width, height),
            encoder: Encoder::default(),
            outbox: VecDeque::new(),
            open: [false; 3],
            acknowledged: false,
            ready: false,
            pads_added: 0,
            early_pads: Vec::new(),
        }
    }

    /// Whether the console takes input yet.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn take(&mut self) -> Option<Outgoing> {
        self.outbox.pop_front()
    }

    /// A channel opened. `now_ms` is any steady clock, the same one in every call.
    pub fn opened(&mut self, label: &str, now_ms: f64) {
        let names = [channels::MESSAGE.0, channels::CONTROL.0, channels::INPUT.0];
        let Some(i) = names.iter().position(|n| *n == label) else { return };
        self.open[i] = true;
        if i == 0 {
            self.text(channels::MESSAGE.0, channels::handshake());
        }
        self.introduce(now_ms);
    }

    /// A message arrived.
    pub fn received(&mut self, label: &str, data: &[u8], now_ms: f64) -> Option<StreamEvent> {
        if label == channels::MESSAGE.0 {
            if !self.acknowledged && channels::is_handshake_ack(&String::from_utf8_lossy(data)) {
                self.acknowledged = true;
                self.introduce(now_ms);
            }
        } else if label == channels::INPUT.0 {
            return input::parse(data).map(|report| match report {
                ServerReport::VideoSize { width, height } => StreamEvent::VideoSize { width, height },
                ServerReport::Rumble(rumble) => StreamEvent::Rumble(rumble),
            });
        }
        None
    }

    /// Sends a controller's state. Before the console is ready, the latest state is kept for later.
    pub fn gamepad(&mut self, state: GamepadState, now_ms: f64) {
        if state.index >= 32 {
            return;
        }
        if !self.ready {
            self.early_pads.retain(|p| p.index != state.index);
            self.early_pads.push(state);
            return;
        }
        let bit = 1 << state.index;
        if self.pads_added & bit == 0 {
            self.pads_added |= bit;
            self.text(channels::CONTROL.0, channels::gamepad_changed(state.index, true));
        }
        let report = self.encoder.report(now_ms, &[], &[state]);
        self.binary(report);
    }

    /// A controller was unplugged: lets go of its buttons, then removes it.
    pub fn gamepad_removed(&mut self, index: u8, now_ms: f64) {
        self.early_pads.retain(|p| p.index != index);
        if index >= 32 || self.pads_added & (1 << index) == 0 {
            return;
        }
        self.gamepad(GamepadState { index, ..Default::default() }, now_ms);
        self.pads_added &= !(1 << index);
        self.text(channels::CONTROL.0, channels::gamepad_changed(index, false));
    }

    pub fn request_keyframe(&mut self) {
        if self.ready {
            self.text(channels::CONTROL.0, channels::keyframe_request());
        }
    }

    pub fn frame_shown(&mut self, timing: FrameTiming, now_ms: f64) {
        if self.ready {
            let report = self.encoder.report(now_ms, &[timing], &[]);
            self.binary(report);
        }
    }

    /// Introduces the client once every channel is open and the console has answered the handshake.
    fn introduce(&mut self, now_ms: f64) {
        if self.ready || !self.acknowledged || self.open != [true; 3] {
            return;
        }
        self.ready = true;
        self.text(channels::CONTROL.0, channels::authorization());
        let metadata = self.encoder.client_metadata(now_ms);
        self.binary(metadata);
        for text in channels::client_configuration(self.size.0, self.size.1) {
            self.text(channels::MESSAGE.0, text);
        }
        for pad in std::mem::take(&mut self.early_pads) {
            self.gamepad(pad, now_ms);
        }
    }

    fn text(&mut self, channel: &'static str, text: String) {
        self.outbox.push_back(Outgoing { channel, payload: Payload::Text(text) });
    }

    fn binary(&mut self, data: Vec<u8>) {
        self.outbox.push_back(Outgoing { channel: channels::INPUT.0, payload: Payload::Binary(data) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(c: &mut Conversation) -> Vec<Outgoing> {
        std::iter::from_fn(|| c.take()).collect()
    }

    fn is_text(o: &Outgoing, needle: &str) -> bool {
        matches!(&o.payload, Payload::Text(t) if t.contains(needle))
    }

    #[test]
    fn stays_quiet_until_the_console_is_ready() {
        let mut c = Conversation::new(1280, 720);
        c.gamepad(GamepadState { left_x: 0.1, ..Default::default() }, 0.0);
        c.gamepad(GamepadState { left_x: 0.2, ..Default::default() }, 0.0);
        c.opened("input", 0.0);
        c.request_keyframe();
        assert!(drain(&mut c).is_empty());
        c.opened("message", 0.0);
        assert!(is_text(&drain(&mut c)[0], "Handshake"));
        c.received("message", br#"{"type":"HandshakeAck"}"#, 0.0);
        assert!(!c.is_ready(), "control isn't open yet");
        c.opened("control", 0.0);
        let sent = drain(&mut c);
        assert!(c.is_ready() && is_text(&sent[0], "authorizationRequest"));
        let reports = sent.iter().filter(|o| matches!(o.payload, Payload::Binary(_))).count();
        assert_eq!(reports, 2, "client metadata and only the latest gamepad state");
    }

    #[test]
    fn unplugging_releases_the_buttons_first() {
        let mut c = Conversation::new(1280, 720);
        for label in ["input", "message", "control"] {
            c.opened(label, 0.0);
        }
        c.received("message", br#"{"type":"HandshakeAck"}"#, 0.0);
        c.gamepad(GamepadState { index: 1, ..Default::default() }, 0.0);
        drain(&mut c);
        c.gamepad_removed(1, 0.0);
        c.gamepad_removed(1, 0.0);
        let sent = drain(&mut c);
        assert_eq!(sent.len(), 2);
        assert!(matches!(sent[0].payload, Payload::Binary(_)) && is_text(&sent[1], "\"wasAdded\":false"));
    }
}
