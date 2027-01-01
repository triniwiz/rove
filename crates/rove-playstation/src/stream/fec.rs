struct Field {
    powers: [u8; 510],
    logs: [u8; 256],
}

static FIELD: Field = Field::new();

impl Field {
    const fn new() -> Self {
        let (mut powers, mut logs) = ([0; 510], [0; 256]);
        let mut value = 1u16;
        let mut i = 0;
        while i < 255 {
            powers[i] = value as u8;
            powers[i + 255] = value as u8;
            logs[value as usize] = i as u8;
            value <<= 1;
            if value > 255 {
                value ^= 0x11d;
            }
            i += 1;
        }
        Self { powers, logs }
    }

    fn multiply(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            return 0;
        }
        self.powers[usize::from(self.logs[usize::from(a)]) + usize::from(self.logs[usize::from(b)])]
    }

    fn invert(&self, a: u8) -> u8 {
        self.powers[255 - usize::from(self.logs[usize::from(a)])]
    }
}

fn factor(repair: usize, repairs: usize, source: usize) -> u8 {
    FIELD.invert((repair ^ (repairs + source)) as u8)
}

fn add(to: &mut [u8], from: &[u8], times: u8) {
    match times {
        0 => {}
        1 => to.iter_mut().zip(from).for_each(|(to, from)| *to ^= from),
        _ => to.iter_mut().zip(from).for_each(|(to, &from)| *to ^= FIELD.multiply(from, times)),
    }
}

fn scale(data: &mut [u8], times: u8) {
    data.iter_mut().for_each(|byte| *byte = FIELD.multiply(*byte, times));
}

pub fn restore(units: &mut [Option<Vec<u8>>], sources: usize) -> bool {
    let repairs = units.len() - sources;
    let missing: Vec<usize> = (0..sources).filter(|&i| units[i].is_none()).collect();
    if missing.is_empty() {
        return true;
    }
    let present: Vec<usize> = (0..repairs).filter(|&i| units[sources + i].is_some()).collect();
    if present.len() < missing.len() || units.len() > 256 {
        return false;
    }
    let Some(size) = units[sources..].iter().flatten().map(Vec::len).next() else { return false };
    if units.iter().flatten().any(|unit| unit.len() != size) {
        return false;
    }
    let mut rows: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(missing.len());
    for &repair in &present[..missing.len()] {
        let mut sum = units[sources + repair].clone().unwrap_or_default();
        for (source, unit) in units[..sources].iter().enumerate() {
            if let Some(unit) = unit {
                add(&mut sum, unit, factor(repair, repairs, source));
            }
        }
        rows.push((missing.iter().map(|&source| factor(repair, repairs, source)).collect(), sum));
    }
    for pivot in 0..rows.len() {
        let Some(row) = (pivot..rows.len()).find(|&row| rows[row].0[pivot] != 0) else { return false };
        rows.swap(pivot, row);
        let times = FIELD.invert(rows[pivot].0[pivot]);
        scale(&mut rows[pivot].0, times);
        scale(&mut rows[pivot].1, times);
        let (factors, sum) = rows[pivot].clone();
        for (i, row) in rows.iter_mut().enumerate() {
            if i != pivot {
                let times = row.0[pivot];
                add(&mut row.0, &factors, times);
                add(&mut row.1, &sum, times);
            }
        }
    }
    for (source, (_, unit)) in missing.into_iter().zip(rows) {
        units[source] = Some(unit);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    const UNITS: [&str; 6] = [
        "0104070a0d101316191c1f2225282b2e",
        "1215181b1e2124272a2d303336393c3f",
        "2326292c2f3235383b3e4144474a4d50",
        "34373a3d404346494c4f5255585b5e61",
        "1cd431acf2d3965ced258500172a6f5a",
        "5d1bd563b5148d9ba4e269cf05e57cc4",
    ];

    #[test]
    fn makes_the_factors() {
        let rows: Vec<Vec<u8>> = (0..3).map(|i| (0..5).map(|j| factor(i, 3, j)).collect()).collect();
        assert_eq!(
            rows,
            [[0xf4, 0x47, 0xa7, 0x7a, 0xba], [0x8e, 0xa7, 0x47, 0xba, 0x7a], [1, 0x7a, 0xba, 0x47, 0xa7]]
        );
    }

    #[test]
    fn restores_any_two_lost_units() {
        let all: Vec<_> = UNITS.iter().map(|unit| hex::decode(unit)).collect();
        for first in 0..6 {
            for second in 0..6 {
                let mut units = all.clone();
                units[first] = None;
                units[second] = None;
                assert!(restore(&mut units, 4));
                assert_eq!(units[..4], all[..4], "{first} {second}");
            }
        }
    }

    #[test]
    fn says_when_too_much_is_lost() {
        let mut units: Vec<_> = UNITS.iter().map(|unit| hex::decode(unit)).collect();
        units[0] = None;
        units[1] = None;
        units[4] = None;
        assert!(!restore(&mut units, 4));
        units[1] = Some(vec![1]);
        assert!(!restore(&mut units, 4));
    }
}
