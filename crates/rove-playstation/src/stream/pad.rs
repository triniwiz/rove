use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rove_core::{Buttons, GamepadState};

const REMEMBERED: usize = 8;
const STATE_PAUSE: Duration = Duration::from_millis(8);
const STATE_LIFE: Duration = Duration::from_millis(200);
const REPEATS: [u64; 4] = [20, 50, 100, 200];
const STILL: [u8; 17] =
    [0xa0, 0xff, 0x7f, 0xff, 0x7f, 0xff, 0x7f, 0xff, 0x7f, 0x99, 0x99, 0xff, 0x7f, 0xfe, 0xf7, 0xef, 0x1f];

const LEVELS: [(Buttons, u8); 10] = [
    (Buttons::DPAD_UP, 0x80),
    (Buttons::DPAD_DOWN, 0x81),
    (Buttons::DPAD_LEFT, 0x82),
    (Buttons::DPAD_RIGHT, 0x83),
    (Buttons::LEFT_SHOULDER, 0x84),
    (Buttons::RIGHT_SHOULDER, 0x85),
    (Buttons::A, 0x88),
    (Buttons::B, 0x89),
    (Buttons::X, 0x8a),
    (Buttons::Y, 0x8b),
];
const LEFT_TRIGGER: u8 = 0x86;
const RIGHT_TRIGGER: u8 = 0x87;
const SWITCHES: [(Buttons, u8); 6] = [
    (Buttons::MENU, 0x8c),
    (Buttons::VIEW, 0x8d),
    (Buttons::HOME, 0x8e),
    (Buttons::LEFT_STICK, 0x8f),
    (Buttons::RIGHT_STICK, 0x90),
    (Buttons::TOUCHPAD, 0x91),
];
const PRESSED: u8 = 0x20;

#[derive(Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: u8,
    pub number: u16,
    pub extra: u8,
    pub payload: Vec<u8>,
}

#[derive(Default)]
pub struct Pad {
    state: GamepadState,
    state_number: u16,
    state_sent: Option<Instant>,
    state_changed: bool,
    events: VecDeque<Vec<u8>>,
    history_next: u16,
    history_sent: Option<Instant>,
    repeats: usize,
}

impl Pad {
    pub fn update(&mut self, now: Instant, state: GamepadState) -> Vec<Packet> {
        let mut packets = Vec::new();
        let new = events(&self.state, &state);
        self.state_changed |= sticks(&self.state) != sticks(&state);
        self.state = state;
        for event in new {
            self.events.push_front(event);
            self.events.truncate(REMEMBERED);
            self.history_next = self.history_next.wrapping_add(1);
            packets.push(self.history());
            self.history_sent = Some(now);
            self.repeats = 0;
        }
        packets.extend(self.tick(now));
        packets
    }

    pub fn tick(&mut self, now: Instant) -> Vec<Packet> {
        let mut packets = Vec::new();
        let age = self.state_sent.map_or(STATE_LIFE, |sent| now.duration_since(sent));
        if age >= STATE_LIFE || (self.state_changed && age >= STATE_PAUSE) {
            let mut payload = STILL.to_vec();
            payload.extend(sticks(&self.state).iter().flat_map(|axis| axis.to_be_bytes()));
            payload.extend([0, 0, 1]);
            packets.push(Packet { kind: 6, number: self.state_number, extra: 0, payload });
            self.state_number = self.state_number.wrapping_add(1);
            self.state_sent = Some(now);
            self.state_changed = false;
        }
        if let (Some(sent), Some(&pause)) = (self.history_sent, REPEATS.get(self.repeats)) {
            if now.duration_since(sent) >= Duration::from_millis(pause) {
                packets.push(self.history());
                self.history_sent = Some(now);
                self.repeats += 1;
            }
        }
        packets
    }

    fn history(&self) -> Packet {
        Packet {
            kind: 1,
            number: self.history_next.wrapping_sub(1),
            extra: self.events.len() as u8 - 1,
            payload: self.events.iter().flatten().copied().collect(),
        }
    }
}

