//! The email that confirms a new account's address.

use crate::http::error::AppResult;

use super::{
    client::{EmailClient, OutboundEmail},
    templates::VerifyEmail,
};

pub async fn send(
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
