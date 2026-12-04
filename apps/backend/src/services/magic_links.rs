use chrono::{Duration, Utc};

use crate::{
    error::{AppError, AppResult},
    models::User,
    platform::email::{EmailClient, OutboundEmail},
    repositories::magic_links::PgMagicLinkRepository,
    services::{
        notifications::{hash_token, new_token},
        template::MagicLink,
    },
};

pub const LIFETIME_MINUTES: i64 = 15;
const RESEND_COOLDOWN_SECONDS: i64 = 60;

/// Returns the message to deliver, or nothing for an unknown or recently mailed address.
pub async fn issue(
    repository: &PgMagicLinkRepository,
    frontend_origin: &str,
    address: &str,
) -> AppResult<Option<OutboundEmail>> {
    let (raw_token, token_hash) = new_token();
    let now = Utc::now();
    let Some(recipient) = repository
        .issue(
            &address.trim().to_lowercase(),
            &token_hash,
            now + Duration::minutes(LIFETIME_MINUTES),
            now - Duration::seconds(RESEND_COOLDOWN_SECONDS),
        )
        .await?
    else {
        return Ok(None);
    };
    let sign_in_url = format!(
        "{}/magic-link?token={raw_token}",
        frontend_origin.trim_end_matches('/')
    );
    let (html, text) = MagicLink {
        name: &recipient.name,
        sign_in_url: &sign_in_url,
        minutes: LIFETIME_MINUTES,
    }
    .render()?;
    Ok(Some(OutboundEmail {
        to: recipient.email,
        subject: "Your Project Manager sign-in link".into(),
        html,
        text,
        idempotency_key: None,
    }))
}

/// Delivers in the background so the response time does not reveal whether the account exists.
pub fn deliver_later(client: EmailClient, message: OutboundEmail) {
    tokio::spawn(async move {
        if let Err(error) = client.send(&message).await {
            tracing::error!("magic link delivery failed: {error}");
        }
    });
}

pub async fn consume(repository: &PgMagicLinkRepository, raw_token: &str) -> AppResult<User> {
    repository
        .consume(&hash_token(raw_token.trim()))
        .await?
        .ok_or_else(|| AppError::BadRequest("sign-in link is invalid or expired".into()))
}
