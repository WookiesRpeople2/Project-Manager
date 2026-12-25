mod support;

use chrono::{Duration, Utc};
use project_manager::{
    discord::{alerts::DiscordNotificationRepository, destinations},
    http::{
        entities::{
            board_columns, project_discord_destinations, project_integrations, project_members,
            projects, sprints, tasks,
        },
        models::DiscordTargetUpdate,
        platform::secret_box::SecretBox,
        services::alert_settings::AlertSettingsRepository,
        vocabulary::{DiscordTargetKind, MemberRole, SprintStatus},
    },
};
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, Set};
use support::{call, database, user};
use uuid::Uuid;

struct Fixture {
    db: DatabaseConnection,
    owner: Uuid,
    project: Uuid,
    sprint: Uuid,
    task: Uuid,
    column: Uuid,
    last_column: Uuid,
    destination: Uuid,
}

async fn fixture() -> Fixture {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let project = projects::ActiveModel {
        name: Set("Board".into()),
        slug: Set(Uuid::new_v4().to_string()),
        stalled_task_days: Set(2),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap()
    .id;
    project_members::ActiveModel {
        project_id: Set(project),
        user_id: Set(owner),
        role: Set(MemberRole::Owner),
    }
    .insert(&db)
    .await
    .unwrap();
    project_integrations::Entity::insert(project_integrations::ActiveModel {
        project_id: Set(project),
        discord_enabled: Set(true),
        ..Default::default()
    })
    .exec_without_returning(&db)
    .await
    .unwrap();
    let destination = project_discord_destinations::ActiveModel {
        project_id: Set(project),
        kind: Set(DiscordTargetKind::Channel),
        channel_id: Set(Some("sealed-channel".into())),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap()
    .id;
    let sprint = sprints::ActiveModel {
        project_id: Set(project),
        name: Set("Sprint 1".into()),
        status: Set(SprintStatus::Active),
        ends_on: Set(Some(Utc::now().date_naive() + Duration::days(1))),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap()
    .id;
    let column = |name: &str, position: f64| board_columns::ActiveModel {
        project_id: Set(project),
        name: Set(name.into()),
        position: Set(position),
        ..Default::default()
    };
    let doing = column("Doing", -2.0).insert(&db).await.unwrap().id;
    let mut shipped = column("Shipped", 1000.0);
    shipped.is_done = Set(true);
    let shipped = shipped.insert(&db).await.unwrap().id;
    let task = tasks::ActiveModel {
        project_id: Set(project),
        column_id: Set(doing),
        title: Set("Stuck".into()),
        assignee_id: Set(Some(owner)),
        column_entered_at: Set(Utc::now() - Duration::days(5)),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap()
    .id;
    Fixture {
        db,
        owner,
        project,
        sprint,
        task,
        column: doing,
        last_column: shipped,
        destination,
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn alert_settings_read_and_write_the_project_row() {
    let fixture = fixture().await;
    let settings = &fixture.db;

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
    let notifications = &fixture.db;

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

    for (column, body) in [
        (fixture.column, serde_json::json!({ "is_done": true })),
        (
            fixture.last_column,
            serde_json::json!({ "is_done": true, "position": -3 }),
        ),
    ] {
        let path = format!("/api/projects/{}/columns/{column}", fixture.project);
        let (status, _) = call(&fixture.db, fixture.owner, "PATCH", &path, body).await;
        assert_eq!(status, 200);
        let stalled = notifications.discord_stalled_tasks().await.unwrap();
        assert!(
            !stalled
                .iter()
                .any(|stalled| stalled.event.task_id == fixture.task),
            "a task in the done column, or in one after it, is never stalled"
        );
    }

    let key = format!("test:{}", Uuid::new_v4());
    assert!(notifications.claim("test", &key).await.unwrap());
    assert!(!notifications.claim("test", &key).await.unwrap());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn destinations_are_replaced_and_stored_encrypted() {
    let fixture = fixture().await;
    let secrets = SecretBox::from_key_material(&"ab".repeat(32)).unwrap();
    let target =
        |kind, guild: &str, channel: Option<&str>, user: Option<&str>| DiscordTargetUpdate {
            kind,
            guild_id: Some(guild.into()),
            channel_id: channel.map(Into::into),
            user_id: user.map(Into::into),
            label: Some("  ".into()),
        };
    destinations::replace(
        &fixture.db,
        &secrets,
        fixture.project,
        &[
            target(DiscordTargetKind::Channel, "1", Some("2"), None),
            target(DiscordTargetKind::Dm, "1", Some("ignored"), Some("3")),
        ],
    )
    .await
    .unwrap();

    let stored = project_discord_destinations::Entity::find()
        .all(&fixture.db)
        .await
        .unwrap();
    assert!(stored
        .iter()
        .filter(|row| row.project_id == fixture.project)
        .all(|row| row.channel_id.as_deref() != Some("2")));

    let listed = destinations::list(&fixture.db, Some(&secrets), fixture.project)
        .await
        .unwrap();
    assert_eq!(listed.len(), 2);
    let channel = listed
        .iter()
        .find(|target| target.kind == DiscordTargetKind::Channel)
        .unwrap();
    assert_eq!(channel.channel_id.as_deref(), Some("2"));
    let dm = listed
        .iter()
        .find(|target| target.kind == DiscordTargetKind::Dm)
        .unwrap();
    assert_eq!(dm.channel_id, None);
    assert_eq!(dm.user_id.as_deref(), Some("3"));
    assert_eq!(dm.label, None);

    let hidden = destinations::list(&fixture.db, None, fixture.project)
        .await
        .unwrap();
    assert!(hidden.iter().all(|target| target.channel_id.is_none()));

    assert!(destinations::replace(
        &fixture.db,
        &secrets,
        fixture.project,
        &[target(DiscordTargetKind::Channel, "x", Some("2"), None)],
    )
    .await
    .is_err());
    destinations::replace(&fixture.db, &secrets, fixture.project, &[])
        .await
        .unwrap();
    assert!(destinations::list(&fixture.db, None, fixture.project)
        .await
        .unwrap()
        .is_empty());
}
