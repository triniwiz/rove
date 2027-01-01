use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Block};
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub type Key = [u8; 16];

pub fn initial_vector(vector_key: &Key, nonce: &[u8; 16], counter: u64) -> [u8; 16] {
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(vector_key).expect("any length is a key");
    mac.update(nonce);
    mac.update(&counter.to_be_bytes());
    mac.finalize().into_bytes()[..16].try_into().expect("32 bytes")
}

pub fn encrypt(key: &Key, vector: [u8; 16], data: &mut [u8]) {
    feedback(key, vector, data, |_, output| output);
}

pub fn decrypt(key: &Key, vector: [u8; 16], data: &mut [u8]) {
    feedback(key, vector, data, |input, _| input);
}

fn feedback(key: &Key, vector: [u8; 16], data: &mut [u8], ciphertext: fn(u8, u8) -> u8) {
    let cipher = Aes128::new(&(*key).into());
    let mut register = vector;
    for chunk in data.chunks_mut(16) {
        let mut stream = Block::from(register);
        cipher.encrypt_block(&mut stream);
        for (i, byte) in chunk.iter_mut().enumerate() {
            let input = *byte;
            *byte ^= stream[i];
            register[i] = ciphertext(input, *byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    #[test]
    fn matches_the_nist_cfb128_example() {
        let key = hex::decode_array("2b7e151628aed2a6abf7158809cf4f3c").unwrap();
        let vector = hex::decode_array("000102030405060708090a0b0c0d0e0f").unwrap();
        let plain = hex::decode("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51").unwrap();
        let mut data = plain.clone();
        encrypt(&key, vector, &mut data);
        assert_eq!(hex::encode(&data), "3b3fd92eb72dad20333449f8e83cfb4ac8a64537a0b3a93fcde3cdad9f1ce58b");
        decrypt(&key, vector, &mut data);
        assert_eq!(data, plain);
        let mut short = plain[..21].to_vec();
        encrypt(&key, vector, &mut short);
        assert_eq!(hex::encode(&short[16..]), "c8a64537a0");
    }
}
