#![allow(dead_code)]

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use chrono::{DateTime, Utc};
use project_manager::{
    error::AppResult,
    http::repositories::alert_settings::PgAlertSettingsRepository,
    http::state::AppState,
    models::ConnectedApp,
    platform::files::ObjectStore,
    services::{
        notifications::settings::AlertSettings,
        oauth::{
            repository::{
                AuthorizationCode, CleanupCutoffs, CodeClaim, Grant, OAuthClient, OAuthRepository,
            },
            OAuth,
        },
    },
};
use project_manager::{
    repositories::{
        features::FeatureRepository, projects::ProjectRepository, sprints::SprintRepository,
    },
    services::{features::Features, projects::Projects, sprints::Sprints},
};
use uuid::Uuid;

pub const ORIGIN: &str = "https://pm.example.com";
pub const JWT_SECRET: &str = "test";

#[derive(Default)]
struct Tables {
    clients: Vec<OAuthClient>,
    codes: Vec<AuthorizationCode>,
    grants: Vec<Grant>,
    authorized_clients: HashSet<String>,
    /// Used codes and the grant each one issued.
    used_codes: HashMap<String, Uuid>,
    revoked_codes: HashSet<String>,
    /// Simulates a replay of the code landing between claiming it and storing its grant.
    replay_before_grant: bool,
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

    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim> {
        let mut tables = self.0.lock().unwrap();
        if tables.used_codes.contains_key(code_hash) {
            return Ok(CodeClaim::Reused);
        }
        let Some(code) = tables
            .codes
            .iter()
            .find(|code| code.code_hash == code_hash)
            .cloned()
        else {
            return Ok(CodeClaim::Unknown);
        };
        tables.used_codes.insert(code_hash.into(), grant_id);
        Ok(CodeClaim::Claimed(code))
    }

    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool> {
        let mut tables = self.0.lock().unwrap();
        if tables.replay_before_grant {
            tables.revoked_codes.insert(code_hash.into());
            let issued = tables.used_codes.get(code_hash).copied();
            tables.grants.retain(|stored| Some(stored.id) != issued);
        }
        let live = tables.codes.iter().any(|code| code.code_hash == code_hash)
            && !tables.revoked_codes.contains(code_hash);
        if !live {
            return Ok(false);
        }
        tables.authorized_clients.insert(grant.client_id.clone());
        tables.grants.push(grant.clone());
        Ok(true)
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

    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool> {
        let issued = {
            let mut tables = self.0.lock().unwrap();
            if !tables.codes.iter().any(|code| code.code_hash == code_hash) {
                return Ok(false);
            }
            tables.revoked_codes.insert(code_hash.into());
            tables.used_codes.get(code_hash).copied()
        };
        Ok(issued.is_some_and(|id| self.remove_grants(|grant| grant.id == id)))
    }

    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool> {
        Ok(self.remove_grants(|grant| {
            grant.client_id == client_id
                && (grant.access_token_hash == token_hash || grant.refresh_token_hash == token_hash)
        }))
    }

    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>> {
        let tables = self.0.lock().unwrap();
        let mut apps: Vec<ConnectedApp> = tables
            .grants
            .iter()
            .filter(|grant| grant.user_id == user_id && grant.refresh_expires_at > now)
            .filter_map(|grant| {
                let client = tables
                    .clients
                    .iter()
                    .find(|client| client.id == grant.client_id)?;
                Some(ConnectedApp {
                    id: grant.id,
                    client_name: client.name.clone(),
                    connected_at: grant.created_at,
                    last_refreshed_at: grant.refreshed_at,
                })
            })
            .collect();
        apps.sort_by_key(|app| std::cmp::Reverse(app.connected_at));
        Ok(apps)
    }

    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        Ok(self.remove_grants(|grant| grant.id == id && grant.user_id == user_id))
    }

    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()> {
        let mut guard = self.0.lock().unwrap();
        let tables = &mut *guard;
        tables
            .grants
            .retain(|grant| grant.refresh_expires_at > cutoffs.grants_expired_before);
        let live: HashSet<Uuid> = tables.grants.iter().map(|grant| grant.id).collect();
        let used_codes = &mut tables.used_codes;
        tables.codes.retain(|code| {
            code.expires_at > cutoffs.codes_expired_before
                || used_codes
                    .get(&code.code_hash)
                    .is_some_and(|grant| live.contains(grant))
        });
        let kept: HashSet<String> = tables
            .codes
            .iter()
            .map(|code| code.code_hash.clone())
            .collect();
        used_codes.retain(|code_hash, _| kept.contains(code_hash));
        tables
            .revoked_codes
            .retain(|code_hash| kept.contains(code_hash));
        let authorized = &tables.authorized_clients;
        tables.clients.retain(|client| {
            authorized.contains(&client.id) || client.created_at > cutoffs.clients_registered_before
        });
        let clients: HashSet<String> = tables
            .clients
            .iter()
            .map(|client| client.id.clone())
            .collect();
        tables
            .codes
            .retain(|code| clients.contains(&code.client_id));
        tables
            .grants
            .retain(|grant| clients.contains(&grant.client_id));
        Ok(())
    }
}

impl MemoryOAuthRepository {
    fn remove_grants(&self, matches: impl Fn(&Grant) -> bool) -> bool {
        let mut tables = self.0.lock().unwrap();
        let before = tables.grants.len();
        tables.grants.retain(|grant| !matches(grant));
        tables.grants.len() < before
    }
}

impl MemoryOAuthRepository {
    /// A repository where every code is replayed while its first redemption is in flight.
    pub fn replaying_before_grant() -> Self {
        let repository = Self::default();
        repository.0.lock().unwrap().replay_before_grant = true;
        repository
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
        projects: Projects::new(ProjectRepository::new(db.clone()), Default::default()),
        features: Features::new(FeatureRepository::new(db.clone()), Default::default()),
        sprints: Sprints::new(SprintRepository::new(db.clone()), Default::default()),
        alert_settings: AlertSettings::new(PgAlertSettingsRepository::new(db.clone())),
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
    connect(oauth, user).await.1.access_token
}

/// Registers a public client, approves it for `user` and redeems the code.
pub async fn connect(
    oauth: &OAuth,
    user: uuid::Uuid,
) -> (String, project_manager::services::oauth::TokenResponse) {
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
    let tokens = oauth
        .exchange(TokenRequest {
            grant_type: Some("authorization_code".into()),
            code: Some(code),
            code_verifier: Some(VERIFIER.into()),
            client_id: Some(client.client_id.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    (client.client_id, tokens)
}
