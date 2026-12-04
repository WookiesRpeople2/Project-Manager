mod postgres;
mod records;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::http::{error::AppResult, models::ConnectedApp};

pub use records::{AuthorizationCode, CleanupCutoffs, CodeClaim, Grant, OAuthClient};

#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>>;
    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()>;
    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim>;
    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool>;
    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>>;
    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>>;
    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool>;
    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool>;
    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool>;
    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool>;
    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>>;
    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool>;
    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()>;
}
