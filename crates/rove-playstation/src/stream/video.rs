use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rove_core::VideoCodec;

use super::fec::restore;

const PATIENCE: Duration = Duration::from_millis(16);
const MOST_WAITING: usize = 16;
const MOST_UNITS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub frame: u16,
    pub index: usize,
    pub total: usize,
    pub repairs: usize,
    pub profile: usize,
}

impl Unit {
    pub fn read(packet: &[u8]) -> Option<(Self, usize)> {
        let start = if packet.first()? & 0x10 == 0 { 21 } else { 24 };
        if packet.len() <= start {
            return None;
        }
        let bits = u32::from_be_bytes(packet[5..9].try_into().ok()?);
        let unit = Self {
            frame: u16::from_be_bytes([packet[3], packet[4]]),
            index: (bits >> 21) as usize,
            total: (bits >> 10 & 0x7ff) as usize + 1,
            repairs: (bits & 0x3ff) as usize,
            profile: usize::from(packet[20] >> 5),
        };
        let valid = unit.index < unit.total && unit.repairs < unit.total && unit.total <= MOST_UNITS;
        valid.then_some((unit, start))
    }
}

struct Partial {
    units: Vec<Option<Vec<u8>>>,
    sources: usize,
    profile: usize,
    size: usize,
    received: Instant,
    complete: Option<(Instant, Vec<u8>)>,
}

impl Partial {
    fn add(&mut self, now: Instant, unit: Unit, payload: &[u8]) {
        if self.complete.is_some() || unit.total != self.units.len() || payload.len() < 2 {
            return;
        }
        let padding = usize::from(u16::from_be_bytes([payload[0], payload[1]]));
        self.size = if unit.index < self.sources { payload.len() + padding } else { payload.len() };
        self.units[unit.index] = Some(payload.to_vec());
        if self.units.iter().flatten().count() >= self.sources {
            self.complete = self.join().map(|data| (now, data));
        }
    }

    fn join(&mut self) -> Option<Vec<u8>> {
        if self.units[..self.sources].iter().any(Option::is_none) {
            for unit in self.units.iter_mut().flatten() {
                unit.resize(self.size, 0);
            }
            if !restore(&mut self.units, self.sources) {
                return None;
            }
        }
        let mut frame = Vec::with_capacity(self.sources * self.size);
        for unit in self.units[..self.sources].iter().flatten() {
            let padding = usize::from(u16::from_be_bytes([unit[0], unit[1]]));
            let end = if unit.len() == self.size { self.size.checked_sub(padding)? } else { unit.len() };
            frame.extend_from_slice(unit.get(2..end)?);
        }
        Some(frame)
    }
}

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub number: u64,
    pub profile: usize,
    pub data: Vec<u8>,
    pub received: Instant,
    pub lost: Option<(u64, u64)>,
}

pub struct Frames {
    partial: BTreeMap<u64, Partial>,
    next: u64,
}

impl Default for Frames {
    fn default() -> Self {
        Self { partial: BTreeMap::new(), next: 1 }
    }
}

impl Frames {
    pub fn add(&mut self, now: Instant, unit: Unit, payload: &[u8]) {
        let Some(number) = extend(self.next, unit.frame).filter(|&number| number >= self.next) else {
            return;
        };
        let partial = self.partial.entry(number).or_insert_with(|| Partial {
            units: vec![None; unit.total],
            sources: unit.total - unit.repairs,
            profile: unit.profile,
            size: 0,
            received: now,
            complete: None,
        });
        partial.add(now, unit, payload);
    }

    pub fn take(&mut self, now: Instant) -> Option<Frame> {
        let (&number, (since, _)) =
            self.partial.iter().find_map(|(number, partial)| Some((number, partial.complete.as_ref()?)))?;
        let waiting = number != self.next;
        if waiting && now.duration_since(*since) < PATIENCE && self.partial.len() < MOST_WAITING {
            return None;
        }
        let partial = self.partial.remove(&number)?;
        let lost = waiting.then_some((self.next, number - 1));
        self.next = number + 1;
        self.partial = self.partial.split_off(&self.next);
        let (_, data) = partial.complete?;
        Some(Frame { number, profile: partial.profile, data, received: partial.received, lost })
    }
}

pub fn extend(near: u64, low: u16) -> Option<u64> {
    near.checked_add_signed((low.wrapping_sub(near as u16) as i16).into())
}

