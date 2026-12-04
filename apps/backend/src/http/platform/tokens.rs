//! Random one-time tokens and the hashes stored in their place.

use chrono::{Duration, Utc};

/// A new email verification token, its hash, and when it expires.
pub fn new_verify_token() -> (String, String, chrono::DateTime<Utc>) {
    let (raw, hash) = new_token();
    (raw, hash, Utc::now() + Duration::hours(48))
}

/// A random token to hand out and the hash to store in its place.
pub fn new_token() -> (String, String) {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let raw = hex::encode(bytes);
    let hash = hash_token(&raw);
    (raw, hash)
}

pub fn hash_token(raw: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(raw.as_bytes());
    hex::encode(digest)
}
