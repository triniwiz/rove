use super::video::extend;

const LONGEST_GAP: u64 = 50;
const HAPTICS: u8 = 2;

#[derive(Debug, PartialEq, Eq)]
pub struct Sound {
    pub number: u64,
    pub data: Vec<u8>,
    pub contiguous: bool,
}

pub struct Layout {
    pub haptics: bool,
    frame: u16,
    size: usize,
    sources: usize,
    older: usize,
    start: usize,
}

impl Layout {
    pub fn read(packet: &[u8]) -> Option<Self> {
        let marker = if packet.first()? & 0x10 == 0 { 19 } else { 22 };
        if packet.len() <= marker + 1 {
            return None;
        }
        let layout = Self {
            haptics: packet[marker] == HAPTICS,
            frame: u16::from_be_bytes([packet[3], packet[4]]),
            size: usize::from(packet[7]),
            older: usize::from(packet[8] >> 4),
            sources: usize::from(packet[8] & 0xf),
            start: marker + 1,
        };
        let units = usize::from(packet[6]) + 1;
        let valid = layout.sources > 0
            && layout.size > 0
            && layout.sources + layout.older == units
            && packet.len() - layout.start == layout.size * units;
        valid.then_some(layout)
    }

    pub fn payload<'a>(&self, packet: &'a mut [u8]) -> &'a mut [u8] {
        &mut packet[self.start..]
    }
}

#[derive(Default)]
pub struct Sounds {
    next: Option<u64>,
}

impl Sounds {
    pub fn add(&mut self, layout: &Layout, payload: &[u8]) -> Vec<Sound> {
        let Some(first) = extend(self.next.unwrap_or(layout.frame.into()), layout.frame) else {
            return Vec::new();
        };
        let end = first + layout.sources as u64;
        let mut next = self.next.unwrap_or(first);
        let mut contiguous = true;
        if end.saturating_sub(next) > LONGEST_GAP {
            next = first;
            contiguous = false;
        }
        let mut units = payload.chunks_exact(layout.size);
        let mut known: Vec<(u64, &[u8])> = (first..end).zip(&mut units).collect();
        known.extend(
            (1..=layout.older as u64)
                .rev()
                .zip(units)
                .filter_map(|(back, unit)| Some((first.checked_sub(back)?, unit))),
        );
        let mut sounds = Vec::new();
        for number in next..end {
            match known.iter().find(|(known, _)| *known == number) {
                Some((_, data)) => {
                    sounds.push(Sound { number, data: data.to_vec(), contiguous });
                    contiguous = true;
                }
                None => contiguous = false,
            }
        }
        self.next = Some(next.max(end));
        sounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;
    use crate::stream::keys::{tests::directions, Incoming};

    fn packet(frame: u16) -> (Layout, Vec<u8>) {
        let layout = Layout { haptics: false, frame, size: 1, sources: 1, older: 2, start: 20 };
        (layout, vec![frame as u8, frame.wrapping_sub(2) as u8, frame.wrapping_sub(1) as u8])
    }

    fn add(sounds: &mut Sounds, frame: u16) -> Vec<(u64, bool)> {
        let (layout, payload) = packet(frame);
        sounds
            .add(&layout, &payload)
            .into_iter()
            .map(|sound| {
                assert_eq!(sound.data, [sound.number as u8]);
                (sound.number, sound.contiguous)
            })
            .collect()
    }

    #[test]
    fn reads_a_packet() {
        let mut packet =
            hex::decode("0301f4000300020421051916ab980000200000005b0705929f2bad406b80b395").unwrap();
        let mut incoming = Incoming::new(directions().1);
        let position = incoming.check(&mut packet).unwrap();
        let layout = Layout::read(&packet).unwrap();
        let payload = layout.payload(&mut packet);
        incoming.apply(position, payload);
        let sounds = Sounds { next: Some(1) }.add(&layout, payload);
        let found: Vec<_> = sounds.iter().map(|s| (s.number, hex::encode(&s.data), s.contiguous)).collect();
        assert_eq!(
            found,
            [(1, "f8fffe01".into(), true), (2, "f8fffe02".into(), true), (3, "f8fffe03".into(), true)]
        );
    }

    #[test]
    fn fills_gaps_from_later_packets() {
        let mut sounds = Sounds::default();
        assert_eq!(add(&mut sounds, 1), [(1, true)]);
        assert_eq!(add(&mut sounds, 2), [(2, true)]);
        assert_eq!(add(&mut sounds, 2), []);
        assert_eq!(add(&mut sounds, 5), [(3, true), (4, true), (5, true)]);
        assert_eq!(add(&mut sounds, 4), []);
        assert_eq!(add(&mut sounds, 9), [(7, false), (8, true), (9, true)]);
        assert_eq!(add(&mut sounds, 900), [(900, false)]);
    }

    #[test]
    fn tells_haptics_from_sound() {
        let mut packet = hex::decode("0300280009000008010521fe57ba0000204000027c2f843ecba894cb").unwrap();
        let mut incoming = Incoming::new(directions().1);
        let position = incoming.check(&mut packet).unwrap();
        let layout = Layout::read(&packet).unwrap();
        assert!(layout.haptics);
        let payload = layout.payload(&mut packet);
        incoming.apply(position, payload);
        assert_eq!(hex::encode(payload), "0100ffff0200feff");
    }

    #[test]
    fn ignores_broken_packets() {
        let mut sound =
            hex::decode("0301f4000300020421051916ab980000200000005b0705929f2bad406b80b395").unwrap();
        sound.pop();
        assert!(Layout::read(&sound).is_none());
    }
}
