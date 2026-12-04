//! OAuth 2.1 authorization server for the MCP endpoint, following the MCP
//! authorization spec (2026-07-28): dynamic client registration (RFC 7591),
//! authorization code + S256 PKCE, resource indicators (RFC 8707), `iss` in
//! authorization responses (RFC 9207) and rotating refresh tokens.
//!
//! Tokens are opaque random strings; only their SHA-256 hashes are stored, so a
//! database leak does not leak usable credentials, and deleting a grant revokes it.

mod client_metadata;
pub mod repository;

use self::client_metadata::MetadataClients;
use std::{ops::RangeInclusive, sync::Arc, time::Duration as Interval};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{ConnectedApp, OAuthAuthorizationRequest, OAuthConsent},
    services::notifications::hash_token,
    services::oauth::repository::{
        AuthorizationCode, CleanupCutoffs, CodeClaim, Grant, OAuthClient, OAuthRepository,
    },
};

pub const MCP_PATH: &str = "/api/mcp";
pub const MCP_SCOPE: &str = "mcp";
pub const PROTECTED_RESOURCE_PATH: &str = "/.well-known/oauth-protected-resource";
pub const GRANT_TYPES: [&str; 2] = ["authorization_code", "refresh_token"];

const CODE_TTL: Duration = Duration::minutes(5);
const ACCESS_TOKEN_TTL: Duration = Duration::hours(1);
const REFRESH_TOKEN_TTL: Duration = Duration::days(30);
/// How long a registered client may take to complete its first authorization.
const UNAUTHORIZED_CLIENT_TTL: Duration = Duration::days(1);
const REVOKED_CODE: &str = "the code was already used; the authorization was revoked";
const CLEANUP_INTERVAL: Interval = Interval::from_secs(60 * 60);

const MAX_REDIRECT_URIS: usize = 10;
const MAX_URI_LENGTH: usize = 2000;
const MAX_CLIENT_NAME_LENGTH: usize = 200;
/// RFC 7636 bounds for both the code verifier and its S256 challenge.
const PKCE_LENGTH: RangeInclusive<usize> = 43..=128;
/// Private-use schemes of MCP clients that predate reverse-domain schemes (RFC 8252 §7.1).
const NATIVE_APP_SCHEMES: &[&str] = &["cursor", "vscode", "vscode-insiders", "windsurf", "zed"];

pub const AUTH_METHOD_NONE: &str = "none";
pub const AUTH_METHODS: &[&str] = &[
    AUTH_METHOD_NONE,
    "client_secret_post",
    "client_secret_basic",
];

/// RFC 7591 client metadata; fields the server does not use are ignored.
#[derive(Debug, Default, Deserialize)]
pub struct ClientRegistration {
    pub client_name: Option<String>,
    pub redirect_uris: Option<Vec<String>>,
    pub token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RegisteredClient {
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret_expires_at: Option<i64>,
    pub client_id_issued_at: i64,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: String,
    pub grant_types: [&'static str; 2],
    pub response_types: [&'static str; 1],
}

/// Form body of a token request. `client_id`/`client_secret` may instead come from HTTP Basic auth.
#[derive(Debug, Default, Deserialize)]
pub struct TokenRequest {
    pub grant_type: Option<String>,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub resource: Option<String>,
    pub scope: Option<String>,
}

/// Form body of an RFC 7009 revocation request. Client credentials may come from HTTP Basic auth.
#[derive(Debug, Default, Deserialize)]
pub struct RevocationRequest {
    pub token: Option<String>,
    /// Accepted but not needed: both token types are looked up.
    pub token_type_hint: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
}

/// Error codes from RFC 6749 §4.1.2.1 and §5.2, RFC 7591 §3.2.2 and RFC 8707 §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthErrorCode {
    InvalidRequest,
    InvalidClient,
    InvalidGrant,
    UnsupportedGrantType,
    UnsupportedResponseType,
    AccessDenied,
    InvalidTarget,
    InvalidRedirectUri,
    InvalidClientMetadata,
    ServerError,
}

impl OAuthErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::InvalidClient => "invalid_client",
            Self::InvalidGrant => "invalid_grant",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::UnsupportedResponseType => "unsupported_response_type",
            Self::AccessDenied => "access_denied",
            Self::InvalidTarget => "invalid_target",
            Self::InvalidRedirectUri => "invalid_redirect_uri",
            Self::InvalidClientMetadata => "invalid_client_metadata",
            Self::ServerError => "server_error",
        }
    }
}

