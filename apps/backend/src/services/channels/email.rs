use sqlx::PgPool;
use uuid::Uuid;

use crate::services::{
    channels::{board_url, claim, SprintEndingEvent, StalledTaskEvent},
    email::{EmailClient, OutboundEmail},
    template::{SprintEnding, StalledTaskEmail},
};

pub struct EmailChannel {
    email: EmailClient,
    frontend_origin: String,
}

#[derive(Debug, sqlx::FromRow)]
struct SprintReminder {
    #[sqlx(flatten)]
    event: SprintEndingEvent,
    user_id: Uuid,
    email: String,
    name: String,
}

#[derive(Debug, sqlx::FromRow)]
struct StalledTask {
    #[sqlx(flatten)]
    event: StalledTaskEvent,
    recipient_id: Uuid,
    recipient_email: String,
    recipient_name: String,
}

impl EmailChannel {
    pub fn new(email: EmailClient, frontend_origin: String) -> Self {
        Self {
            email,
            frontend_origin,
        }
    }

    pub async fn dispatch_sprint_reminders(&self, db: &PgPool) -> anyhow::Result<()> {
        let rows: Vec<SprintReminder> = sqlx::query_as(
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
        .fetch_all(db)
        .await?;

        for row in rows {
            let SprintReminder {
                event,
                user_id,
                email,
                name,
            } = row;
            let dedupe_key = format!(
                "email:sprint_ending:{}:{}:{}",
                event.sprint_id, event.ends_on, user_id
            );
            if !claim(db, "sprint_ending", &dedupe_key).await? {
                continue;
            }

            let board_url = board_url(&self.frontend_origin, event.project_id);
            let subject = format!("{} ends tomorrow", event.sprint_name);
            let (html, text) = match (SprintEnding {
                name: &name,
                sprint: &event.sprint_name,
                project: &event.project_name,
                ends_on: event.ends_on,
                board_url: &board_url,
            })
            .render()
            {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::error!("sprint reminder template failed: {error}");
                    continue;
                }
            };
            if let Err(error) = self
                .email
                .send(&OutboundEmail {
                    to: email,
                    subject,
                    html,
                    text,
                    idempotency_key: Some(dedupe_key),
                })
                .await
            {
                tracing::error!("sprint reminder email failed: {error}");
            }
        }
        Ok(())
    }

    pub async fn dispatch_stalled_tasks(&self, db: &PgPool) -> anyhow::Result<()> {
        let rows: Vec<StalledTask> = sqlx::query_as(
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
        .fetch_all(db)
        .await?;

        for row in rows {
            let StalledTask {
                event,
                recipient_id,
                recipient_email,
                recipient_name,
            } = row;
            let entered_day = event.entered_day();
            let dedupe_key = format!(
                "email:stalled_task:{}:{}:{}:{}",
                event.task_id, entered_day, event.stalled_task_days, recipient_id
            );
            if !claim(db, "stalled_task", &dedupe_key).await? {
                continue;
            }

            let age_days = event.age_days();
            let board_url = board_url(&self.frontend_origin, event.project_id);
            let subject = format!(
                "TASK-{} has sat in {} for {} days",
                event.task_number, event.column_name, age_days
            );
            let (html, text) = match (StalledTaskEmail {
                recipient: &recipient_name,
                task_number: event.task_number,
                title: &event.title,
                assignee: &event.assignee_name,
                column: &event.column_name,
                days: age_days,
                project: &event.project_name,
                board_url: &board_url,
            })
            .render()
            {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::error!("stalled task template failed: {error}");
                    continue;
                }
            };
            if let Err(error) = self
                .email
                .send(&OutboundEmail {
                    to: recipient_email,
                    subject,
                    html,
                    text,
                    idempotency_key: Some(dedupe_key),
                })
                .await
            {
                tracing::error!("stalled task email failed: {error}");
            }
        }
        Ok(())
    }
}
