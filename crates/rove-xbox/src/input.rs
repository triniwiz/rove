//! The binary format of the `input` data channel. Everything is little-endian.

use rove_core::{Buttons, GamepadState, Rumble};

/// The highest input version these reports follow.
pub const VERSION: u32 = 9;

const REPORT_FRAME_METADATA: u16 = 1;
const REPORT_GAMEPAD: u16 = 2;
const REPORT_CLIENT_METADATA: u16 = 8;
const REPORT_SERVER_METADATA: u16 = 16;
const REPORT_RUMBLE: u16 = 128;

/// When a video frame passed each stage, in milliseconds on the client's clock. The console adapts
/// its encoder to these.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameTiming {
    pub rtp_time: u32,
    pub first_packet_ms: u32,
    pub submitted_ms: u32,
    pub decoded_ms: u32,
    pub rendered_ms: u32,
}

#[derive(Default)]
pub struct Encoder {
    sequence: u32,
}

impl Encoder {
    /// The first report on the channel: how many touch points the client has.
    pub fn client_metadata(&mut self, now_ms: f64) -> Vec<u8> {
        let mut out = self.header(REPORT_CLIENT_METADATA, now_ms);
        out.push(0);
        out
    }

    pub fn report(&mut self, now_ms: f64, frames: &[FrameTiming], pads: &[GamepadState]) -> Vec<u8> {
        let mut kinds = 0;
        if !frames.is_empty() {
            kinds |= REPORT_FRAME_METADATA;
        }
        if !pads.is_empty() {
            kinds |= REPORT_GAMEPAD;
        }
        let mut out = self.header(kinds, now_ms);
        if !frames.is_empty() {
            let frames = &frames[..frames.len().min(u8::MAX as usize)];
            out.push(frames.len() as u8);
            for f in frames {
                let now = now_ms as u32;
                for v in
                    [f.rtp_time, f.first_packet_ms, f.submitted_ms, f.decoded_ms, f.rendered_ms, now, now]
                {
                    out.extend(v.to_le_bytes());
                }
            }
        }
        if !pads.is_empty() {
            let pads = &pads[..pads.len().min(u8::MAX as usize)];
            out.push(pads.len() as u8);
            for pad in pads {
                write_pad(&mut out, pad);
            }
        }
        out
    }

    fn header(&mut self, kinds: u16, now_ms: f64) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        out.extend(kinds.to_le_bytes());
        out.extend(self.sequence.to_le_bytes());
        out.extend(now_ms.to_le_bytes());
        self.sequence = self.sequence.wrapping_add(1);
        out
    }
}