/// An OAuth error response (RFC 6749 §5.2 / RFC 7591 §3.2.2).
#[derive(Debug, PartialEq, Eq)]
pub struct OAuthError {
    pub code: OAuthErrorCode,
    pub description: String,
}

impl OAuthError {
    pub fn new(code: OAuthErrorCode, description: impl Into<String>) -> Self {
        Self {
            code,
            description: description.into(),
        }
    }

    fn invalid_grant(description: impl Into<String>) -> Self {
        Self::new(OAuthErrorCode::InvalidGrant, description)
    }

    fn server_error(error: AppError) -> Self {
        log_storage_error(&error);
        Self::new(
            OAuthErrorCode::ServerError,
            "the authorization server failed",
        )
    }
}

fn log_storage_error(error: &AppError) {
    tracing::error!("oauth storage error: {error}");
}

/// The request cannot be redirected back to the client (unknown client or redirect URI),
/// so the user is shown this message instead.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidAuthorization(pub String);

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

#[derive(Clone)]
pub struct OAuth {
    repository: Arc<dyn OAuthRepository>,
    issuer: String,
    clock: Clock,
    metadata_clients: Arc<MetadataClients>,
}

struct ValidRequest {
    client: OAuthClient,
    redirect_uri: String,
    local_redirect: bool,
    metadata_client: bool,
}

impl OAuth {
    pub fn new(repository: impl OAuthRepository + 'static, public_origin: &str) -> Self {
        Self {
            repository: Arc::new(repository),
            issuer: public_origin.trim_end_matches('/').to_string(),
            clock: Arc::new(Utc::now),
            metadata_clients: Arc::default(),
        }
    }

    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// Issuer identifier of the authorization server (RFC 8414): the app's public origin.
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// Canonical URI of the MCP server, the only resource tokens are issued for.
    pub fn resource(&self) -> String {
        format!("{}{MCP_PATH}", self.issuer)
    }

    pub fn resource_metadata_url(&self) -> String {
        format!("{}{PROTECTED_RESOURCE_PATH}{MCP_PATH}", self.issuer)
    }

