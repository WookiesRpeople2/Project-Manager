//! Storage for the OAuth 2.1 authorization server that guards the MCP endpoint.
//! Secrets (client secrets, codes, tokens) are stored only as SHA-256 hashes.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{error::AppResult, models::ConnectedApp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: String,
    pub secret_hash: Option<String>,
    pub created_at: DateTime<Utc>,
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
    pub created_at: DateTime<Utc>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// The outcome of presenting an authorization code at the token endpoint.
#[derive(Debug, Clone)]
pub enum CodeClaim {
    /// First redemption: the code is now marked used and tied to the grant about to be issued.
    Claimed(AuthorizationCode),
    /// The code was redeemed before.
    Reused,
    Unknown,
}

/// What `delete_stale` removes.
#[derive(Debug, Clone, Copy)]
pub struct CleanupCutoffs {
    /// Grants whose refresh token expired before this are removed.
    pub grants_expired_before: DateTime<Utc>,
    /// Codes that expired before this are removed once no grant issued from them is left.
    pub codes_expired_before: DateTime<Utc>,
    /// Clients registered before this that never completed a flow are removed.
    pub clients_registered_before: DateTime<Utc>,
}

#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>>;
    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()>;
    /// Marks the code used and records `grant_id` as the grant it issues, unless it was
    /// already used. Used codes are kept so a second redemption can revoke that grant.
    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim>;
    /// Stores the grant issued from a claimed code and marks its client as having completed a
    /// flow. Returns false, storing nothing, when the code was revoked by a replay meanwhile.
    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool>;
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
    /// Revokes a replayed code and the grant issued from it; returns whether a grant existed.
    /// Serialized with `insert_grant` on the code's row, so a grant still being issued is
    /// either deleted here or never stored.
    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool>;
    /// Revokes the client's grant whose current access or refresh token has this hash.
    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool>;
    /// The user's grants whose refresh token is still valid at `now`, newest first.
    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>>;
    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool>;
    /// Deletes expired grants, expired codes whose grant is gone, and abandoned clients.
    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()>;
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

type ClientRow = (
    String,
    String,
    Vec<String>,
    String,
    Option<String>,
    DateTime<Utc>,
);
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
    DateTime<Utc>,
    Option<DateTime<Utc>>,
);

const GRANT_COLUMNS: &str = "id, client_id, user_id, scope, resource, access_token_hash, \
    access_expires_at, refresh_token_hash, refresh_expires_at, previous_refresh_token_hash, \
    created_at, refreshed_at";

const CODE_COLUMNS: &str =
    "code_hash, client_id, user_id, redirect_uri, code_challenge, scope, resource, expires_at";

fn grant(
    (
        id,
        client_id,
        user_id,
        scope,
        resource,
        access,
        access_exp,
        refresh,
        refresh_exp,
        previous,
        created_at,
        refreshed_at,
    ): GrantRow,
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
        created_at,
        refreshed_at,
    }
}

fn code(
    (code_hash, client_id, user_id, redirect_uri, code_challenge, scope, resource, expires_at): CodeRow,
) -> AuthorizationCode {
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
}

