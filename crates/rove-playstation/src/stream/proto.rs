#[derive(Default)]
pub struct Message(pub Vec<u8>);

impl Message {
    pub fn of(kind: u64) -> Self {
        Self::default().number(1, kind)
    }

    pub fn number(mut self, field: u32, value: u64) -> Self {
        self.varint(u64::from(field) << 3);
        self.varint(value);
        self
    }

    pub fn bytes(mut self, field: u32, value: &[u8]) -> Self {
        self.varint(u64::from(field) << 3 | 2);
        self.varint(value.len() as u64);
        self.0.extend_from_slice(value);
        self
    }

    pub fn message(self, field: u32, value: Message) -> Self {
        self.bytes(field, &value.0)
    }

    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

pub struct Fields<'a>(Vec<(u32, Value<'a>)>);

impl<'a> Fields<'a> {
    pub fn read(mut data: &'a [u8]) -> Option<Self> {
        let mut fields = Vec::new();
        while !data.is_empty() {
            let key = varint(&mut data)?;
            let value = match key & 7 {
                0 => Value::Number(varint(&mut data)?),
                1 => Value::Number(u64::from_le_bytes(take(&mut data, 8)?.try_into().ok()?)),
                2 => {
                    let length = varint(&mut data)?;
                    Value::Bytes(take(&mut data, length.try_into().ok()?)?)
                }
                5 => Value::Number(u32::from_le_bytes(take(&mut data, 4)?.try_into().ok()?).into()),
                _ => return None,
            };
            fields.push(((key >> 3).try_into().ok()?, value));
        }
        Some(Self(fields))
    }

    pub fn number(&self, field: u32) -> Option<u64> {
        self.0.iter().rev().find_map(|&(number, value)| match value {
            Value::Number(value) if number == field => Some(value),
            _ => None,
        })
    }

    pub fn all(&self, field: u32) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.0.iter().filter_map(move |&(number, value)| match value {
            Value::Bytes(value) if number == field => Some(value),
            _ => None,
        })
    }

    pub fn bytes(&self, field: u32) -> Option<&'a [u8]> {
        self.all(field).last()
    }

    pub fn text(&self, field: u32) -> Option<&'a str> {
        std::str::from_utf8(self.bytes(field)?).ok()
    }

    pub fn message(&self, field: u32) -> Option<Fields<'a>> {
        Fields::read(self.bytes(field)?)
    }
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = take(data, 1)?[0];
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(data: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (taken, rest) = data.split_at_checked(length)?;
    *data = rest;
    Some(taken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    #[test]
    fn writes_messages() {
        let lost = Message::of(5).message(6, Message::default().number(1, 10).number(2, 12));
        assert_eq!(hex::encode(&lost.0), "08053204080a100c");
        let bye = Message::of(8).message(10, Message::default().bytes(1, b"Client Disconnecting"));
        assert_eq!(hex::encode(&bye.0), "080852160a14436c69656e7420446973636f6e6e656374696e67");
        let pad = Message::of(21).message(22, Message::default().number(2, 1).number(3, 2));
        assert_eq!(hex::encode(&pad.0), "0815b2010410011802");
    }

    #[test]
    fn reads_messages() {
        let data = Message::of(300).bytes(2, b"a").bytes(2, b"b").message(3, Message::of(7)).0;
        let data = [&data[..], &hex::decode("290000000000000840").unwrap(), &[0x35, 1, 0, 0, 0]].concat();
        let fields = Fields::read(&data).unwrap();
        assert_eq!((fields.number(1), fields.number(2), fields.text(2)), (Some(300), None, Some("b")));
        assert_eq!(fields.all(2).count(), 2);
        assert_eq!(fields.message(3).unwrap().number(1), Some(7));
        assert_eq!(fields.number(5).map(f64::from_bits), Some(3.0));
        assert_eq!(fields.number(6), Some(1));
        for broken in [&[0x08][..], &[0x12, 5, 1], &[0x0b], &[0xff; 11]] {
            assert!(Fields::read(broken).is_none(), "{broken:?}");
        }
    }
}
