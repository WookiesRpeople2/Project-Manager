#![allow(dead_code)]

pub use common::testing::*;

use std::sync::Arc;

use common::{
    repositories::{
        FeatureRepository, PgAlertSettingsRepository, PgTaskRepository, ProjectRepository,
        SprintRepository,
    },
    services::{features::Features, projects::Projects, sprints::Sprints, tasks::Tasks},
};
use project_manager::http::{
    platform::files::ObjectStore,
    services::{alert_settings::AlertSettings, oauth::OAuth},
    state::AppState,
};

pub const JWT_SECRET: &str = "test";

pub fn offline_state(oauth: OAuth) -> AppState {
    let db = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    AppState {
        tasks: Tasks::new(PgTaskRepository::new(db.clone()), Default::default()),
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
        store: offline_store(),
    }
}

pub fn oauth() -> OAuth {
    OAuth::new(MemoryOAuthRepository::default(), ORIGIN)
}

/// Runs the whole OAuth flow through the service and returns an MCP access token.
pub async fn access_token(oauth: &OAuth, user: uuid::Uuid) -> String {
    connect(oauth, user).await.1.access_token
}

/// Registers a public client, approves it for `user` and redeems the code.
pub async fn connect(
    oauth: &OAuth,
    user: uuid::Uuid,
) -> (
    String,
    project_manager::http::services::oauth::TokenResponse,
) {
    use common::models::OAuthAuthorizationRequest;
    use project_manager::http::services::oauth::{ClientRegistration, TokenRequest};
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

/// An object store client that is never reached: for tests of routes that do not touch files.
pub fn offline_store() -> ObjectStore {
    let s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("test"))
        .build();
    ObjectStore::new(aws_sdk_s3::Client::from_conf(s3), "test".into())
}
