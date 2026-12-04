//! The repositories the entry points declare with `common::repository!`, run against
//! the real schema. Needs Postgres: `DATABASE_URL=… cargo test -- --ignored`.

use common::{
    platform::migrations,
    services::notifications::{
        discord::DiscordNotificationRepository, settings::AlertSettingsRepository,
    },
    vocabulary::{DiscordTargetKind, MemberRole},
};
use project_manager::{
    discord::repositories::notifications::PgDiscordNotificationRepository,
    http::repositories::alert_settings::PgAlertSettingsRepository,
};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use uuid::Uuid;

static MIGRATED: OnceCell<()> = OnceCell::const_new();

struct Fixture {
    db: PgPool,
    owner: Uuid,
    project: Uuid,
    sprint: Uuid,
    task: Uuid,
    destination: Uuid,
}

async fn fixture() -> Fixture {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = PgPool::connect(&url).await.unwrap();
    // Tests run in parallel; the first one migrates the fresh database.
    MIGRATED
        .get_or_init(|| async { migrations::run(&db).await.unwrap() })
        .await;
    let owner: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, name) VALUES ($1, '', 'Owner') RETURNING id",
    )
    .bind(format!("{}@example.com", Uuid::new_v4()))
    .fetch_one(&db)
    .await
    .unwrap();
    let project: Uuid = sqlx::query_scalar(
        "INSERT INTO projects (name, slug, stalled_task_days) VALUES ('Board', $1, 2) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .fetch_one(&db)
    .await
    .unwrap();
    for (sql, value) in [
        (
            "INSERT INTO project_members (project_id, user_id, role) VALUES ($1, $2, 'owner')",
            Some(owner),
        ),
        (
            "INSERT INTO project_integrations (project_id, discord_enabled) VALUES ($1, TRUE)
             ON CONFLICT (project_id) DO UPDATE SET discord_enabled = TRUE",
            None,
        ),
    ] {
        sqlx::query(sql)
            .bind(project)
            .bind(value)
            .execute(&db)
            .await
            .unwrap();
    }
    let destination: Uuid = sqlx::query_scalar(
        "INSERT INTO project_discord_destinations (project_id, kind, channel_id)
         VALUES ($1, 'channel', 'sealed-channel') RETURNING id",
    )
    .bind(project)
    .fetch_one(&db)
    .await
    .unwrap();
    let sprint: Uuid = sqlx::query_scalar(
        "INSERT INTO sprints (project_id, name, status, ends_on)
         VALUES ($1, 'Sprint 1', 'active', CURRENT_DATE + 1) RETURNING id",
    )
    .bind(project)
    .fetch_one(&db)
    .await
    .unwrap();
    let doing: Uuid = sqlx::query_scalar(
        "INSERT INTO board_columns (project_id, name, position) VALUES ($1, 'Doing', -2) RETURNING id",
    )
    .bind(project)
    .fetch_one(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO board_columns (project_id, name, position) VALUES ($1, 'Shipped', 1000)",
    )
    .bind(project)
    .execute(&db)
    .await
    .unwrap();
    let task: Uuid = sqlx::query_scalar(
        "INSERT INTO tasks (project_id, column_id, title, assignee_id, column_entered_at)
         VALUES ($1, $2, 'Stuck', $3, NOW() - INTERVAL '5 days') RETURNING id",
    )
    .bind(project)
    .bind(doing)
    .bind(owner)
    .fetch_one(&db)
    .await
    .unwrap();
    Fixture {
        db,
        owner,
        project,
        sprint,
        task,
        destination,
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn alert_settings_read_and_write_the_project_row() {
    let fixture = fixture().await;
    let settings = PgAlertSettingsRepository::new(fixture.db.clone());

    assert_eq!(
        settings
            .member_role(fixture.project, fixture.owner)
            .await
            .unwrap(),
        Some(MemberRole::Owner)
    );
    assert_eq!(
        settings
            .member_role(fixture.project, Uuid::new_v4())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        settings.stalled_task_days(fixture.project).await.unwrap(),
        2
    );
    settings
        .set_stalled_task_days(fixture.project, 7)
        .await
        .unwrap();
    assert_eq!(
        settings.stalled_task_days(fixture.project).await.unwrap(),
        7
    );
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn discord_notifications_find_due_alerts_and_claim_them_once() {
    let fixture = fixture().await;
    let notifications = PgDiscordNotificationRepository::new(fixture.db.clone());

    let reminders = notifications.discord_sprint_reminders().await.unwrap();
    let reminder = reminders
        .iter()
        .find(|reminder| reminder.event.sprint_id == fixture.sprint)
        .expect("the sprint ending tomorrow is due");
    assert_eq!(reminder.destination_id, fixture.destination);
    assert_eq!(reminder.target_kind, DiscordTargetKind::Channel);
    assert_eq!(reminder.channel_id.as_deref(), Some("sealed-channel"));
    assert_eq!(reminder.event.project_name, "Board");

    let stalled = notifications.discord_stalled_tasks().await.unwrap();
    let task = stalled
        .iter()
        .find(|stalled| stalled.event.task_id == fixture.task)
        .expect("the task idle for five days is stalled");
    assert_eq!(task.event.column_name, "Doing");
    assert_eq!(task.event.assignee_name, "Owner");
    assert_eq!(task.destination_id, fixture.destination);

    let key = format!("test:{}", Uuid::new_v4());
    assert!(notifications.claim("test", &key).await.unwrap());
    assert!(!notifications.claim("test", &key).await.unwrap());
}
