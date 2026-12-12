//! `Secret.encrypt` / `decrypt`: AES-128-GCM with a random 12 byte IV in
//! front of the ciphertext and its 16 byte tag.
//!
//! Copied from JKearnsl's Voice Chat client (MIT, see LICENSE-voice-chat).
use aes_gcm::aead::{AeadCore, OsRng};
use aes_gcm::{AeadInPlace, Aes128Gcm, KeyInit, Nonce};

const NONCE_LEN: usize = 12;

pub struct Crypt {
    key: Aes128Gcm,
}

impl Crypt {
    pub fn new(secret: &[u8; 16]) -> Self {
        Self {
            key: Aes128Gcm::new_from_slice(secret).expect("16 byte AES key"),
        }
    }

    pub fn encrypt(&self, plain: &[u8]) -> Vec<u8> {
        let iv = Aes128Gcm::generate_nonce(&mut OsRng);
        let mut out = Vec::with_capacity(NONCE_LEN + plain.len() + 16);
        out.extend_from_slice(&iv);
        let mut body = plain.to_vec();
        self.key
            .encrypt_in_place(&iv, b"", &mut body)
            .expect("sealing a packet");
        out.extend_from_slice(&body);
        out
    }

    /// None for a packet that wasn't sealed with this secret.
    pub fn decrypt(&self, payload: &[u8]) -> Option<Vec<u8>> {
        if payload.len() < NONCE_LEN + 16 {
            return None;
        }
        let iv = Nonce::from_slice(&payload[..NONCE_LEN]);
        let mut body = payload[NONCE_LEN..].to_vec();
        self.key.decrypt_in_place(iv, b"", &mut body).ok()?;
        Some(body)
    }
}

/// Random bytes from the system, for secrets, connection ids and nonces.
pub fn random<const N: usize>() -> [u8; N] {
    use aes_gcm::aead::rand_core::RngCore;
    let mut out = [0; N];
    OsRng.fill_bytes(&mut out);
    out
}
