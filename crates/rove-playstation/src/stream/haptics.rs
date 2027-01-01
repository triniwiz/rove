use std::time::{Duration, Instant};

use rove_core::Rumble;

const FRAMES: u32 = 2;
const QUIET: f32 = 0.01;
const STEP: f32 = 0.02;
const RENEW: Duration = Duration::from_millis(100);
const LASTS_MS: u16 = 250;

#[derive(Default)]
pub struct Haptics {
    peaks: [f32; 2],
    frames: u32,
    sent: [f32; 2],
    sent_at: Option<Instant>,
}

impl Haptics {
    pub fn add(&mut self, now: Instant, samples: &[u8]) -> Option<Rumble> {
        for (i, sample) in samples.chunks_exact(2).enumerate() {
            let level = f32::from(i16::from_le_bytes([sample[0], sample[1]]).unsigned_abs()) / 32768.0;
            let peak = &mut self.peaks[i % 2];
            *peak = peak.max(level);
        }
        self.frames += 1;
        if self.frames < FRAMES {
            return None;
        }
        self.frames = 0;
        let levels = std::mem::take(&mut self.peaks).map(|peak| if peak < QUIET { 0.0 } else { peak.sqrt() });
        let changed = levels.iter().zip(self.sent).any(|(level, sent)| (level - sent).abs() >= STEP);
        let fading = levels != [0.0; 2] && self.sent_at.is_none_or(|at| now.duration_since(at) >= RENEW);
        let stopping = levels == [0.0; 2] && self.sent != levels;
        if !(changed || fading || stopping) {
            return None;
        }
        self.sent = levels;
        self.sent_at = Some(now);
        Some(Rumble {
            low_frequency: levels[0],
            high_frequency: levels[1],
            duration_ms: LASTS_MS,
            ..Rumble::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(left: i16, right: i16) -> Vec<u8> {
        (0..30)
            .flat_map(|i| {
                let sign = if i % 2 == 0 { 1 } else { -1 };
                [left * sign, right * sign].map(i16::to_le_bytes).concat()
            })
            .collect()
    }

    #[test]
    fn follows_the_strength_of_each_side() {
        let (mut haptics, mut now) = (Haptics::default(), Instant::now());
        let mut found = Vec::new();
        for (left, right) in [(0, 0), (8192, 0), (8192, 0), (0, 32767), (0, 0), (0, 0)] {
            for _ in 0..FRAMES {
                now += Duration::from_millis(10);
                let rumble = haptics.add(now, &samples(left, right));
                found.extend(rumble.map(|r| (r.low_frequency, (r.high_frequency * 100.0).round())));
            }
        }
        assert_eq!(found, [(0.5, 0.0), (0.0, 100.0), (0.0, 0.0)]);
    }

    #[test]
    fn renews_what_goes_on() {
        let (mut haptics, start) = (Haptics::default(), Instant::now());
        let found = (1..=100)
            .filter_map(|i| haptics.add(start + Duration::from_millis(i * 10), &samples(8192, 8192)))
            .count();
        assert_eq!(found, 10);
    }
}
