use std::future::Future;

use crate::{
    error::AppResult,
    vocabulary::{DiscordTargetKind, MemberRole},
};
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub struct SprintEndingEvent {
    pub sprint_id: Uuid,
    pub sprint_name: String,
    pub ends_on: NaiveDate,
    pub project_id: Uuid,
    pub project_name: String,
}

#[derive(Debug, sqlx::FromRow)]
pub struct StalledTaskEvent {
    pub task_id: Uuid,
    pub task_number: i32,
    pub title: String,
    pub column_name: String,
    pub column_entered_at: DateTime<Utc>,
    pub project_id: Uuid,
    pub project_name: String,
    pub stalled_task_days: i32,
    pub assignee_name: String,
}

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

#[derive(Debug, sqlx::FromRow)]
pub struct EmailSprintReminder {
    #[sqlx(flatten)]
    pub event: SprintEndingEvent,
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EmailStalledTask {
    #[sqlx(flatten)]
    pub event: StalledTaskEvent,
    pub recipient_id: Uuid,
    pub recipient_email: String,
    pub recipient_name: String,
}

#[derive(Clone)]
pub struct PgNotificationRepository {
    db: PgPool,
}

impl PgNotificationRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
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

impl PgNotificationRepository {
    pub async fn email_sprint_reminders(&self) -> anyhow::Result<Vec<EmailSprintReminder>> {
        let rows = sqlx::query_as(
            "SELECT s.id AS sprint_id, s.name AS sprint_name, s.ends_on, p.id AS project_id,
                    p.name AS project_name, u.id AS user_id, u.email, u.name
             FROM sprints s
             JOIN projects p ON p.id = s.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN project_members m ON m.project_id = p.id
             JOIN users u ON u.id = m.user_id
             WHERE s.status = 'active'
               AND s.ends_on IS NOT NULL
               AND s.ends_on = CURRENT_DATE + 1
               AND i.email_enabled
               AND u.email_verified_at IS NOT NULL",
        )
        .fetch_all(&self.db)
        .await?;
        Ok(rows)
    }
    pub async fn email_stalled_tasks(&self) -> anyhow::Result<Vec<EmailStalledTask>> {
        let rows = sqlx::query_as(
            "SELECT t.id AS task_id, t.task_number, t.title, c.name AS column_name,
                    t.column_entered_at, p.id AS project_id, p.name AS project_name,
                    p.stalled_task_days, a.name AS assignee_name, u.id AS recipient_id,
                    u.email AS recipient_email, u.name AS recipient_name
             FROM tasks t
             JOIN board_columns c ON c.id = t.column_id
             JOIN projects p ON p.id = t.project_id
             JOIN project_integrations i ON i.project_id = p.id
             JOIN users a ON a.id = t.assignee_id
             JOIN project_members m ON m.project_id = p.id
             JOIN users u ON u.id = m.user_id
             WHERE p.stalled_task_days > 0
               AND i.email_enabled
               AND t.assignee_id IS NOT NULL
               AND t.assignee_id <> u.id
               AND c.id <> (
                   SELECT last_column.id
                   FROM board_columns last_column
                   WHERE last_column.project_id = p.id
                   ORDER BY last_column.position DESC, last_column.created_at DESC, last_column.id DESC
                   LIMIT 1
               )
               AND t.column_entered_at <= NOW() - make_interval(days => p.stalled_task_days)
               AND u.email_verified_at IS NOT NULL",
        )
        .fetch_all(&self.db).await?;
        Ok(rows)
    }
    pub async fn claim(&self, kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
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

#[async_trait::async_trait]
pub trait AlertSettingsRepository: Send + Sync {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>>;
    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32>;
    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()>;
}

#[async_trait::async_trait]
impl AlertSettingsRepository for PgNotificationRepository {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
        Ok(super::membership::member_role(&self.db, project_id, user_id).await?)
    }

    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32> {
        Ok(
            sqlx::query_scalar("SELECT stalled_task_days FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_one(&self.db)
                .await?,
        )
    }

    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()> {
        sqlx::query("UPDATE projects SET stalled_task_days = $2 WHERE id = $1")
            .bind(project_id)
            .bind(days)
            .execute(&self.db)
            .await?;
        Ok(())
    }
}
