use std::{collections::HashSet, sync::Arc};

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
};
use project_manager::{
    http::{
        auth, repositories::alert_settings::PgAlertSettingsRepository, router, state::AppState,
        MAX_UPLOAD_BYTES, MAX_UPLOAD_MB,
    },
    models::UpdateTaskRequest,
    platform::files::ObjectStore,
    services::notifications::settings::AlertSettings,
    vocabulary::{
        DiscordTargetKind, DocumentKind, MemberRole, MockupKind, RepoKind, RoadmapStatus,
        SprintStatus, TaskPriority,
    },
};
use project_manager::{
    repositories::{
        features::FeatureRepository, projects::ProjectRepository, sprints::SprintRepository,
    },
    services::{features::Features, projects::Projects, sprints::Sprints},
};
use tower::ServiceExt;
use uuid::Uuid;

fn offline_state() -> AppState {
    let s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("test"))
        .build();
    let db = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    AppState {
        events: Default::default(),
        tasks: project_manager::services::tasks::Tasks::new(
            project_manager::repositories::tasks::PgTaskRepository::new(db.clone()),
            Default::default(),
        ),
        projects: Projects::new(ProjectRepository::new(db.clone()), Default::default()),
        features: Features::new(FeatureRepository::new(db.clone()), Default::default()),
        sprints: Sprints::new(SprintRepository::new(db.clone()), Default::default()),
        alert_settings: AlertSettings::new(PgAlertSettingsRepository::new(db.clone())),
        oauth: project_manager::services::oauth::OAuth::new(
            project_manager::oauth::repositories::oauth::PgOAuthRepository::new(db.clone()),
            "http://localhost",
        ),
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

async fn status_of(path: &str) -> StatusCode {
    router::app()
        .with_state(offline_state())
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn the_server_never_serves_the_openapi_document() {
    assert_eq!(status_of("/api/health").await, StatusCode::OK);

    for path in [
        "/openapi.json",
        "/api/openapi.json",
        "/api/openapi",
        "/api/docs",
        "/api/docs/openapi.json",
        "/api-docs/openapi.json",
        "/docs",
        "/swagger",
        "/swagger-ui",
        "/swagger-ui/index.html",
        "/redoc",
        "/scalar",
    ] {
        assert_eq!(status_of(path).await, StatusCode::NOT_FOUND, "{path}");
    }
}

async fn post(path: &str, content_type: &str, body: Vec<u8>) -> (StatusCode, String) {
    let token = auth::create_token(Uuid::nil(), "test").unwrap();
    let request = Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .unwrap();
    let response = router::app()
        .with_state(offline_state())
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn post_form(path: &str, field: &str, size: usize) -> (StatusCode, String) {
    let mut body = format!(
        "--B\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"a.bin\"\r\n\r\n"
    )
    .into_bytes();
    body.resize(body.len() + size, b'x');
    body.extend_from_slice(b"\r\n--B--\r\n");
    post(path, "multipart/form-data; boundary=B", body).await
}

#[tokio::test]
async fn uploads_accept_files_up_to_the_limit() {
    let id = Uuid::nil();
    for path in [
        format!("/api/projects/{id}/documents"),
        format!("/api/projects/{id}/documents/{id}/attachments"),
        format!("/api/projects/{id}/tasks/{id}/mockups/upload"),
    ] {
        let (status, body) = post_form(&path, "other", MAX_UPLOAD_BYTES - 1024).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {body}");
        assert!(body.contains("is required"), "{path} {body}");

        let (status, body) = post_form(&path, "file", MAX_UPLOAD_BYTES + 1).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
        assert_eq!(
            body, r#"{"error":"File is too large (max 50 MB)"}"#,
            "{path}"
        );
    }
}

#[tokio::test]
async fn other_routes_keep_the_small_default_limit() {
    let id = Uuid::nil();
    let body = serde_json::to_vec(&serde_json::json!({ "name": "x".repeat(3 * 1024 * 1024) }));
    let body = body.unwrap();
    for path in [
        "/api/auth/login".to_string(),
        format!("/api/projects/{id}/folders"),
        format!("/api/projects/{id}/documents/text"),
    ] {
        let (status, message) = post(&path, "application/json", body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
        assert!(
            message.contains("length limit exceeded"),
            "{path} {message}"
        );
    }
}

#[test]
fn the_proxy_and_the_server_share_one_upload_limit() {
    let nginx = include_str!("../../frontend/nginx.conf");
    assert!(nginx.contains(&format!("client_max_body_size {MAX_UPLOAD_MB}m;")));
    assert!(nginx.contains(&format!("File is too large (max {MAX_UPLOAD_MB} MB)")));
}

#[test]
fn the_committed_contract_matches_the_code() {
    let committed = include_str!("../openapi.json");
    let current = router::contract().to_pretty_json().unwrap();
    assert_eq!(
        committed.trim_end(),
        current,
        "openapi.json is stale, run `pnpm openapi`"
    );
}

#[test]
fn operation_ids_are_unique() {
    let contract = serde_json::to_value(router::contract()).unwrap();
    let mut seen = HashSet::new();
    for operations in contract["paths"].as_object().unwrap().values() {
        for operation in operations.as_object().unwrap().values() {
            let id = operation["operationId"].as_str().unwrap().to_string();
            assert!(seen.insert(id.clone()), "duplicate operation id {id}");
        }
    }
}

#[test]
fn patch_bodies_tell_null_from_missing() {
    let cleared: UpdateTaskRequest = serde_json::from_str(r#"{"assignee_id": null}"#).unwrap();
    assert_eq!(cleared.assignee_id, Some(None));
    assert_eq!(cleared.sprint_id, None);
}

#[test]
fn path_templates_match_their_parameters() {
    let contract = serde_json::to_value(router::contract()).unwrap();
    for (path, operations) in contract["paths"].as_object().unwrap() {
        let template: HashSet<&str> = path
            .split('/')
            .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
            .collect();
        for (method, operation) in operations.as_object().unwrap() {
            let declared: HashSet<&str> = operation["parameters"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|parameter| parameter["in"] == "path")
                .map(|parameter| parameter["name"].as_str().unwrap())
                .collect();
            assert_eq!(template, declared, "{method} {path}");
        }
    }
}

#[test]
fn annotations_are_derived_from_signatures() {
    let query = regex::Regex::new(r"Query<(\w+)>").unwrap();
    let routes = concat!(env!("CARGO_MANIFEST_DIR"), "/src/http/routes");
    for entry in std::fs::read_dir(routes).unwrap() {
        let path = entry.unwrap().path();
        let source = std::fs::read_to_string(&path).unwrap();
        for overridden in ["request_body", "responses("] {
            assert!(
                !source.contains(overridden),
                "{path:?} overrides {overridden}"
            );
        }
        for capture in query.captures_iter(&source) {
            let expected = format!("params({})", &capture[1]);
            assert!(source.contains(&expected), "{path:?} misses {expected}");
        }
    }
}

#[test]
fn vocabularies_agree_everywhere() {
    let contract = serde_json::to_value(router::contract()).unwrap();
    macro_rules! check {
        ($($vocabulary:ident),+) => {$(
            let names: Vec<String> = $vocabulary::ALL
                .iter()
                .map(|value| {
                    let json = serde_json::to_value(value).unwrap();
                    assert_eq!(json, value.as_str());
                    value.as_str().to_string()
                })
                .collect();
            let documented = &contract["components"]["schemas"][stringify!($vocabulary)]["enum"];
            assert_eq!(documented, &serde_json::json!(names));
        )+};
    }
    check!(
        DiscordTargetKind,
        DocumentKind,
        MemberRole,
        MockupKind,
        RepoKind,
        RoadmapStatus,
        SprintStatus,
        TaskPriority
    );
}

struct AlertSettingsFixture {
    project: Uuid,
    owner: Uuid,
    member: Uuid,
    days: Arc<std::sync::Mutex<i32>>,
}

#[async_trait::async_trait]
impl project_manager::services::notifications::settings::AlertSettingsRepository
    for AlertSettingsFixture
{
    async fn member_role(
        &self,
        project_id: Uuid,
        user_id: Uuid,
    ) -> project_manager::error::AppResult<Option<MemberRole>> {
        Ok(match (project_id == self.project, user_id) {
            (true, id) if id == self.owner => Some(MemberRole::Owner),
            (true, id) if id == self.member => Some(MemberRole::Member),
            _ => None,
        })
    }

    async fn stalled_task_days(&self, project_id: Uuid) -> project_manager::error::AppResult<i32> {
        assert_eq!(project_id, self.project);
        Ok(*self.days.lock().unwrap())
    }

    async fn set_stalled_task_days(
        &self,
        project_id: Uuid,
        days: i32,
    ) -> project_manager::error::AppResult<()> {
        assert_eq!(project_id, self.project);
        *self.days.lock().unwrap() = days;
        Ok(())
    }
}

#[tokio::test]
async fn alert_settings_route_enforces_membership_and_validates_before_saving() {
    let (project, owner, member, outsider) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let mut state = offline_state();
    state.alert_settings = AlertSettings::new(AlertSettingsFixture {
        project,
        owner,
        member,
        days: Arc::new(std::sync::Mutex::new(4)),
    });
    let app = router::app().with_state(state);
    let request = |user, days: Option<i32>| {
        let app = app.clone();
        async move {
            let token = auth::create_token(user, "test").unwrap();
            let request = Request::builder()
                .uri(format!("/api/projects/{project}/stalled-task-alerts"))
                .method(if days.is_some() { "PUT" } else { "GET" })
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(days.map_or_else(Body::empty, |value| {
                    Body::from(serde_json::json!({ "days_in_column": value }).to_string())
                }))
                .unwrap();
            let response = app.oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            )
        }
    };

    assert_eq!(request(outsider, None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(member, Some(9)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(owner, Some(31)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(
        request(member, None).await,
        (StatusCode::OK, serde_json::json!({ "days_in_column": 4 }))
    );
    assert_eq!(
        request(owner, Some(0)).await,
        (StatusCode::OK, serde_json::json!({ "days_in_column": 0 }))
    );
    assert_eq!(
        request(member, None).await,
        (StatusCode::OK, serde_json::json!({ "days_in_column": 0 }))
    );
}
