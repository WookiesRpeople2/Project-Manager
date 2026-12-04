//! Every repository in `common::repositories`, run against the migrated schema.
//! Needs Postgres: `DATABASE_URL=… cargo test --workspace -- --ignored`.

use chrono::{Duration, SubsecRound, Utc};
use common::{
    models::{CreateTaskRequest, UpdateTaskRequest},
    platform::migrations,
    repositories::{
        AuthorizationCode, CleanupCutoffs, CodeClaim, FeatureRepository, Grant, NewSprint,
        OAuthClient, OAuthRepository, PgNotificationRepository, PgOAuthRepository,
        PgTaskRepository, ProjectRepository, SprintRepository, TaskRepository,
    },
    vocabulary::{MemberRole, TaskPriority},
};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use uuid::Uuid;

static MIGRATED: OnceCell<()> = OnceCell::const_new();

async fn db() -> PgPool {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = PgPool::connect(&url).await.unwrap();
    // Tests run in parallel; the first one migrates the fresh database.
    MIGRATED
        .get_or_init(|| async { migrations::run(&db).await.unwrap() })
        .await;
    db
}

async fn user(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, name) VALUES ($1, '', $2) RETURNING id",
    )
    .bind(format!("{}@example.com", Uuid::new_v4()))
    .bind(name)
    .fetch_one(db)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn projects_features_and_sprints_round_trip() {
    let db = db().await;
    let owner = user(&db, "Owner").await;
    let projects = ProjectRepository::new(db.clone());

    let project = projects
        .create(owner, "Board", &Uuid::new_v4().to_string())
        .await
        .unwrap();
    assert_eq!(
        projects.member_role(project.id, owner).await.unwrap(),
        Some(MemberRole::Owner)
    );
    assert_eq!(
        projects
            .member_role(project.id, Uuid::new_v4())
            .await
            .unwrap(),
        None
    );
    assert!(projects
        .member_projects(owner)
        .await
        .unwrap()
        .iter()
        .any(|listed| listed.id == project.id));
    let column = projects.insert_column(project.id, "QA").await.unwrap();
    let names: Vec<_> = projects
        .columns(project.id)
        .await
        .unwrap()
        .into_iter()
        .map(|column| column.name)
        .collect();
    assert_eq!(
        names,
        [
            "Todo",
            "In progress",
            "Reviewing",
            "Validating",
            "QA",
            "Done"
        ]
    );
    assert!(projects.insert_column(project.id, "qa").await.is_err());
    assert_eq!(column.project_id, project.id);

    let features = FeatureRepository::new(db.clone());
    let feature = features
        .insert(project.id, "Search", "Find things", "#ff0000")
        .await
        .unwrap();
    assert_eq!(features.list(project.id).await.unwrap()[0].id, feature.id);

    let sprints = SprintRepository::new(db.clone());
    let detail = sprints
        .insert(
            project.id,
            NewSprint {
                name: "Sprint 1",
                goal: "Ship",
                starts_on: None,
                ends_on: None,
                objectives: vec![(0.0, "First")],
            },
        )
        .await
        .unwrap();
    let second = sprints
        .insert_objective(detail.sprint.id, "Second")
        .await
        .unwrap();
    assert_eq!(second.position, 1.0);
    let listed = sprints.list(project.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    let titles: Vec<_> = sprints
        .detail(project.id, detail.sprint.id)
        .await
        .unwrap()
        .objectives
        .into_iter()
        .map(|objective| objective.title)
        .collect();
    assert_eq!(titles, ["First", "Second"]);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn tasks_are_created_found_changed_and_deleted() {
    let db = db().await;
    let owner = user(&db, "Owner").await;
    let project = ProjectRepository::new(db.clone())
        .create(owner, "Tasks board", &Uuid::new_v4().to_string())
        .await
        .unwrap();
    let tasks = PgTaskRepository::new(db.clone());
    let columns = tasks.columns(project.id, "".into()).await.unwrap();
    let (todo, done) = (columns[0].0, columns[4].0);

    let task = tasks
        .create(
            project.id,
            CreateTaskRequest {
                title: "Write tests".into(),
                column_id: todo,
                description: None,
                priority: Some(TaskPriority::High),
                feature_ids: None,
                assignee_id: Some(owner),
                sprint_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        tasks.fetch_task(project.id, task.id).await.unwrap().title,
        "Write tests"
    );
    assert_eq!(
        tasks.task_id(project.id, task.task_number).await.unwrap(),
        task.id
    );
    assert_eq!(
        tasks.tasks(project.id, "write".into()).await.unwrap(),
        [(task.task_number, "Write tests".to_string())]
    );
    assert_eq!(
        tasks.projects(owner, "tasks".into()).await.unwrap(),
        [(project.id, "Tasks board".to_string())]
    );
    assert_eq!(
        tasks.columns_named(project.id, "done").await.unwrap(),
        [(done, false)]
    );
    assert_eq!(
        tasks
            .columns_named(project.id, &done.to_string())
            .await
            .unwrap(),
        [(done, false)]
    );
    assert_eq!(tasks.active_sprint(project.id).await.unwrap(), None);
    assert!(tasks.linked_user("no-such-discord-user").await.is_err());

    let updated = tasks
        .update(
            project.id,
            task.id,
            UpdateTaskRequest {
                title: Some("Write more tests".into()),
                description: None,
                priority: None,
                spec: None,
                column_id: None,
                feature_ids: None,
                assignee_id: Some(None),
                sprint_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.title, "Write more tests");
    assert_eq!(updated.assignee_id, None);
    let moved = tasks
        .move_to_column(project.id, task.id, done, None)
        .await
        .unwrap();
    assert_eq!(moved.column_id, done);

    tasks.delete(project.id, task.id).await.unwrap();
    assert!(tasks.fetch_task(project.id, task.id).await.is_err());
    assert!(tasks.delete(project.id, task.id).await.is_err());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn oauth_clients_codes_and_grants_round_trip() {
    let db = db().await;
    let owner = user(&db, "Owner").await;
    let oauth = PgOAuthRepository::new(db.clone());
    // Postgres keeps microseconds.
    let now = Utc::now().trunc_subsecs(6);
    let client = OAuthClient {
        id: Uuid::new_v4().to_string(),
        name: "Claude".into(),
        redirect_uris: vec!["https://claude.ai/callback".into()],
        auth_method: "none".into(),
        secret_hash: None,
        created_at: now,
    };
    oauth.insert_client(&client).await.unwrap();
    oauth.ensure_metadata_client(&client).await.unwrap();
    assert_eq!(
        oauth.client(&client.id).await.unwrap(),
        Some(client.clone())
    );

    let code = AuthorizationCode {
        code_hash: Uuid::new_v4().to_string(),
        client_id: client.id.clone(),
        user_id: owner,
        redirect_uri: client.redirect_uris[0].clone(),
        code_challenge: "challenge".into(),
        scope: "mcp".into(),
        resource: "https://pm.example.com/api/mcp".into(),
        expires_at: now + Duration::minutes(5),
    };
    oauth.insert_code(&code).await.unwrap();
    let grant_id = Uuid::new_v4();
    let CodeClaim::Claimed(claimed) = oauth.claim_code(&code.code_hash, grant_id).await.unwrap()
    else {
        panic!("the first redemption claims the code");
    };
    assert_eq!(claimed.user_id, owner);
    assert!(matches!(
        oauth.claim_code(&code.code_hash, grant_id).await.unwrap(),
        CodeClaim::Reused
    ));
    assert!(matches!(
        oauth.claim_code("unknown", grant_id).await.unwrap(),
        CodeClaim::Unknown
    ));

    let mut grant = Grant {
        id: grant_id,
        client_id: client.id.clone(),
        user_id: owner,
        scope: code.scope.clone(),
        resource: code.resource.clone(),
        access_token_hash: Uuid::new_v4().to_string(),
        access_expires_at: now + Duration::hours(1),
        refresh_token_hash: Uuid::new_v4().to_string(),
        refresh_expires_at: now + Duration::days(30),
        previous_refresh_token_hash: None,
        created_at: now,
        refreshed_at: None,
    };
    assert!(oauth.insert_grant(&grant, &code.code_hash).await.unwrap());
    let stored = oauth
        .grant_by_access_token(&grant.access_token_hash)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.id, grant.id);

    let previous = grant.refresh_token_hash.clone();
    grant.previous_refresh_token_hash = Some(previous.clone());
    grant.refresh_token_hash = Uuid::new_v4().to_string();
    grant.refreshed_at = Some(now);
    assert!(oauth.rotate_grant(&previous, &grant).await.unwrap());
    assert!(!oauth.rotate_grant(&previous, &grant).await.unwrap());
    assert!(oauth
        .grant_by_refresh_token(&grant.refresh_token_hash)
        .await
        .unwrap()
        .is_some());

    let apps = oauth.connected_apps(owner, now).await.unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].client_name, "Claude");
    assert_eq!(apps[0].last_refreshed_at, Some(now));

    assert!(oauth.revoke_code(&code.code_hash).await.unwrap());
    assert!(!oauth.delete_user_grant(owner, grant.id).await.unwrap());
    assert!(!oauth
        .delete_grant_by_previous_refresh_token(&previous)
        .await
        .unwrap());
    assert!(!oauth
        .delete_client_grant_by_token(&client.id, &grant.access_token_hash)
        .await
        .unwrap());
    oauth
        .delete_stale(CleanupCutoffs {
            grants_expired_before: now,
            codes_expired_before: now + Duration::hours(1),
            clients_registered_before: now - Duration::days(1),
        })
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn email_notification_queries_run_and_claims_happen_once() {
    let db = db().await;
    let notifications = PgNotificationRepository::new(db);
    notifications.email_sprint_reminders().await.unwrap();
    notifications.email_stalled_tasks().await.unwrap();
    let key = format!("test:{}", Uuid::new_v4());
    assert!(notifications.claim("test", &key).await.unwrap());
    assert!(!notifications.claim("test", &key).await.unwrap());
}
