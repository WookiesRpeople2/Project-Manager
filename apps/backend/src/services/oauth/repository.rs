//! Storage contract for the OAuth 2.1 authorization server that guards the MCP endpoint.
//! Secrets (client secrets, codes, tokens) are stored only as SHA-256 hashes.

use chrono::{DateTime, Utc};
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
