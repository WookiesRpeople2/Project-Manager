use std::sync::Arc;

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
};
use project_manager::{
    http::{auth, router, state::AppState},
    platform::files::ObjectStore,
    repositories::{notifications::PgNotificationRepository, tasks::PgTaskRepository},
    services::{notifications::settings::AlertSettings, tasks::Tasks},
};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

fn offline_state() -> AppState {
    let s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("test"))
        .build();
    let db = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    let events = project_manager::events::ProjectEvents::default();
    AppState {
        tasks: Tasks::new(PgTaskRepository::new(db.clone()), events.clone()),
        events,
        alert_settings: AlertSettings::new(PgNotificationRepository::new(db.clone())),
        db,
        jwt_secret: "test".into(),
        frontend_origin: "http://localhost".into(),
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

async fn mcp(token: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut request = Request::post("/api/mcp").header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = router::app()
        .with_state(offline_state())
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, json)
}

fn token() -> String {
    auth::create_token(Uuid::nil(), "test").unwrap()
}

#[tokio::test]
async fn mcp_requires_a_bearer_token() {
    let (status, body) = mcp(
        None,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "unauthorized");
}

#[tokio::test]
async fn mcp_initialize_lists_tools_and_accepts_notifications() {
    let auth = token();

    let (status, body) = mcp(
        Some(&auth),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(body["result"]["serverInfo"]["name"], "project-manager");
    assert!(body["result"]["capabilities"]["tools"].is_object());

    let (status, body) = mcp(
        Some(&auth),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_projects",
            "create_project",
            "list_columns",
            "create_column",
            "list_sprints",
            "create_sprint",
            "create_sprint_objective",
            "list_features",
            "create_feature",
            "create_task",
        ]
    );

    let (status, _) = mcp(
        Some(&auth),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn mcp_rejects_unknown_tools_without_hitting_the_database() {
    let (status, body) = mcp(
        Some(&token()),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "delete_everything", "arguments": {} }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["error"]["code"], -32602);
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("unknown tool"));
}