    pub async fn register(
        &self,
        registration: ClientRegistration,
    ) -> Result<RegisteredClient, OAuthError> {
        let redirect_uris = registration.redirect_uris.unwrap_or_default();
        if redirect_uris.is_empty() || redirect_uris.len() > MAX_REDIRECT_URIS {
            return Err(OAuthError::new(
                OAuthErrorCode::InvalidRedirectUri,
                format!("register between 1 and {MAX_REDIRECT_URIS} redirect_uris"),
            ));
        }
        for uri in &redirect_uris {
            allowed_redirect(uri).map_err(|reason| {
                OAuthError::new(
                    OAuthErrorCode::InvalidRedirectUri,
                    format!("{uri}: {reason}"),
                )
            })?;
        }
        let auth_method = registration
            .token_endpoint_auth_method
            .unwrap_or_else(|| AUTH_METHOD_NONE.into());
        if !AUTH_METHODS.contains(&auth_method.as_str()) {
            return Err(OAuthError::new(
                OAuthErrorCode::InvalidClientMetadata,
                format!("unsupported token_endpoint_auth_method: {auth_method}"),
            ));
        }
        let client_name = registration
            .client_name
            .map(|name| {
                name.trim()
                    .chars()
                    .take(MAX_CLIENT_NAME_LENGTH)
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unnamed MCP client".into());
        let client_secret = (auth_method != AUTH_METHOD_NONE).then(|| random_token(""));
        let client = OAuthClient {
            id: random_token("pmc_"),
            name: client_name,
            redirect_uris,
            auth_method,
            secret_hash: client_secret.as_deref().map(hash_token),
            created_at: (self.clock)(),
        };
        self.repository
            .insert_client(&client)
            .await
            .map_err(OAuthError::server_error)?;
        Ok(RegisteredClient {
            client_secret_expires_at: client_secret.as_ref().map(|_| 0),
            client_secret,
            client_id: client.id,
            client_id_issued_at: client.created_at.timestamp(),
            client_name: client.name,
            redirect_uris: client.redirect_uris,
            token_endpoint_auth_method: client.auth_method,
            grant_types: GRANT_TYPES,
            response_types: ["code"],
        })
    }

    /// Validates an authorization request for the consent page.
    pub async fn review(
        &self,
        request: &OAuthAuthorizationRequest,
    ) -> Result<OAuthConsent, InvalidAuthorization> {
        let valid = self.validate_client(request).await?;
        Ok(OAuthConsent {
            client_name: valid.client.name.clone(),
            redirect_uri: valid.redirect_uri.clone(),
            local_redirect: valid.local_redirect,
            scope: MCP_SCOPE.into(),
            error_redirect: self
                .validate_parameters(request)
                .err()
                .map(|error| self.error_redirect(&valid.redirect_uri, request, &error)),
        })
    }

    /// Records the user's decision and returns where to send the browser next.
    pub async fn decide(
        &self,
        user_id: Uuid,
        request: &OAuthAuthorizationRequest,
        approve: bool,
    ) -> Result<String, InvalidAuthorization> {
        let valid = self.validate_client(request).await?;
        let refuse = |error: OAuthError| self.error_redirect(&valid.redirect_uri, request, &error);
        if let Err(error) = self.validate_parameters(request) {
            return Ok(refuse(error));
        }
        if !approve {
            return Ok(refuse(OAuthError::new(
                OAuthErrorCode::AccessDenied,
                "the user denied access",
            )));
        }
        if valid.metadata_client {
            if let Err(storage) = self.repository.ensure_metadata_client(&valid.client).await {
                return Ok(refuse(OAuthError::server_error(storage)));
            }
        }
        let code = random_token("");
        let stored = AuthorizationCode {
            code_hash: hash_token(&code),
            client_id: valid.client.id.clone(),
            user_id,
            redirect_uri: valid.redirect_uri.clone(),
            code_challenge: request.code_challenge.clone().unwrap_or_default(),
            scope: MCP_SCOPE.into(),
            resource: self.resource(),
            expires_at: (self.clock)() + CODE_TTL,
        };
        if let Err(storage) = self.repository.insert_code(&stored).await {
            return Ok(refuse(OAuthError::server_error(storage)));
        }
        Ok(self.redirect(&valid.redirect_uri, request, &[("code", &code)]))
    }

    pub async fn exchange(&self, request: TokenRequest) -> Result<TokenResponse, OAuthError> {
        let client = self
            .authenticate_client(
                request.client_id.as_deref(),
                request.client_secret.as_deref(),
            )
            .await?;
        if let Some(resource) = request.resource.as_deref() {
            if !self.is_resource(resource) {
                return Err(OAuthError::new(
                    OAuthErrorCode::InvalidTarget,
                    "tokens are only issued for this server's MCP endpoint",
                ));
            }
        }
        match request.grant_type.as_deref() {
            Some("authorization_code") => self.redeem_code(&client, &request).await,
            Some("refresh_token") => self.refresh(&client, &request).await,
            _ => Err(OAuthError::new(
                OAuthErrorCode::UnsupportedGrantType,
                "use authorization_code or refresh_token",
            )),
        }
    }

    /// RFC 7009 token revocation. Revoking either token of a grant revokes the whole grant.
    /// Unknown tokens and tokens issued to other clients succeed without effect (§2.2).
    pub async fn revoke(&self, request: RevocationRequest) -> Result<(), OAuthError> {
        let client = self
            .authenticate_client(
                request.client_id.as_deref(),
                request.client_secret.as_deref(),
            )
            .await?;
        let token = request
            .token
            .as_deref()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| OAuthError::new(OAuthErrorCode::InvalidRequest, "token is required"))?;
        self.repository
            .delete_client_grant_by_token(&client.id, &hash_token(token))
            .await
            .map_err(OAuthError::server_error)?;
        Ok(())
    }

    /// The MCP clients the user authorized whose access has not expired.
    pub async fn connected_apps(&self, user_id: Uuid) -> AppResult<Vec<ConnectedApp>> {
        self.repository
            .connected_apps(user_id, (self.clock)())
            .await
    }

    /// Revokes one of the user's connected apps; false when the user has no such grant.
    pub async fn disconnect(&self, user_id: Uuid, grant_id: Uuid) -> AppResult<bool> {
        self.repository.delete_user_grant(user_id, grant_id).await
    }

    /// Deletes expired grants and codes, and clients that never completed an authorization.
    /// Used codes are kept while their grant lives so a replayed code can still revoke it, and
    /// expired codes get one code lifetime of grace so a redemption in flight is not cut off.
    pub async fn sweep(&self) -> AppResult<()> {
        let now = (self.clock)();
        self.repository
            .delete_stale(CleanupCutoffs {
                grants_expired_before: now,
                codes_expired_before: now - CODE_TTL,
                clients_registered_before: now - UNAUTHORIZED_CLIENT_TTL,
            })
            .await
    }

    /// Runs `sweep` every hour in the background.
    pub fn spawn_cleanup(self) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(CLEANUP_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if let Err(error) = self.sweep().await {
                    tracing::error!("oauth cleanup failed: {error}");
                }
            }
        });
    }

    /// Returns the user an MCP access token belongs to, if it is valid for this server.
    pub async fn authenticate(&self, access_token: &str) -> AppResult<Option<Uuid>> {
        let grant = self
            .repository
            .grant_by_access_token(&hash_token(access_token))
            .await?;
        Ok(grant
            .filter(|grant| grant.access_expires_at > (self.clock)())
            .filter(|grant| grant.resource == self.resource())
            .map(|grant| grant.user_id))
    }

    async fn redeem_code(
        &self,
        client: &OAuthClient,
        request: &TokenRequest,
    ) -> Result<TokenResponse, OAuthError> {
        let code = request
            .code
            .as_deref()
            .ok_or_else(|| OAuthError::new(OAuthErrorCode::InvalidRequest, "code is required"))?;
        let code_hash = hash_token(code);
        let grant_id = Uuid::new_v4();
        let claim = self
            .repository
            .claim_code(&code_hash, grant_id)
            .await
            .map_err(OAuthError::server_error)?;
        let stored = match claim {
            CodeClaim::Claimed(stored) => stored,
            CodeClaim::Reused => return Err(self.reject_reused_code(&code_hash).await),
            CodeClaim::Unknown => {
                return Err(OAuthError::invalid_grant("unknown or already used code"))
            }
        };
        if stored.expires_at <= (self.clock)() {
            return Err(OAuthError::invalid_grant("the code expired"));
        }
        if stored.client_id != client.id {
            return Err(OAuthError::invalid_grant(
                "the code was issued to another client",
            ));
        }
        if request
            .redirect_uri
            .as_deref()
            .is_some_and(|uri| uri != stored.redirect_uri)
        {
            return Err(OAuthError::invalid_grant("redirect_uri does not match"));
        }
        let verifier = request.code_verifier.as_deref().unwrap_or_default();
        if !PKCE_LENGTH.contains(&verifier.len())
            || pkce_challenge(verifier) != stored.code_challenge
        {
            return Err(OAuthError::invalid_grant("PKCE verification failed"));
        }
        let (grant, response) = self.new_tokens(grant_id, client, stored.user_id, &stored.scope);
        let inserted = self
            .repository
            .insert_grant(&grant, &code_hash)
            .await
            .map_err(OAuthError::server_error)?;
        if !inserted {
            return Err(OAuthError::invalid_grant(REVOKED_CODE));
        }
        Ok(response)
    }

    async fn refresh(
        &self,
        client: &OAuthClient,
        request: &TokenRequest,
    ) -> Result<TokenResponse, OAuthError> {
        let presented = request.refresh_token.as_deref().ok_or_else(|| {
            OAuthError::new(OAuthErrorCode::InvalidRequest, "refresh_token is required")
        })?;
        let presented_hash = hash_token(presented);
        let Some(current) = self
            .repository
            .grant_by_refresh_token(&presented_hash)
            .await
            .map_err(OAuthError::server_error)?
        else {
            return Err(self.reject_replayed_refresh(&presented_hash).await);
        };
        if current.client_id != client.id || current.refresh_expires_at <= (self.clock)() {
            return Err(OAuthError::invalid_grant(
                "unknown or expired refresh token",
            ));
        }
        let (mut grant, response) =
            self.new_tokens(current.id, client, current.user_id, &current.scope);
        grant.previous_refresh_token_hash = Some(presented_hash.clone());
        let issued_at = grant.created_at;
        grant.created_at = current.created_at;
        grant.refreshed_at = Some(issued_at);
        let rotated = self
            .repository
            .rotate_grant(&presented_hash, &grant)
            .await
            .map_err(OAuthError::server_error)?;
        if !rotated {
            return Err(self.reject_replayed_refresh(&presented_hash).await);
        }
        Ok(response)
    }

    /// A refresh token that was already rotated away means it leaked or a client misbehaved,
    /// so the grant it belonged to is revoked (OAuth 2.1 §4.3.1). This includes a concurrent
    /// refresh that lost the race; the client then has to authorize again. Only the token one
    /// rotation back is remembered, so older tokens are simply rejected.
    async fn reject_replayed_refresh(&self, presented_hash: &str) -> OAuthError {
        match self
            .repository
            .delete_grant_by_previous_refresh_token(presented_hash)
            .await
        {
            Ok(true) => OAuthError::invalid_grant(
                "the refresh token was already used; the authorization was revoked",
            ),
            Ok(false) => OAuthError::invalid_grant("unknown or expired refresh token"),
            Err(error) => OAuthError::server_error(error),
        }
    }

    /// A code redeemed twice may have been intercepted, so the tokens issued from it
    /// are revoked (OAuth 2.1 §4.1.3).
    async fn reject_reused_code(&self, code_hash: &str) -> OAuthError {
        match self.repository.revoke_code(code_hash).await {
            Ok(true) => OAuthError::invalid_grant(REVOKED_CODE),
            Ok(false) => OAuthError::invalid_grant("unknown or already used code"),
            Err(error) => OAuthError::server_error(error),
        }
    }

    async fn authenticate_client(
        &self,
        client_id: Option<&str>,
        client_secret: Option<&str>,
    ) -> Result<OAuthClient, OAuthError> {
        let client_id = client_id.ok_or_else(|| {
            OAuthError::new(OAuthErrorCode::InvalidClient, "client_id is required")
        })?;
        let client = self
            .repository
            .client(client_id)
            .await
            .map_err(OAuthError::server_error)?
            .ok_or_else(|| OAuthError::new(OAuthErrorCode::InvalidClient, "unknown client"))?;
        if let Some(secret_hash) = &client.secret_hash {
            if client_secret.map(hash_token).as_ref() != Some(secret_hash) {
                return Err(OAuthError::new(
                    OAuthErrorCode::InvalidClient,
                    "client authentication failed",
                ));
            }
        }
        Ok(client)
    }

    fn new_tokens(
        &self,
        id: Uuid,
        client: &OAuthClient,
        user_id: Uuid,
        scope: &str,
    ) -> (Grant, TokenResponse) {
        let now = (self.clock)();
        let access_token = random_token("pm_at_");
        let refresh_token = random_token("pm_rt_");
        let grant = Grant {
            id,
            client_id: client.id.clone(),
            user_id,
            scope: scope.into(),
            resource: self.resource(),
            access_token_hash: hash_token(&access_token),
            access_expires_at: now + ACCESS_TOKEN_TTL,
            refresh_token_hash: hash_token(&refresh_token),
            refresh_expires_at: now + REFRESH_TOKEN_TTL,
            previous_refresh_token_hash: None,
            created_at: now,
            refreshed_at: None,
        };
        let response = TokenResponse {
            access_token,
            token_type: "Bearer",
            expires_in: ACCESS_TOKEN_TTL.num_seconds(),
            refresh_token,
            scope: scope.into(),
        };
        (grant, response)
    }

    async fn validate_client(
        &self,
        request: &OAuthAuthorizationRequest,
    ) -> Result<ValidRequest, InvalidAuthorization> {
        let invalid = |message: &str| InvalidAuthorization(message.into());
        let client_id = request
            .client_id
            .as_deref()
            .ok_or_else(|| invalid("The request is missing client_id."))?;
        let metadata_client = client_id.contains("://");
        let client = if metadata_client {
            self.metadata_clients
                .get(client_id)
                .await
                .ok_or_else(|| invalid("This app's client metadata is unavailable or invalid."))?
        } else {
            self.repository
                .client(client_id)
                .await
                .map_err(|error| {
                    log_storage_error(&error);
                    invalid("The authorization server failed. Try again.")
                })?
                .ok_or_else(|| invalid("This app is not registered. Reconnect it from the app."))?
        };
        let redirect_uri = match request.redirect_uri.as_deref() {
            Some(uri) => client
                .redirect_uris
                .iter()
                .any(|registered| {
                    if metadata_client {
                        registered == uri
                    } else {
                        redirect_matches(registered, uri)
                    }
                })
                .then(|| uri.to_string()),
            None if !metadata_client && client.redirect_uris.len() == 1 => {
                Some(client.redirect_uris[0].clone())
            }
            None => None,
        }
        .ok_or_else(|| invalid("The redirect URI is not registered for this app."))?;
        let local_redirect = is_local_redirect(&redirect_uri);
        Ok(ValidRequest {
            client,
            redirect_uri,
            local_redirect,
            metadata_client,
        })
    }

    fn validate_parameters(&self, request: &OAuthAuthorizationRequest) -> Result<(), OAuthError> {
        if request.response_type.as_deref() != Some("code") {
            return Err(OAuthError::new(
                OAuthErrorCode::UnsupportedResponseType,
                "response_type must be code",
            ));
        }
        let challenge = request.code_challenge.as_deref().unwrap_or_default();
        if request.code_challenge_method.as_deref() != Some("S256")
            || !PKCE_LENGTH.contains(&challenge.len())
        {
            return Err(OAuthError::new(
                OAuthErrorCode::InvalidRequest,
                "PKCE with code_challenge_method=S256 is required",
            ));
        }
        if request
            .resource
            .as_deref()
            .is_some_and(|resource| !self.is_resource(resource))
        {
            return Err(OAuthError::new(
                OAuthErrorCode::InvalidTarget,
                "tokens are only issued for this server's MCP endpoint",
            ));
        }
        Ok(())
    }

    fn is_resource(&self, resource: &str) -> bool {
        canonical(resource).is_some_and(|resource| Some(resource) == canonical(&self.resource()))
    }

    fn error_redirect(
        &self,
        redirect_uri: &str,
        request: &OAuthAuthorizationRequest,
        error: &OAuthError,
    ) -> String {
        self.redirect(
            redirect_uri,
            request,
            &[
                ("error", error.code.as_str()),
                ("error_description", &error.description),
            ],
        )
    }

    fn redirect(
        &self,
        redirect_uri: &str,
        request: &OAuthAuthorizationRequest,
        parameters: &[(&str, &str)],
    ) -> String {
        let mut url = Url::parse(redirect_uri).expect("registered redirect URIs parse");
        {
            let mut query = url.query_pairs_mut();
            for (key, value) in parameters {
                query.append_pair(key, value);
            }
            if let Some(state) = &request.state {
                query.append_pair("state", state);
            }
            query.append_pair("iss", &self.issuer);
        }
        url.into()
    }
}

