use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Block};
use ghash::universal_hash::UniversalHash;
use ghash::GHash;
use hmac::{Hmac, Mac};
use k256::ecdh::diffie_hellman;
use k256::elliptic_curve::sec1::ToSec1Point;
use k256::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};

use crate::{Error, Result};

const KEY_LIFE: u64 = 45_000;
const KEY_STEP: u64 = 44_910;
const CLIENT: u8 = 2;
const CONSOLE: u8 = 3;

pub struct Agreement {
    secret: SecretKey,
    pub handshake: [u8; 16],
}

impl Agreement {
    pub fn new() -> Result<Self> {
        let mut handshake = [0; 16];
        random(&mut handshake)?;
        loop {
            let mut secret = [0; 32];
            random(&mut secret)?;
            if let Ok(secret) = SecretKey::from_slice(&secret) {
                return Ok(Self { secret, handshake });
            }
        }
    }

    pub fn public(&self) -> Vec<u8> {
        self.secret.public_key().to_sec1_point(false).as_bytes().to_vec()
    }

    pub fn signature(&self) -> Vec<u8> {
        self.signer(&self.public()).finalize().into_bytes().to_vec()
    }

    pub fn finish(&self, public: &[u8], signature: &[u8]) -> Result<(Protection, Protection)> {
        self.signer(public).verify_slice(signature).map_err(|_| Error::Answer("the signature is wrong"))?;
        let public = PublicKey::from_sec1_bytes(public).map_err(|_| Error::Answer("the key is malformed"))?;
        let shared = diffie_hellman(self.secret.to_nonzero_scalar(), public.as_affine());
        let direction = |number| {
            let mut mac = mac(shared.raw_secret_bytes());
            mac.update(&[1, number, 0]);
            mac.update(&self.handshake);
            mac.update(&[1, 0]);
            let keys = mac.finalize().into_bytes();
            Protection::new(keys[..16].try_into().expect("16"), keys[16..].try_into().expect("16"))
        };
        Ok((direction(CLIENT), direction(CONSOLE)))
    }

    fn signer(&self, public: &[u8]) -> Hmac<Sha256> {
        let mut mac = mac(&self.handshake);
        mac.update(public);
        mac
    }
}

fn mac(key: &[u8]) -> Hmac<Sha256> {
    <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).expect("any length is a key")
}

pub fn random(bytes: &mut [u8]) -> std::io::Result<()> {
    getrandom::fill(bytes).map_err(|e| std::io::Error::other(e.to_string()))
}

pub struct Protection {
    cipher: Aes128,
    start: u128,
    first_tag_key: [u8; 16],
    tagger: (u64, Tagger),
}

struct Tagger {
    cipher: Aes128,
    hash: GHash,
}

impl Tagger {
    fn new(key: [u8; 16]) -> Self {
        let cipher = Aes128::new(&key.into());
        let mut subkey = Block::default();
        cipher.encrypt_block(&mut subkey);
        Self { cipher, hash: <GHash as KeyInit>::new(&subkey) }
    }

    fn tag(&self, nonce: [u8; 16], packet: &[u8]) -> [u8; 4] {
        let mut counter = self.hash.clone();
        counter.update_padded(&nonce);
        counter.update(&[lengths(0, 16)]);
        let mut mask = counter.finalize();
        self.cipher.encrypt_block(&mut mask);
        let mut hash = self.hash.clone();
        hash.update_padded(packet);
        hash.update(&[lengths(packet.len(), 0)]);
        let hash = hash.finalize();
        std::array::from_fn(|i| hash[i] ^ mask[i])
    }
}

fn lengths(additional: usize, text: usize) -> Block {
    (((additional as u128 * 8) << 64) | (text as u128 * 8)).to_be_bytes().into()
}

fn fold(key: &[u8; 16], vector: [u8; 16]) -> [u8; 16] {
    let digest = Sha256::new().chain_update(key).chain_update(vector).finalize();
    std::array::from_fn(|i| digest[i] ^ digest[16 + i])
}

