use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::http::entities::{
    oauth_authorization_codes as codes, oauth_clients as clients, oauth_grants as grants,
};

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
    pub previous_refresh_token_hash: Option<String>,
    pub created_at: DateTime<Utc>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub enum CodeClaim {
    Claimed(AuthorizationCode),
    Reused,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub struct CleanupCutoffs {
    pub grants_expired_before: DateTime<Utc>,
    pub codes_expired_before: DateTime<Utc>,
    pub clients_registered_before: DateTime<Utc>,
}

impl From<clients::Model> for OAuthClient {
    fn from(row: clients::Model) -> Self {
        Self {
            id: row.id,
            name: row.name,
            redirect_uris: row.redirect_uris,
            auth_method: row.auth_method,
            secret_hash: row.secret_hash,
            created_at: row.created_at,
        }
    }
}

impl From<codes::Model> for AuthorizationCode {
    fn from(row: codes::Model) -> Self {
        Self {
            code_hash: row.code_hash,
            client_id: row.client_id,
            user_id: row.user_id,
            redirect_uri: row.redirect_uri,
            code_challenge: row.code_challenge,
            scope: row.scope,
            resource: row.resource,
            expires_at: row.expires_at,
        }
    }
}

impl From<grants::Model> for Grant {
    fn from(row: grants::Model) -> Self {
        Self {
            id: row.id,
            client_id: row.client_id,
            user_id: row.user_id,
            scope: row.scope,
            resource: row.resource,
            access_token_hash: row.access_token_hash,
            access_expires_at: row.access_expires_at,
            refresh_token_hash: row.refresh_token_hash,
            refresh_expires_at: row.refresh_expires_at,
            previous_refresh_token_hash: row.previous_refresh_token_hash,
            created_at: row.created_at,
            refreshed_at: row.refreshed_at,
        }
    }
}
