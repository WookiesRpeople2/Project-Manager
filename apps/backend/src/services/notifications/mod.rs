pub mod discord;
pub mod email;
pub mod settings;
pub mod worker;

use chrono::{Duration, Utc};

use crate::{
    error::AppResult,
    platform::email::{EmailClient, OutboundEmail},
    repositories::notifications::StalledTaskEvent,
    services::template::VerifyEmail,
};

pub(crate) fn stalled_task_age(event: &StalledTaskEvent) -> i64 {
    (Utc::now() - event.column_entered_at)
        .num_days()
        .max(i64::from(event.stalled_task_days))
}

pub(crate) fn board_url(frontend_origin: &str, project_id: uuid::Uuid) -> String {
    format!(
        "{}/projects/{}",
        frontend_origin.trim_end_matches('/'),
        project_id
    )
}

pub async fn send_verification_email(
    email: &EmailClient,
    frontend_origin: &str,
    to: &str,
    name: &str,
    raw_token: &str,
) -> AppResult<()> {
    let verify_url = format!(
        "{}/verify-email?token={}",
        frontend_origin.trim_end_matches('/'),
        urlencoding_encode(raw_token)
    );
    let (html, text) = VerifyEmail {
        name,
        verify_url: &verify_url,
    }
    .render()?;
    email
        .send(&OutboundEmail {
            to: to.to_string(),
            subject: "Confirm your Project Manager email".into(),
            html,
            text,
            idempotency_key: None,
        })
        .await
}

pub fn new_verify_token() -> (String, String, chrono::DateTime<Utc>) {
    let (raw, hash) = new_token();
    (raw, hash, Utc::now() + Duration::hours(48))
}

pub(super) fn new_token() -> (String, String) {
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

fn urlencoding_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