fn events(old: &GamepadState, new: &GamepadState) -> Vec<Vec<u8>> {
    let mut events = Vec::new();
    for pressed in [false, true] {
        let changed =
            |button| old.buttons.contains(button) != pressed && new.buttons.contains(button) == pressed;
        for (button, code) in LEVELS {
            if changed(button) {
                events.push(vec![0x80, code, if pressed { 0xff } else { 0 }]);
            }
        }
        for (button, code) in SWITCHES {
            if changed(button) {
                events.push(vec![0x80, code + if pressed { PRESSED } else { 0 }]);
            }
        }
    }
    for (code, old, new) in [
        (LEFT_TRIGGER, old.left_trigger, new.left_trigger),
        (RIGHT_TRIGGER, old.right_trigger, new.right_trigger),
    ] {
        if level(old) != level(new) {
            events.push(vec![0x80, code, level(new)]);
        }
    }
    events
}

fn level(trigger: f32) -> u8 {
    (trigger.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn sticks(state: &GamepadState) -> [i16; 4] {
    [state.left_x, -state.left_y, state.right_x, -state.right_y]
        .map(|axis| (axis.clamp(-1.0, 1.0) * 32767.0).round() as i16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    fn payloads(packets: &[Packet], kind: u8) -> Vec<(u16, u8, String)> {
        packets
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| (p.number, p.extra, hex::encode(&p.payload)))
            .collect()
    }

    #[test]
    fn sends_each_button_change() {
        let (mut pad, now) = (Pad::default(), Instant::now());
        let press = GamepadState { buttons: Buttons::A, ..Default::default() };
        let packets = pad.update(now, press);
        assert_eq!(payloads(&packets, 1), [(0, 0, "8088ff".into())]);
        let rest = "a0ff7fff7fff7fff7f9999ff7ffef7ef1f0000000000000000000001";
        assert_eq!(payloads(&packets, 6), [(0, 0, rest.into())]);
        let options = GamepadState { buttons: Buttons::MENU, left_trigger: 0.5, ..Default::default() };
        assert_eq!(
            payloads(&pad.update(now, options), 1),
            [
                (1, 1, "8088008088ff".into()),
                (2, 2, "80ac8088008088ff".into()),
                (3, 3, "80868080ac8088008088ff".into())
            ]
        );
        assert_eq!(pad.update(now, options), []);
    }

    #[test]
    fn repeats_the_last_events() {
        let (mut pad, now) = (Pad::default(), Instant::now());
        pad.update(now, GamepadState { buttons: Buttons::B, ..Default::default() });
        let mut repeats = Vec::new();
        for ms in 1..=1000 {
            let packets = pad.tick(now + Duration::from_millis(ms));
            repeats.extend(payloads(&packets, 1).into_iter().map(|packet| (ms, packet)));
        }
        let same = (0, 0, "8089ff".to_owned());
        assert_eq!(repeats, [20, 70, 170, 370].map(|ms| (ms, same.clone())));
    }

    #[test]
    fn spaces_out_stick_changes() {
        let (mut pad, now) = (Pad::default(), Instant::now());
        pad.update(now, GamepadState::default());
        let moved = GamepadState { left_x: 1.0, left_y: 1.0, right_x: -0.5, ..Default::default() };
        assert_eq!(pad.update(now + Duration::from_millis(1), moved), []);
        let packets = pad.tick(now + Duration::from_millis(8));
        assert_eq!(packets[0].payload[17..], [0x7f, 0xff, 0x80, 0x01, 0xc0, 0x00, 0, 0, 0, 0, 1]);
        assert_eq!(packets[0].number, 1);
        assert_eq!(pad.tick(now + Duration::from_millis(16)), []);
        assert_eq!(pad.tick(now + Duration::from_millis(208)).len(), 1);
    }
}
