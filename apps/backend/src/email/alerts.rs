//! Sprint reminders and stalled-task alerts, emailed to verified project members.

use sea_orm::{DatabaseConnection, DbBackend, FromQueryResult, Statement};
use uuid::Uuid;

use super::{
    client::{EmailClient, OutboundEmail},
    templates::{SprintEnding, StalledTaskEmail},
};
use crate::http::{
    models::{SprintEndingEvent, StalledTaskEvent},
    services::notifications::{
        board_url, claim, due_events_sql, stalled_task_age, POLL_INTERVAL, SPRINTS_ENDING_TOMORROW,
        STALLED_TASKS,
    },
};

/// A sprint ending tomorrow, paired with one verified member to remind.
#[derive(Debug, FromQueryResult)]
pub struct EmailSprintReminder {
    #[sea_orm(nested)]
    pub event: SprintEndingEvent,
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
}

/// A stalled task, paired with one verified member (other than its assignee) to alert.
#[derive(Debug, FromQueryResult)]
pub struct EmailStalledTask {
    #[sea_orm(nested)]
    pub event: StalledTaskEvent,
    pub recipient_id: Uuid,
    pub recipient_email: String,
    pub recipient_name: String,
}

pub async fn sprint_reminders(db: &DatabaseConnection) -> anyhow::Result<Vec<EmailSprintReminder>> {
    let sql = due_events_sql(
        SPRINTS_ENDING_TOMORROW,
        "u.id AS user_id, u.email, u.name",
        "JOIN project_members m ON m.project_id = p.id JOIN users u ON u.id = m.user_id",
        "email_enabled AND u.email_verified_at IS NOT NULL",
    );
    Ok(
        EmailSprintReminder::find_by_statement(Statement::from_string(DbBackend::Postgres, sql))
            .all(db)
            .await?,
    )
}

pub async fn stalled_tasks(db: &DatabaseConnection) -> anyhow::Result<Vec<EmailStalledTask>> {
    let sql = due_events_sql(
        STALLED_TASKS,
        "u.id AS recipient_id, u.email AS recipient_email, u.name AS recipient_name",
        "JOIN project_members m ON m.project_id = p.id JOIN users u ON u.id = m.user_id",
        "email_enabled AND t.assignee_id <> u.id AND u.email_verified_at IS NOT NULL",
    );
    Ok(
        EmailStalledTask::find_by_statement(Statement::from_string(DbBackend::Postgres, sql))
            .all(db)
            .await?,
    )
}

pub struct EmailChannel {
    email: EmailClient,
    frontend_origin: String,
}

impl EmailChannel {
    pub fn new(email: EmailClient, frontend_origin: String) -> Self {
        Self {
            email,
            frontend_origin,
        }
    }

    pub async fn dispatch_sprint_reminders(&self, db: &DatabaseConnection) -> anyhow::Result<()> {
        let rows = sprint_reminders(db).await?;

        for row in rows {
            let EmailSprintReminder {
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

    pub async fn dispatch_stalled_tasks(&self, db: &DatabaseConnection) -> anyhow::Result<()> {
        let rows = stalled_tasks(db).await?;

        for row in rows {
            let EmailStalledTask {
                event,
                recipient_id,
                recipient_email,
                recipient_name,
            } = row;
            let entered_day = event.column_entered_at.date_naive();
            let dedupe_key = format!(
                "email:stalled_task:{}:{}:{}:{}",
                event.task_id, entered_day, event.stalled_task_days, recipient_id
            );
            if !claim(db, "stalled_task", &dedupe_key).await? {
                continue;
            }

            let age_days = stalled_task_age(&event);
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

/// Sends due email reminders and alerts every [`POLL_INTERVAL`].
pub fn spawn(db: DatabaseConnection, email: EmailChannel) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) = email.dispatch_sprint_reminders(&db).await {
                tracing::error!("email sprint reminders failed: {error:#}");
            }
            if let Err(error) = email.dispatch_stalled_tasks(&db).await {
                tracing::error!("email stalled task alerts failed: {error:#}");
            }
        }
    });
}