fn write_pad(out: &mut Vec<u8>, pad: &GamepadState) {
    let axis = |v: f32| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes();
    let trigger = |v: f32| ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes();
    out.push(pad.index);
    out.extend(button_mask(pad.buttons).to_le_bytes());
    out.extend(axis(pad.left_x));
    out.extend(axis(pad.left_y));
    out.extend(axis(pad.right_x));
    out.extend(axis(pad.right_y));
    out.extend(trigger(pad.left_trigger));
    out.extend(trigger(pad.right_trigger));
    // Which controls are physical and which are on a touch screen.
    out.extend(1u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
}

fn button_mask(buttons: Buttons) -> u16 {
    const MAP: [(Buttons, u16); 15] = [
        (Buttons::HOME, 1 << 1),
        (Buttons::MENU, 1 << 2),
        (Buttons::VIEW, 1 << 3),
        (Buttons::A, 1 << 4),
        (Buttons::B, 1 << 5),
        (Buttons::X, 1 << 6),
        (Buttons::Y, 1 << 7),
        (Buttons::DPAD_UP, 1 << 8),
        (Buttons::DPAD_DOWN, 1 << 9),
        (Buttons::DPAD_LEFT, 1 << 10),
        (Buttons::DPAD_RIGHT, 1 << 11),
        (Buttons::LEFT_SHOULDER, 1 << 12),
        (Buttons::RIGHT_SHOULDER, 1 << 13),
        (Buttons::LEFT_STICK, 1 << 14),
        (Buttons::RIGHT_STICK, 1 << 15),
    ];
    MAP.iter().filter(|(b, _)| buttons.contains(*b)).fold(0, |mask, (_, bit)| mask | bit)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ServerReport {
    VideoSize { width: u32, height: u32 },
    Rumble(Rumble),
}

/// Parses a report from the console. Unknown and truncated reports are `None`.
pub fn parse(data: &[u8]) -> Option<ServerReport> {
    let kind = u16::from_le_bytes(data.get(..2)?.try_into().ok()?);
    let body = &data[2..];
    let u32_at = |i: usize| Some(u32::from_le_bytes(body.get(i..i + 4)?.try_into().ok()?));
    if kind & REPORT_SERVER_METADATA != 0 {
        return Some(ServerReport::VideoSize { height: u32_at(0)?, width: u32_at(4)? });
    }
    if kind & REPORT_RUMBLE != 0 {
        let b: &[u8; 11] = body.get(..11)?.try_into().ok()?;
        // b[0] is the motor layout; four motors is the only one defined.
        let percent = |v: u8| f32::from(v.min(100)) / 100.0;
        return Some(ServerReport::Rumble(Rumble {
            gamepad: b[1],
            low_frequency: percent(b[2]),
            high_frequency: percent(b[3]),
            left_trigger: percent(b[4]),
            right_trigger: percent(b[5]),
            duration_ms: u16::from_le_bytes([b[6], b[7]]),
            delay_ms: u16::from_le_bytes([b[8], b[9]]),
            repeat: b[10],
        }));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamepad_report_layout() {
        let mut encoder = Encoder::default();
        assert_eq!(encoder.client_metadata(0.0).len(), 15);
        let pad = GamepadState {
            index: 0,
            buttons: Buttons::A | Buttons::HOME | Buttons::RIGHT_STICK,
            left_x: -1.0,
            left_y: 1.0,
            right_trigger: 1.0,
            ..Default::default()
        };
        let r = encoder.report(1.5, &[], &[pad]);
        assert_eq!(r.len(), 14 + 1 + 23);
        assert_eq!(r[..2], 2u16.to_le_bytes());
        assert_eq!(r[2..6], 1u32.to_le_bytes(), "the sequence number goes up");
        assert_eq!(r[6..14], 1.5f64.to_le_bytes());
        assert_eq!(r[14], 1);
        assert_eq!(r[16..18], (0x8012u16).to_le_bytes());
        assert_eq!(r[18..20], (-32767i16).to_le_bytes());
        assert_eq!(r[20..22], 32767i16.to_le_bytes(), "stick up is positive");
        assert_eq!(r[28..30], u16::MAX.to_le_bytes());
    }

    #[test]
    fn frame_timing_comes_before_gamepads() {
        let frame = FrameTiming { rtp_time: 7, ..Default::default() };
        let r = Encoder::default().report(0.0, &[frame], &[GamepadState::default()]);
        assert_eq!(r[..2], 3u16.to_le_bytes());
        assert_eq!(r.len(), 14 + 1 + 28 + 1 + 23);
        assert_eq!(r[15..19], 7u32.to_le_bytes());
    }

    #[test]
    fn parses_console_reports() {
        let mut size = vec![16, 0];
        size.extend(1080u32.to_le_bytes());
        size.extend(1920u32.to_le_bytes());
        assert_eq!(parse(&size), Some(ServerReport::VideoSize { width: 1920, height: 1080 }));

        let rumble = [128, 0, 0, 1, 50, 100, 0, 255, 0xf4, 0x01, 0, 0, 3];
        let Some(ServerReport::Rumble(r)) = parse(&rumble) else { panic!() };
        assert_eq!((r.gamepad, r.low_frequency, r.high_frequency), (1, 0.5, 1.0));
        assert_eq!((r.right_trigger, r.duration_ms, r.repeat), (1.0, 500, 3));

        for n in 0..size.len() {
            assert_eq!(parse(&size[..n]), None);
        }
        assert_eq!(parse(&rumble[..12]), None);
    }
}