fn random_token(prefix: &str) -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("{prefix}{}", hex::encode(bytes))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn is_loopback(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn is_local_redirect(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|url| url.scheme() != "https")
}

/// Redirect URIs must be HTTPS, HTTP on a loopback host, or a native app's private-use scheme:
/// a reverse-domain scheme (`com.example.app:/callback`) or a known MCP client's scheme
/// (Cursor and VS Code redirect to `cursor://…` / `vscode://…`).
fn allowed_redirect(uri: &str) -> Result<(), &'static str> {
    if uri.len() > MAX_URI_LENGTH {
        return Err("too long");
    }
    let url = Url::parse(uri).map_err(|_| "not an absolute URI")?;
    if url.fragment().is_some() {
        return Err("must not contain a fragment");
    }
    match url.scheme() {
        "https" => Ok(()),
        "http" if is_loopback(&url) => Ok(()),
        "http" => Err("plain http is only allowed for localhost"),
        scheme if scheme.contains('.') || NATIVE_APP_SCHEMES.contains(&scheme) => Ok(()),
        _ => Err("use https, http on localhost, or a reverse-domain app scheme"),
    }
}

/// Exact match, except that loopback redirects may use any port (RFC 8252 §7.3).
fn redirect_matches(registered: &str, requested: &str) -> bool {
    if registered == requested {
        return true;
    }
    let (Ok(mut registered), Ok(mut requested)) = (Url::parse(registered), Url::parse(requested))
    else {
        return false;
    };
    if !is_loopback(&registered) || !is_loopback(&requested) {
        return false;
    }
    let _ = registered.set_port(None);
    let _ = requested.set_port(None);
    registered == requested
}

/// RFC 8707 resource URIs compared with case-insensitive scheme and host and no trailing slash.
fn canonical(uri: &str) -> Option<String> {
    let url = Url::parse(uri).ok()?;
    if url.fragment().is_some() || url.query().is_some() {
        return None;
    }
    let authority = match url.port() {
        Some(port) => format!("{}:{port}", url.host_str()?),
        None => url.host_str()?.to_string(),
    };
    Some(format!(
        "{}://{authority}{}",
        url.scheme(),
        url.path().trim_end_matches('/')
    ))
}
