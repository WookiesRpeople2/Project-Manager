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
    pub(in crate::repositories) db: PgPool,
}

impl PgNotificationRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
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
