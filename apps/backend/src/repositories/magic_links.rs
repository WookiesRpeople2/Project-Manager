use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::{error::AppResult, models::User};

#[derive(Debug, sqlx::FromRow)]
pub struct MagicLinkRecipient {
    pub email: String,
    pub name: String,
}

#[derive(Clone)]
pub struct PgMagicLinkRepository {
    db: PgPool,
}

impl PgMagicLinkRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    /// Replaces the account's link, unless one was already issued after `sent_before`.
    pub async fn issue(
        &self,
        email: &str,
        token_hash: &str,
        expires_at: DateTime<Utc>,
        sent_before: DateTime<Utc>,
    ) -> AppResult<Option<MagicLinkRecipient>> {
        Ok(sqlx::query_as(
            "UPDATE users
             SET magic_link_token_hash = $2,
                 magic_link_expires_at = $3,
                 magic_link_sent_at = NOW()
             WHERE email = $1
               AND (magic_link_sent_at IS NULL OR magic_link_sent_at <= $4)
             RETURNING email, name",
        )
        .bind(email)
        .bind(token_hash)
        .bind(expires_at)
        .bind(sent_before)
        .fetch_optional(&self.db)
        .await?)
    }

    /// Spends the link. It proves ownership of the address, so it also verifies the account.
    /// A password chosen before that proof may belong to someone else, so it is discarded.
    pub async fn consume(&self, token_hash: &str) -> AppResult<Option<User>> {
        Ok(sqlx::query_as(
            "UPDATE users
             SET magic_link_token_hash = NULL,
                 magic_link_expires_at = NULL,
                 password_hash = CASE WHEN email_verified_at IS NULL THEN NULL ELSE password_hash END,
                 email_verified_at = COALESCE(email_verified_at, NOW()),
                 email_verify_token_hash = NULL,
                 email_verify_expires_at = NULL
             WHERE magic_link_token_hash = $1
               AND magic_link_expires_at > NOW()
             RETURNING id, email, name, created_at",
        )
        .bind(token_hash)
        .fetch_optional(&self.db)
        .await?)
    }
}
