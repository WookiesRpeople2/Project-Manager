#![allow(dead_code)]

pub use project_manager::mcp::oauth::testing::*;

use std::sync::Arc;

use project_manager::{
    http::{
        entities::users,
        migration,
        platform::files::ObjectStore,
        services::{
            alert_settings::AlertSettings, features::Features, projects::Projects,
            sprints::Sprints, tasks::Tasks,
        },
        state::AppState,
    },
    mcp::oauth::service::OAuth,
};
use sea_orm::{ActiveModelTrait, Database, DatabaseConnection, Set};
use tokio::sync::OnceCell;
use uuid::Uuid;

pub const JWT_SECRET: &str = "test";

static MIGRATED: OnceCell<()> = OnceCell::const_new();

/// The Postgres database `DATABASE_URL` names, migrated by the first test to ask.
pub async fn database() -> DatabaseConnection {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = Database::connect(&url).await.unwrap();
    MIGRATED
        .get_or_init(|| async { migration::run(&db).await.unwrap() })
        .await;
    db
}

/// Inserts a user with a unique email.
pub async fn user(db: &DatabaseConnection, name: &str) -> Uuid {
    users::ActiveModel {
        email: Set(format!("{}@example.com", Uuid::new_v4())),
        password_hash: Set(String::new()),
        name: Set(name.into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap()
    .id
}

/// App state whose database and object store are never reached.
pub fn offline_state(oauth: OAuth) -> AppState {
    let db = DatabaseConnection::default();
    AppState {
        tasks: Tasks::new(db.clone(), Default::default()),
        events: Default::default(),
        projects: Projects::new(db.clone(), Default::default()),
        features: Features::new(db.clone(), Default::default()),
        sprints: Sprints::new(db.clone(), Default::default()),
        alert_settings: AlertSettings::new(db.clone()),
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
) -> (String, project_manager::mcp::oauth::service::TokenResponse) {
    use project_manager::http::models::OAuthAuthorizationRequest;
    use project_manager::mcp::oauth::service::{ClientRegistration, TokenRequest};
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
