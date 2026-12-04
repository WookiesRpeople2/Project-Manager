//! Storage for the OAuth 2.1 authorization server that guards the MCP endpoint.
//! Secrets (client secrets, codes, tokens) are stored only as SHA-256 hashes.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: String,
    pub secret_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuthorizationCode {
    pub code_hash: String,
    pub client_id: String,
    pub user_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scope: String,
    pub resource: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Grant {
    pub id: Uuid,
    pub client_id: String,
    pub user_id: Uuid,
    pub scope: String,
    pub resource: String,
    pub access_token_hash: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh_token_hash: String,
    pub refresh_expires_at: DateTime<Utc>,
    /// The refresh token this grant's current one replaced, kept to detect replays.
    pub previous_refresh_token_hash: Option<String>,
}

#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>>;
    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()>;
    /// Removes and returns the code, so a code can be redeemed at most once.
    async fn take_code(&self, code_hash: &str) -> AppResult<Option<AuthorizationCode>>;
    async fn insert_grant(&self, grant: &Grant) -> AppResult<()>;
    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>>;
    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>>;
    /// Replaces the grant's tokens (and its previous refresh token hash) only while
    /// `previous_refresh_hash` is still current, so two concurrent refreshes with the same
    /// token cannot both succeed. The service treats the loser as a replay and revokes the grant.
    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool>;
    /// Revokes the grant whose previous refresh token is this one; returns whether one existed.
    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool>;
}

#[derive(Clone)]
pub struct PgOAuthRepository {
    db: PgPool,
}

impl PgOAuthRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

type ClientRow = (String, String, Vec<String>, String, Option<String>);
type CodeRow = (
    String,
    String,
    Uuid,
    String,
    String,
    String,
    String,
    DateTime<Utc>,
);
type GrantRow = (
    Uuid,
    String,
    Uuid,
    String,
    String,
    String,
    DateTime<Utc>,
    String,
    DateTime<Utc>,
    Option<String>,
);

const GRANT_COLUMNS: &str = "id, client_id, user_id, scope, resource, access_token_hash, \
    access_expires_at, refresh_token_hash, refresh_expires_at, previous_refresh_token_hash";

fn grant(
    (id, client_id, user_id, scope, resource, access, access_exp, refresh, refresh_exp, previous): GrantRow,
) -> Grant {
    Grant {
        id,
        client_id,
        user_id,
        scope,
        resource,
        access_token_hash: access,
        access_expires_at: access_exp,
        refresh_token_hash: refresh,
        refresh_expires_at: refresh_exp,
        previous_refresh_token_hash: previous,
    }
}

#[async_trait::async_trait]
impl OAuthRepository for PgOAuthRepository {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method, secret_hash)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&client.id)
        .bind(&client.name)
        .bind(&client.redirect_uris)
        .bind(&client.auth_method)
        .bind(&client.secret_hash)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>> {
        let row: Option<ClientRow> = sqlx::query_as(
            "SELECT id, name, redirect_uris, auth_method, secret_hash FROM oauth_clients WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await?;
        Ok(row.map(
            |(id, name, redirect_uris, auth_method, secret_hash)| OAuthClient {
                id,
                name,
                redirect_uris,
                auth_method,
                secret_hash,
            },
        ))
    }

    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method)
             VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING",
        )
        .bind(&client.id)
        .bind(&client.name)
        .bind(&client.redirect_uris)
        .bind(&client.auth_method)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_authorization_codes
                (code_hash, client_id, user_id, redirect_uri, code_challenge, scope, resource, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&code.code_hash)
        .bind(&code.client_id)
        .bind(code.user_id)
        .bind(&code.redirect_uri)
        .bind(&code.code_challenge)
        .bind(&code.scope)
        .bind(&code.resource)
        .bind(code.expires_at)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn take_code(&self, code_hash: &str) -> AppResult<Option<AuthorizationCode>> {
        let row: Option<CodeRow> = sqlx::query_as(
            "DELETE FROM oauth_authorization_codes WHERE code_hash = $1
             RETURNING code_hash, client_id, user_id, redirect_uri, code_challenge, scope, resource, expires_at",
        )
        .bind(code_hash)
        .fetch_optional(&self.db)
        .await?;
        Ok(row.map(
            |(
                code_hash,
                client_id,
                user_id,
                redirect_uri,
                code_challenge,
                scope,
                resource,
                expires_at,
            )| {
                AuthorizationCode {
                    code_hash,
                    client_id,
                    user_id,
                    redirect_uri,
                    code_challenge,
                    scope,
                    resource,
                    expires_at,
                }
            },
        ))
    }

    async fn insert_grant(&self, grant: &Grant) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_grants
                (id, client_id, user_id, scope, resource, access_token_hash,
                 access_expires_at, refresh_token_hash, refresh_expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(grant.id)
        .bind(&grant.client_id)
        .bind(grant.user_id)
        .bind(&grant.scope)
        .bind(&grant.resource)
        .bind(&grant.access_token_hash)
        .bind(grant.access_expires_at)
        .bind(&grant.refresh_token_hash)
        .bind(grant.refresh_expires_at)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>> {
        let row: Option<GrantRow> = sqlx::query_as(&format!(
            "SELECT {GRANT_COLUMNS} FROM oauth_grants WHERE access_token_hash = $1"
        ))
        .bind(access_token_hash)
        .fetch_optional(&self.db)
        .await?;
        Ok(row.map(grant))
    }

    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>> {
        let row: Option<GrantRow> = sqlx::query_as(&format!(
            "SELECT {GRANT_COLUMNS} FROM oauth_grants WHERE refresh_token_hash = $1"
        ))
        .bind(refresh_token_hash)
        .fetch_optional(&self.db)
        .await?;
        Ok(row.map(grant))
    }

    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool> {
        let result = sqlx::query(
            "UPDATE oauth_grants
             SET access_token_hash = $3, access_expires_at = $4,
                 refresh_token_hash = $5, refresh_expires_at = $6,
                 previous_refresh_token_hash = $7
             WHERE id = $1 AND refresh_token_hash = $2",
        )
        .bind(grant.id)
        .bind(previous_refresh_hash)
        .bind(&grant.access_token_hash)
        .bind(grant.access_expires_at)
        .bind(&grant.refresh_token_hash)
        .bind(grant.refresh_expires_at)
        .bind(&grant.previous_refresh_token_hash)
        .execute(&self.db)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM oauth_grants WHERE previous_refresh_token_hash = $1")
            .bind(refresh_token_hash)
            .execute(&self.db)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
