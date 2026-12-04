//! Signing in with a one-time link emailed to the account's address.

use chrono::{DateTime, Duration, Utc};
use sea_orm::{
    sea_query::{Expr, ExprTrait, Func},
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter,
};

use super::{
    client::{EmailClient, OutboundEmail},
    templates::MagicLink,
};
use crate::http::{
    entities::users,
    error::{AppError, AppResult},
    models::User,
    platform::tokens::{hash_token, new_token},
};

pub const LIFETIME_MINUTES: i64 = 15;
const RESEND_COOLDOWN_SECONDS: i64 = 60;

/// Returns the message to deliver, or nothing for an unknown or recently mailed address.
pub async fn issue(
    db: &impl ConnectionTrait,
    frontend_origin: &str,
    address: &str,
) -> AppResult<Option<OutboundEmail>> {
    let (raw_token, token_hash) = new_token();
    let now = Utc::now();
    let sent_before = now - Duration::seconds(RESEND_COOLDOWN_SECONDS);
    let issued = users::Entity::update_many()
        .col_expr(users::Column::MagicLinkTokenHash, Expr::value(token_hash))
        .col_expr(
            users::Column::MagicLinkExpiresAt,
            Expr::value(now + Duration::minutes(LIFETIME_MINUTES)),
        )
        .col_expr(users::Column::MagicLinkSentAt, Expr::current_timestamp())
        .filter(users::Column::Email.eq(address.trim().to_lowercase()))
        .filter(
            users::Column::MagicLinkSentAt
                .is_null()
                .or(users::Column::MagicLinkSentAt.lte(sent_before)),
        )
        .exec_with_returning(db)
        .await?;
    let Some(recipient) = issued.into_iter().next() else {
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

/// Spends the link. It proves ownership of the address, so it also verifies the
/// account; a password chosen before that proof may belong to someone else, so it
/// is discarded.
pub async fn consume(db: &impl ConnectionTrait, raw_token: &str) -> AppResult<User> {
    let consumed = users::Entity::update_many()
        .col_expr(
            users::Column::MagicLinkTokenHash,
            Expr::value(None::<String>),
        )
        .col_expr(
            users::Column::MagicLinkExpiresAt,
            Expr::value(None::<DateTime<Utc>>),
        )
        .col_expr(
            users::Column::PasswordHash,
            Expr::case(
                Expr::col(users::Column::EmailVerifiedAt).is_null(),
                Expr::value(None::<String>),
            )
            .finally(Expr::col(users::Column::PasswordHash))
            .into(),
        )
        .col_expr(
            users::Column::EmailVerifiedAt,
            Func::coalesce([
                Expr::col(users::Column::EmailVerifiedAt),
                Expr::current_timestamp(),
            ])
            .into(),
        )
        .col_expr(
            users::Column::EmailVerifyTokenHash,
            Expr::value(None::<String>),
        )
        .col_expr(
            users::Column::EmailVerifyExpiresAt,
            Expr::value(None::<DateTime<Utc>>),
        )
        .filter(users::Column::MagicLinkTokenHash.eq(hash_token(raw_token.trim())))
        .filter(Expr::col(users::Column::MagicLinkExpiresAt).gt(Expr::current_timestamp()))
        .exec_with_returning(db)
        .await?;
    consumed
        .into_iter()
        .next()
        .map(User::from)
        .ok_or_else(|| AppError::BadRequest("sign-in link is invalid or expired".into()))
}
