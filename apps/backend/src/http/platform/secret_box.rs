use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use rand::RngCore;

use crate::http::error::{AppError, AppResult};

const VERSION_PREFIX: &str = "v1.";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

#[derive(Clone)]
pub struct SecretBox {
    cipher: Aes256Gcm,
}

impl SecretBox {
    pub fn from_env() -> Option<Self> {
        let raw = std::env::var("INTEGRATIONS_ENCRYPTION_KEY")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())?;
        match Self::from_key_material(&raw) {
            Ok(box_) => Some(box_),
            Err(error) => {
                tracing::error!("INTEGRATIONS_ENCRYPTION_KEY invalid: {error}");
                None
            }
        }
    }

    pub fn from_key_material(material: &str) -> AppResult<Self> {
        let key = decode_key(material)?;
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| AppError::Internal("invalid integrations encryption key".into()))?;
        Ok(Self { cipher })
    }

    pub fn encrypt(&self, plaintext: &str) -> AppResult<String> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|_| AppError::Internal("failed to encrypt integration secret".into()))?;

        let mut packed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        packed.extend_from_slice(&nonce_bytes);
        packed.extend_from_slice(&ciphertext);
        Ok(format!("{VERSION_PREFIX}{}", BASE64.encode(packed)))
    }

    pub fn encrypt_optional(&self, value: Option<&str>) -> AppResult<Option<String>> {
        match value.map(str::trim).filter(|value| !value.is_empty()) {
            Some(plaintext) => Ok(Some(self.encrypt(plaintext)?)),
            None => Ok(None),
        }
    }

    pub fn decrypt_optional(&self, value: Option<&str>) -> AppResult<Option<String>> {
        match value.map(str::trim).filter(|value| !value.is_empty()) {
            Some(packed) => Ok(Some(self.decrypt(packed)?)),
            None => Ok(None),
        }
    }

    pub fn decrypt(&self, packed: &str) -> AppResult<String> {
        let Some(payload) = packed.strip_prefix(VERSION_PREFIX) else {
            return Err(AppError::Internal(
                "integration secret is not encrypted; reconnect Discord or re-save the destination"
                    .into(),
            ));
        };
        let bytes = BASE64
            .decode(payload)
            .map_err(|_| AppError::Internal("corrupt encrypted integration secret".into()))?;
        if bytes.len() <= NONCE_LEN {
            return Err(AppError::Internal(
                "corrupt encrypted integration secret".into(),
            ));
        }
        let (nonce_bytes, ciphertext) = bytes.split_at(NONCE_LEN);
        let nonce = Nonce::from_slice(nonce_bytes);
        let plaintext = self
            .cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| AppError::Internal("failed to decrypt integration secret".into()))?;
        String::from_utf8(plaintext)
            .map_err(|_| AppError::Internal("integration secret plaintext was not utf-8".into()))
    }

    pub fn is_encrypted(value: &str) -> bool {
        value.starts_with(VERSION_PREFIX)
    }
}

fn decode_key(material: &str) -> AppResult<[u8; KEY_LEN]> {
    if let Ok(bytes) = BASE64.decode(material) {
        if bytes.len() == KEY_LEN {
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&bytes);
            return Ok(key);
        }
    }
    if material.len() == KEY_LEN * 2 {
        if let Ok(bytes) = hex::decode(material) {
            if bytes.len() == KEY_LEN {
                let mut key = [0u8; KEY_LEN];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
    }
    Err(AppError::Internal(
        "INTEGRATIONS_ENCRYPTION_KEY must be 32-byte base64 or 64-char hex".into(),
    ))
}