#[async_trait::async_trait]
impl OAuthRepository for PgOAuthRepository {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method, secret_hash, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&client.id)
        .bind(&client.name)
        .bind(&client.redirect_uris)
        .bind(&client.auth_method)
        .bind(&client.secret_hash)
        .bind(client.created_at)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>> {
        let row: Option<ClientRow> = sqlx::query_as(
            "SELECT id, name, redirect_uris, auth_method, secret_hash, created_at
             FROM oauth_clients WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await?;
        Ok(row.map(
            |(id, name, redirect_uris, auth_method, secret_hash, created_at)| OAuthClient {
                id,
                name,
                redirect_uris,
                auth_method,
                secret_hash,
                created_at,
            },
        ))
    }

    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_clients (id, name, redirect_uris, auth_method, created_at)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (id) DO NOTHING",
        )
        .bind(&client.id)
        .bind(&client.name)
        .bind(&client.redirect_uris)
        .bind(&client.auth_method)
        .bind(client.created_at)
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

    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim> {
        let claimed: Option<CodeRow> = sqlx::query_as(&format!(
            "UPDATE oauth_authorization_codes SET used_at = NOW(), grant_id = $2
             WHERE code_hash = $1 AND used_at IS NULL
             RETURNING {CODE_COLUMNS}"
        ))
        .bind(code_hash)
        .bind(grant_id)
        .fetch_optional(&self.db)
        .await?;
        if let Some(row) = claimed {
            return Ok(CodeClaim::Claimed(code(row)));
        }
        let used: Option<(String,)> =
            sqlx::query_as("SELECT code_hash FROM oauth_authorization_codes WHERE code_hash = $1")
                .bind(code_hash)
                .fetch_optional(&self.db)
                .await?;
        Ok(match used {
            Some(_) => CodeClaim::Reused,
            None => CodeClaim::Unknown,
        })
    }

    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool> {
        let mut transaction = self.db.begin().await?;
        let live: Option<(bool,)> = sqlx::query_as(
            "SELECT revoked_at IS NULL FROM oauth_authorization_codes
             WHERE code_hash = $1 FOR UPDATE",
        )
        .bind(code_hash)
        .fetch_optional(&mut *transaction)
        .await?;
        if live != Some((true,)) {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO oauth_grants
                (id, client_id, user_id, scope, resource, access_token_hash,
                 access_expires_at, refresh_token_hash, refresh_expires_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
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
        .bind(grant.created_at)
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "UPDATE oauth_clients SET authorized_at = $2 WHERE id = $1 AND authorized_at IS NULL",
        )
        .bind(&grant.client_id)
        .bind(grant.created_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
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
                 previous_refresh_token_hash = $7, refreshed_at = $8
             WHERE id = $1 AND refresh_token_hash = $2",
        )
        .bind(grant.id)
        .bind(previous_refresh_hash)
        .bind(&grant.access_token_hash)
        .bind(grant.access_expires_at)
        .bind(&grant.refresh_token_hash)
        .bind(grant.refresh_expires_at)
        .bind(&grant.previous_refresh_token_hash)
        .bind(grant.refreshed_at)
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

    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool> {
        let mut transaction = self.db.begin().await?;
        let issued: Option<(Option<Uuid>,)> = sqlx::query_as(
            "UPDATE oauth_authorization_codes SET revoked_at = COALESCE(revoked_at, NOW())
             WHERE code_hash = $1 RETURNING grant_id",
        )
        .bind(code_hash)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((Some(grant_id),)) = issued else {
            transaction.commit().await?;
            return Ok(false);
        };
        let result = sqlx::query("DELETE FROM oauth_grants WHERE id = $1")
            .bind(grant_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool> {
        let result = sqlx::query(
            "DELETE FROM oauth_grants
             WHERE client_id = $1 AND (access_token_hash = $2 OR refresh_token_hash = $2)",
        )
        .bind(client_id)
        .bind(token_hash)
        .execute(&self.db)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>> {
        let rows: Vec<(Uuid, String, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT g.id, c.name, g.created_at, g.refreshed_at
             FROM oauth_grants g JOIN oauth_clients c ON c.id = g.client_id
             WHERE g.user_id = $1 AND g.refresh_expires_at > $2
             ORDER BY g.created_at DESC",
        )
        .bind(user_id)
        .bind(now)
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, client_name, connected_at, last_refreshed_at)| ConnectedApp {
                    id,
                    client_name,
                    connected_at,
                    last_refreshed_at,
                },
            )
            .collect())
    }

    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM oauth_grants WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.db)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()> {
        let mut transaction = self.db.begin().await?;
        sqlx::query("DELETE FROM oauth_grants WHERE refresh_expires_at <= $1")
            .bind(cutoffs.grants_expired_before)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "DELETE FROM oauth_authorization_codes c
             WHERE c.expires_at <= $1
               AND NOT EXISTS (SELECT 1 FROM oauth_grants g WHERE g.id = c.grant_id)",
        )
        .bind(cutoffs.codes_expired_before)
        .execute(&mut *transaction)
        .await?;
        sqlx::query("DELETE FROM oauth_clients WHERE authorized_at IS NULL AND created_at <= $1")
            .bind(cutoffs.clients_registered_before)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }
}
