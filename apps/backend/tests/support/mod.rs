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

pub async fn database() -> DatabaseConnection {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = Database::connect(&url).await.unwrap();
    MIGRATED
        .get_or_init(|| async { migration::run(&db).await.unwrap() })
        .await;
    db
}

pub async fn user(db: &DatabaseConnection, name: &str) -> Uuid {
    users::ActiveModel {
        email: Set(format!("{}@example.com", Uuid::new_v4())),
        password_hash: Set(None),
        name: Set(name.into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap()
    .id
}

pub fn offline_state(oauth: OAuth) -> AppState {
    state(DatabaseConnection::default(), oauth)
}

pub async fn call(
    db: &DatabaseConnection,
    user: Uuid,
    method: &str,
    path: &str,
    body: serde_json::Value,
) -> (u16, serde_json::Value) {
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request},
    };
    use project_manager::{app, http::auth::create_token};
    use tower::ServiceExt;

    let token = create_token(user, JWT_SECRET).unwrap();
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app::router(state(db.clone(), oauth()))
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

pub fn state(db: DatabaseConnection, oauth: OAuth) -> AppState {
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

pub async fn access_token(oauth: &OAuth, user: uuid::Uuid) -> String {
    connect(oauth, user).await.1.access_token
}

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

pub fn offline_store() -> ObjectStore {
    let s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("test"))
        .build();
    ObjectStore::new(aws_sdk_s3::Client::from_conf(s3), "test".into())
}
