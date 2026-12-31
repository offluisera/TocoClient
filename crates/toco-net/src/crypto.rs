//! Minecraft 1.8.9 protocol cryptography: AES-128/CFB8 stream cipher, RSA PKCS#1 v1.5 key wrapping,
//! and Mojang's signed two's-complement SHA-1 server ID hash.

use aes::Aes128;
use aes::cipher::KeyIvInit;
use rsa::PublicKey;
use rsa::pkcs8::DecodePublicKey;
use sha1::{Digest, Sha1};

use crate::NetError;

type Aes128Cfb8Enc = cfb8::Encryptor<Aes128>;
type Aes128Cfb8Dec = cfb8::Decryptor<Aes128>;

/// Stateful AES-128/CFB8 encryptor + decryptor pair initialized with the 16-byte shared secret.
pub struct Aes128Cfb8Pair {
    enc: Aes128Cfb8Enc,
    dec: Aes128Cfb8Dec,
}

impl Aes128Cfb8Pair {
    /// Creates a Minecraft stream cipher pair where both key and IV equal `shared_secret`.
    pub fn new(shared_secret: &[u8; 16]) -> Self {
        let key = (*shared_secret).into();
        let iv = (*shared_secret).into();
        Self {
            enc: Aes128Cfb8Enc::new(&key, &iv),
            dec: Aes128Cfb8Dec::new(&key, &iv),
        }
    }

    /// Encrypts `data` in place (updating CFB8 shift register state).
    pub fn encrypt_in_place(&mut self, data: &mut [u8]) {
        self.enc.encrypt(data);
    }

    /// Decrypts `data` in place (updating CFB8 shift register state).
    pub fn decrypt_in_place(&mut self, data: &mut [u8]) {
        self.dec.decrypt(data);
    }
}

/// Encrypts `plaintext` using the server's DER-encoded SubjectPublicKeyInfo RSA key (PKCS#1 v1.5).
pub fn encrypt_rsa_pkcs1v15(public_key_der: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, NetError> {
    let key = PublicKey::from_public_key_der(public_key_der)
        .map_err(|err| NetError::Crypto(format!("invalid server RSA public key: {err}")))?;
    key.pkcs1v15_encrypt(plaintext)
        .map_err(|err| NetError::Crypto(format!("RSA encryption failed: {err}")))
}

/// Computes Mojang's official session server hash: SHA-1(server_id || shared_secret || public_key)
/// formatted as a Java `BigInteger(160-bit signed two's complement).toString(16)`.
pub fn mojang_server_hash(server_id: &str, shared_secret: &[u8], public_key_der: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(server_id.as_bytes());
    hasher.update(shared_secret);
    hasher.update(public_key_der);
    let digest = hasher.finalize();
    format_mojang_signed_hex(&digest)
}

/// Formats a 20-byte big-endian digest using Java `BigInteger(byte[]).toString(16)` semantics.
pub fn format_mojang_signed_hex(digest: &[u8]) -> String {
    if digest.is_empty() {
        return "0".to_string();
    }
    let negative = (digest[0] & 0x80) != 0;
    let mut magnitude = digest.to_vec();
    if negative {
        // Two's complement negate: invert all bits and add 1
        let mut carry = 1u16;
        for byte in magnitude.iter_mut().rev() {
            let sum = u16::from(!*byte) + carry;
            *byte = (sum & 0xFF) as u8;
            carry = sum >> 8;
        }
    }

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(magnitude.len() * 2 + 1);
    for &b in &magnitude {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0x0F) as usize] as char);
    }

    let trimmed = hex.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else if negative {
        format!("-{trimmed}")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_official_mojang_signed_sha1_test_vectors() {
        // Official Minecraft Wiki / wiki.vg SHA-1 test vectors
        assert_eq!(
            mojang_server_hash("Notch", &[], &[]),
            "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"
        );
        assert_eq!(
            mojang_server_hash("jeb_", &[], &[]),
            "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"
        );
        assert_eq!(
            mojang_server_hash("simon", &[], &[]),
            "88e16a1019277b15d58faf0541e11910eb756f6"
        );
    }

    #[test]
    fn aes128_cfb8_stream_round_trips_byte_by_byte_and_chunked() {
        let secret = [0x2A; 16];
        let mut client = Aes128Cfb8Pair::new(&secret);
        let mut server = Aes128Cfb8Pair::new(&secret);

        let mut msg = b"Toco Client 1.8.9 encrypted stream test".to_vec();
        let original = msg.clone();
        client.encrypt_in_place(&mut msg);
        assert_ne!(msg, original);

        // Decrypt one byte at a time (matching VarInt header reading)
        for byte in &mut msg {
            server.decrypt_in_place(std::slice::from_mut(byte));
        }
        assert_eq!(msg, original);
    }
}