struct Layout {
    tag: usize,
    position: usize,
    signs_position: bool,
}

fn layout(packet: &[u8]) -> Option<Layout> {
    let (tag, position, signs_position) = match packet.first()? & 0xf {
        0 => (5, 9, false),
        2 | 3 => (10, 14, true),
        5 => (7, 11, false),
        1 | 6 => (8, 4, true),
        _ => return None,
    };
    (packet.len() >= tag.max(position) + 4).then_some(Layout { tag, position, signs_position })
}

impl Protection {
    fn new(key: [u8; 16], vector: [u8; 16]) -> Self {
        let first_tag_key = fold(&key, vector);
        Self {
            cipher: Aes128::new(&key.into()),
            start: u128::from_le_bytes(vector),
            first_tag_key,
            tagger: (0, Tagger::new(first_tag_key)),
        }
    }

    fn vector(&self, steps: u64) -> [u8; 16] {
        self.start.wrapping_add(steps.into()).to_le_bytes()
    }

    pub fn apply(&self, packet_position: u64, data: &mut [u8]) {
        let position = packet_position + 16;
        let mut block = position / 16;
        let mut skip = (position % 16) as usize;
        let mut rest = data;
        while !rest.is_empty() {
            let mut stream = Block::from(self.vector(block));
            self.cipher.encrypt_block(&mut stream);
            let length = rest.len().min(16 - skip);
            let (now, later) = rest.split_at_mut(length);
            now.iter_mut().zip(&stream[skip..]).for_each(|(byte, key)| *byte ^= key);
            rest = later;
            block += 1;
            skip = 0;
        }
    }

    fn tag(&mut self, position: u64, packet: &[u8]) -> [u8; 4] {
        let index = position.saturating_sub(1) / KEY_LIFE;
        if self.tagger.0 != index {
            let key = match index {
                0 => self.first_tag_key,
                n => fold(&self.first_tag_key, self.vector(KEY_STEP * n)),
            };
            self.tagger = (index, Tagger::new(key));
        }
        self.tagger.1.tag(self.vector(position / 16), packet)
    }

    pub fn seal(&mut self, position: u64, packet: &mut [u8]) {
        let Some(layout) = layout(packet) else { return };
        let low = (position as u32).to_be_bytes();
        packet[layout.tag..][..4].fill(0);
        packet[layout.position..][..4].copy_from_slice(if layout.signs_position { &low } else { &[0; 4] });
        let tag = self.tag(position, packet);
        packet[layout.tag..][..4].copy_from_slice(&tag);
        packet[layout.position..][..4].copy_from_slice(&low);
    }
}

pub struct Incoming {
    protection: Protection,
    last: u64,
}

impl Incoming {
    pub fn new(protection: Protection) -> Self {
        Self { protection, last: 0 }
    }

    pub fn check(&mut self, packet: &mut [u8]) -> Option<u64> {
        let layout = layout(packet)?;
        let low: [u8; 4] = packet[layout.position..][..4].try_into().ok()?;
        let given: [u8; 4] = packet[layout.tag..][..4].try_into().ok()?;
        let position = extend(self.last, u32::from_be_bytes(low));
        self.protection.seal(position, packet);
        if packet[layout.tag..][..4] != given {
            return None;
        }
        self.last = position;
        Some(position)
    }

    pub fn apply(&self, position: u64, data: &mut [u8]) {
        self.protection.apply(position, data);
    }
}

