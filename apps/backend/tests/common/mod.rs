#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use project_manager::{
    error::AppResult,
    http::state::AppState,
    platform::files::ObjectStore,
    repositories::{
        notifications::PgNotificationRepository,
        oauth::{AuthorizationCode, Grant, OAuthClient, OAuthRepository},
    },
    services::{notifications::settings::AlertSettings, oauth::OAuth},
};

pub const ORIGIN: &str = "https://pm.example.com";
pub const JWT_SECRET: &str = "test";

#[derive(Default)]
struct Tables {
    clients: Vec<OAuthClient>,
    codes: Vec<AuthorizationCode>,
    grants: Vec<Grant>,
}

/// In-memory stand-in for the Postgres OAuth tables.
#[derive(Clone, Default)]
pub struct MemoryOAuthRepository(Arc<Mutex<Tables>>);

#[async_trait::async_trait]
impl OAuthRepository for MemoryOAuthRepository {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()> {
        self.0.lock().unwrap().clients.push(client.clone());
        Ok(())
    }

    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()> {
        let mut tables = self.0.lock().unwrap();
        if !tables.clients.iter().any(|stored| stored.id == client.id) {
            tables.clients.push(client.clone());
        }
        Ok(())
    }

    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>> {
        let tables = self.0.lock().unwrap();
        Ok(tables
            .clients
            .iter()
            .find(|client| client.id == id)
            .cloned())
    }

    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()> {
        self.0.lock().unwrap().codes.push(code.clone());
        Ok(())
    }

    async fn take_code(&self, code_hash: &str) -> AppResult<Option<AuthorizationCode>> {
        let mut tables = self.0.lock().unwrap();
        let index = tables
            .codes
            .iter()
            .position(|code| code.code_hash == code_hash);
        Ok(index.map(|index| tables.codes.remove(index)))
    }

    async fn insert_grant(&self, grant: &Grant) -> AppResult<()> {
        self.0.lock().unwrap().grants.push(grant.clone());
        Ok(())
    }

    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>> {
        let tables = self.0.lock().unwrap();
        Ok(tables
            .grants
            .iter()
            .find(|grant| grant.access_token_hash == access_token_hash)
            .cloned())
    }

    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>> {
        let tables = self.0.lock().unwrap();
        Ok(tables
            .grants
            .iter()
            .find(|grant| grant.refresh_token_hash == refresh_token_hash)
            .cloned())
    }

    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool> {
        let mut tables = self.0.lock().unwrap();
        let Some(stored) = tables.grants.iter_mut().find(|stored| {
            stored.id == grant.id && stored.refresh_token_hash == previous_refresh_hash
        }) else {
            return Ok(false);
        };
        *stored = grant.clone();
        Ok(true)
    }

    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool> {
        let mut tables = self.0.lock().unwrap();
        let before = tables.grants.len();
        tables.grants.retain(|grant| {
            grant.previous_refresh_token_hash.as_deref() != Some(refresh_token_hash)
        });
        Ok(tables.grants.len() < before)
    }
}

pub fn oauth() -> OAuth {
    OAuth::new(MemoryOAuthRepository::default(), ORIGIN)
}

pub fn offline_state(oauth: OAuth) -> AppState {
    let s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("test"))
        .build();
    let db = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    AppState {
        tasks: project_manager::services::tasks::Tasks::new(
            project_manager::repositories::tasks::PgTaskRepository::new(db.clone()),
            Default::default(),
        ),
        events: Default::default(),
        alert_settings: AlertSettings::new(PgNotificationRepository::new(db.clone())),
        oauth,
        db,
        jwt_secret: JWT_SECRET.into(),
        frontend_origin: ORIGIN.into(),
        github_client_id: None,
        github_client_secret: None,
        github_callback_url: String::new(),
        github_token: None,
        email: None,
        discord: None,
        discord_client_secret: None,
        discord_callback_url: String::new(),
        integrations_secrets: None,
        oauth_states: Arc::default(),
        store: ObjectStore::new(aws_sdk_s3::Client::from_conf(s3), "test".into()),
    }
}

pub const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
pub const VERIFIER: &str = "dBjftJeZ4CVP-mJ92K9pPC6OoiZ7c1XQfyXqrd8IuWa";

pub fn challenge(verifier: &str) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use sha2::{Digest, Sha256};
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Runs the whole OAuth flow through the service and returns an MCP access token.
pub async fn access_token(oauth: &OAuth, user: uuid::Uuid) -> String {
    use project_manager::{
        models::OAuthAuthorizationRequest,
        services::oauth::{ClientRegistration, TokenRequest},
    };
    let client = oauth
        .register(ClientRegistration {
            client_name: Some("Test".into()),
            redirect_uris: Some(vec![CALLBACK.into()]),
            token_endpoint_auth_method: None,
        })
        .await
        .unwrap();
    let request = OAuthAuthorizationRequest {
        response_type: Some("code".into()),
        client_id: Some(client.client_id.clone()),
        redirect_uri: Some(CALLBACK.into()),
        code_challenge: Some(challenge(VERIFIER)),
        code_challenge_method: Some("S256".into()),
        ..Default::default()
    };
    let redirect = oauth.decide(user, &request, true).await.unwrap();
    let code = url::Url::parse(&redirect)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "code")
        .unwrap()
        .1
        .into_owned();
    oauth
        .exchange(TokenRequest {
            grant_type: Some("authorization_code".into()),
            code: Some(code),
            code_verifier: Some(VERIFIER.into()),
            client_id: Some(client.client_id),
            ..Default::default()
        })
        .await
        .unwrap()
        .access_token
}
