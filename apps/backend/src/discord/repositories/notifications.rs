use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    models::{SprintEndingEvent, StalledTaskEvent},
    services::notifications::discord::{
        DiscordNotificationRepository, DiscordSprintReminder, DiscordStalledTask,
    },
    vocabulary::DiscordTargetKind,
};

#[derive(Clone)]
pub struct PgDiscordNotificationRepository {
    db: PgPool,
}

impl PgDiscordNotificationRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

#[derive(FromRow)]
struct SprintReminderRow {
    #[sqlx(flatten)]
    event: SprintEndingEvent,
    destination_id: Uuid,
    target_kind: DiscordTargetKind,
    channel_id: Option<String>,
    user_id: Option<String>,
}

#[derive(FromRow)]
struct StalledTaskRow {
    #[sqlx(flatten)]
    event: StalledTaskEvent,
    destination_id: Uuid,
    target_kind: DiscordTargetKind,
    channel_id: Option<String>,
    user_id: Option<String>,
}

impl DiscordNotificationRepository for PgDiscordNotificationRepository {
    async fn discord_sprint_reminders(&self) -> anyhow::Result<Vec<DiscordSprintReminder>> {
        let rows: Vec<SprintReminderRow> = sqlx::query_as(
            "SELECT s.id AS sprint_id, s.name AS sprint_name, s.ends_on, p.id AS project_id,
                    p.name AS project_name, d.id AS destination_id, d.kind AS target_kind,
                    d.channel_id, d.user_id
             FROM sprints s
             JOIN projects p ON p.id = s.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_discord_destinations d ON d.project_id = p.id
             WHERE s.status = 'active'
               AND s.ends_on IS NOT NULL
               AND s.ends_on = CURRENT_DATE + 1
               AND i.discord_enabled",
        )
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| DiscordSprintReminder {
                event: row.event,
                destination_id: row.destination_id,
                target_kind: row.target_kind,
                channel_id: row.channel_id,
                user_id: row.user_id,
            })
            .collect())
    }

    async fn discord_stalled_tasks(&self) -> anyhow::Result<Vec<DiscordStalledTask>> {
        let rows: Vec<StalledTaskRow> = sqlx::query_as(
            "SELECT t.id AS task_id, t.task_number, t.title, c.name AS column_name,
                    t.column_entered_at, p.id AS project_id, p.name AS project_name,
                    p.stalled_task_days, a.name AS assignee_name,
                    d.id AS destination_id, d.kind AS target_kind, d.channel_id, d.user_id
             FROM tasks t
             JOIN board_columns c ON c.id = t.column_id
             JOIN projects p ON p.id = t.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_discord_destinations d ON d.project_id = p.id
             JOIN users a ON a.id = t.assignee_id
             WHERE p.stalled_task_days > 0
               AND i.discord_enabled
               AND t.assignee_id IS NOT NULL
               AND c.id <> (
                   SELECT last_column.id
                   FROM board_columns last_column
                   WHERE last_column.project_id = p.id
                   ORDER BY last_column.position DESC, last_column.created_at DESC, last_column.id DESC
                   LIMIT 1
               )
               AND t.column_entered_at <= NOW() - make_interval(days => p.stalled_task_days)",
        )
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| DiscordStalledTask {
                event: row.event,
                destination_id: row.destination_id,
                target_kind: row.target_kind,
                channel_id: row.channel_id,
                user_id: row.user_id,
            })
            .collect())
    }

    async fn claim(&self, kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
        let inserted = sqlx::query(
            "INSERT INTO email_dispatches (kind, dedupe_key) VALUES ($1, $2)
             ON CONFLICT (dedupe_key) DO NOTHING",
        )
        .bind(kind)
        .bind(dedupe_key)
        .execute(&self.db)
        .await?
        .rows_affected();
        Ok(inserted > 0)
    }
}