fn extend(last: u64, low: u32) -> u64 {
    let step = low.wrapping_sub(last as u32) as i32;
    last.checked_add_signed(step.into()).unwrap_or(low.into())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::hex;

    pub fn agreement(byte: u8) -> Agreement {
        Agreement {
            secret: SecretKey::from_slice(&[byte; 32]).unwrap(),
            handshake: hex::decode_array("00112233445566778899aabbccddeeff").unwrap(),
        }
    }

    pub fn with_handshake(byte: u8, handshake: &str) -> Agreement {
        use base64::prelude::{Engine, BASE64_STANDARD};
        let handshake = BASE64_STANDARD.decode(handshake).unwrap().try_into().unwrap();
        Agreement { handshake, ..agreement(byte) }
    }

    pub fn directions() -> (Protection, Protection) {
        let console = agreement(0x22);
        agreement(0x11).finish(&console.public(), &console.signature()).unwrap()
    }

    #[test]
    fn agrees_on_keys() {
        let client = agreement(0x11);
        assert_eq!(
            hex::encode(&client.signature()),
            "0d06e9e82c4639d4d36c2254259980f4f7a8e7dc47413e0e271bb0ff0623a887"
        );
        let (out, incoming) = directions();
        assert_eq!(hex::encode(&out.vector(0)), "1bb4282847b845ca3cfb4e34bbbd25d7");
        assert_eq!(hex::encode(&out.vector(1)), "1cb4282847b845ca3cfb4e34bbbd25d7");
        assert_eq!(hex::encode(&out.first_tag_key), "3905ae3580055620e4e1bf2f0857c5ab");
        assert_eq!(hex::encode(&incoming.first_tag_key), "062accbca368f6f2daa0ee9b3d7e09df");
        let mut signature = agreement(0x22).signature();
        signature[3] ^= 1;
        assert!(client.finish(&agreement(0x22).public(), &signature).is_err());
    }

    #[test]
    fn makes_the_keystream() {
        let (out, incoming) = directions();
        let stream = |protection: &Protection, position, length| {
            let mut data = vec![0; length];
            protection.apply(position, &mut data);
            hex::encode(&data)
        };
        assert_eq!(stream(&out, 0, 32), "41021e3c1865e2aee8ae15bfd4fad6485ba8972b10ef138b039531e3ecef167a");
        assert_eq!(stream(&out, 19, 20), "2b10ef138b039531e3ecef167aa67aa6fe6432f5");
        assert_eq!(stream(&incoming, 0x1_0000_0000, 16), "69cefbeebd87b356b501527c7e232a52");
    }

    #[test]
    fn signs_packets() {
        let (mut out, _) = directions();
        for (position, packet) in [
            (0, "00a1b2c3d46bebda40000000000001000f010203050009000000080e"),
            (45_008, "00a1b2c3d4f1118a8a0000afd00001000f0102030600010000000803"),
            (4, "00a1b2c3d44268b0cb0000000403000010a1b2c3d40001900000000000"),
            (0x2e, "05000000c80003157d19140000002e"),
        ] {
            let mut data = hex::decode(packet).unwrap();
            let layout = layout(&data).unwrap();
            data[layout.tag..][..4].fill(0xee);
            out.seal(position, &mut data);
            assert_eq!(hex::encode(&data), packet);
        }
    }

    #[test]
    fn drops_changed_packets() {
        let mut incoming = Incoming::new(directions().1);
        let packet = hex::decode("0300280009000008010521fe57ba0000204000027c2f843ecba894cb").unwrap();
        let mut changed = packet.clone();
        changed[25] ^= 1;
        assert_eq!(incoming.check(&mut changed), None);
        assert_eq!(incoming.last, 0);
        let mut packet = packet;
        assert_eq!(incoming.check(&mut packet), Some(0x2040));
        incoming.apply(0x2040, &mut packet[20..]);
        assert_eq!(hex::encode(&packet[20..]), "0100ffff0200feff");
        assert_eq!(incoming.check(&mut [3, 0, 0]), None);
    }

    #[test]
    fn keeps_counting_past_32_bits() {
        let mut last = 0;
        for (low, full) in [
            (0x10, 0x10),
            (0xffff_ff00, 0xffff_ff00),
            (0x20, 0x1_0000_0020),
            (0xffff_ff80, 0xffff_ff80),
            (0x6000_0000, 0x1_6000_0000),
            (0xc000_0000, 0x1_c000_0000),
            (0x1000_0000, 0x2_1000_0000),
        ] {
            last = extend(last, low);
            assert_eq!(last, full);
        }
    }
}