pub fn is_keyframe(codec: VideoCodec, data: &[u8]) -> bool {
    data.windows(4).filter(|window| window[..3] == [0, 0, 1]).any(|window| match codec {
        VideoCodec::H264 => window[3] & 0x1f == 5,
        VideoCodec::H265 => (16..=21).contains(&(window[3] >> 1 & 0x3f)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;
    use crate::stream::keys::{tests::directions, Incoming};

    const PACKETS: [&str; 3] = [
        "0200640007000008010661cd8d4300001000000000180e2f4031a706fd174e6739e97848ead5b4",
        "020065000700200801066f7532d300001030000000e654bbe757a47ec244207b9f",
        "02006600070040080106c7df7fad0000105000000050e503ff60b8282a2b7ed1ea2a8ac6eaa7ec",
    ];
    const FRAME: &str = "000000012801acadbeef00112233445566778899aabbccddeeff";

    fn unit(frame: u16) -> Unit {
        Unit { frame, index: 0, total: 1, repairs: 0, profile: 0 }
    }

    #[test]
    fn joins_a_frame_from_any_two_units() {
        for missing in 0..3 {
            let mut frames = Frames { next: 7, ..Frames::default() };
            let mut incoming = Incoming::new(directions().1);
            let now = Instant::now();
            for (i, packet) in PACKETS.iter().enumerate().filter(|(i, _)| *i != missing) {
                let mut packet = hex::decode(packet).unwrap();
                let position = incoming.check(&mut packet).unwrap();
                let (unit, start) = Unit::read(&packet).unwrap();
                assert_eq!(unit, Unit { frame: 7, index: i, total: 3, repairs: 1, profile: 0 });
                incoming.apply(position, &mut packet[start..]);
                assert_eq!(frames.take(now), None);
                frames.add(now, unit, &packet[start..]);
            }
            let frame = frames.take(now).unwrap();
            assert_eq!((hex::encode(&frame.data).as_str(), frame.number, frame.lost), (FRAME, 7, None));
        }
    }

    #[test]
    fn keeps_frames_in_order() {
        let (mut frames, now) = (Frames::default(), Instant::now());
        frames.add(now, unit(2), b"\0\0b");
        assert_eq!(frames.take(now), None);
        frames.add(now, unit(1), b"\0\0a");
        assert_eq!(frames.take(now).unwrap().data, b"a");
        assert_eq!(frames.take(now).unwrap().data, b"b");
        frames.add(now, unit(2), b"\0\0b");
        assert_eq!(frames.take(now), None);
    }

    #[test]
    fn goes_on_without_lost_frames() {
        let (mut frames, now) = (Frames::default(), Instant::now());
        frames.add(now, unit(4), b"\0\0d");
        assert_eq!(frames.take(now), None);
        let frame = frames.take(now + PATIENCE).unwrap();
        assert_eq!((frame.number, frame.lost), (4, Some((1, 3))));
    }

    #[test]
    fn counts_past_16_bits() {
        assert_eq!(extend(0xfffe, 3), Some(0x1_0003));
        assert_eq!(extend(0x1_0003, 0xfffe), Some(0xfffe));
        assert_eq!(extend(1, 0xfffe), None);
    }

    #[test]
    fn ignores_broken_units() {
        assert_eq!(Unit::read(&[2; 20]), None);
        let mut packet = hex::decode(PACKETS[0]).unwrap();
        packet[5] = 0xff;
        assert_eq!(Unit::read(&packet), None);
        let (mut frames, now) = (Frames::default(), Instant::now());
        frames.add(now, unit(1), b"\0");
        frames.add(now, unit(1), b"\xff\xffabc");
        assert!(frames.take(now).is_none_or(|frame| frame.data == b"abc" || frame.data.is_empty()));
    }

    #[test]
    fn finds_keyframes() {
        assert!(is_keyframe(VideoCodec::H264, b"\0\0\0\x01\x67\0\0\0\x01\x65\x88"));
        assert!(!is_keyframe(VideoCodec::H264, b"\0\0\0\x01\x41\x9a"));
        assert!(is_keyframe(VideoCodec::H265, b"\0\0\0\x01\x2a\x01"));
        assert!(!is_keyframe(VideoCodec::H265, b"\0\0\0\x01\x02\x01"));
    }
}
