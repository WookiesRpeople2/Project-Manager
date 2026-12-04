use std::future::Future;
use uuid::Uuid;

use crate::{
    repositories::notifications::{PgNotificationRepository, SprintEndingEvent, StalledTaskEvent},
    vocabulary::DiscordTargetKind,
};

#[derive(Debug, sqlx::FromRow)]
pub struct DiscordSprintReminder {
    #[sqlx(flatten)]
    pub event: SprintEndingEvent,
    pub destination_id: Uuid,
    pub target_kind: DiscordTargetKind,
    pub channel_id: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct DiscordStalledTask {
    #[sqlx(flatten)]
    pub event: StalledTaskEvent,
    pub destination_id: Uuid,
    pub target_kind: DiscordTargetKind,
    pub channel_id: Option<String>,
    pub user_id: Option<String>,
}

pub trait DiscordNotificationRepository: Sync {
    fn discord_sprint_reminders(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<DiscordSprintReminder>>> + Send;
    fn discord_stalled_tasks(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<DiscordStalledTask>>> + Send;
    fn claim(
        &self,
        kind: &str,
        dedupe_key: &str,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}

impl DiscordNotificationRepository for PgNotificationRepository {
    async fn discord_sprint_reminders(&self) -> anyhow::Result<Vec<DiscordSprintReminder>> {
        let rows = sqlx::query_as(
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
        Ok(rows)
    }
    async fn discord_stalled_tasks(&self) -> anyhow::Result<Vec<DiscordStalledTask>> {
        let rows = sqlx::query_as(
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
        .fetch_all(&self.db).await?;
        Ok(rows)
    }
    async fn claim(&self, kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
        self.claim(kind, dedupe_key).await
    }
}
