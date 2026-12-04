//! Random one-time tokens and the hashes stored in their place.

use chrono::{Duration, Utc};

pub fn new_verify_token() -> (String, String, chrono::DateTime<Utc>) {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let raw = hex::encode(bytes);
    let hash = hash_token(&raw);
    let expires_at = Utc::now() + Duration::hours(48);
    (raw, hash, expires_at)
}

pub fn hash_token(raw: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(raw.as_bytes());
    hex::encode(digest)
}
