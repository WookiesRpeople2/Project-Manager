use crate::{
    platform::email::{EmailClient, OutboundEmail},
    repositories::notifications::{
        EmailSprintReminder, EmailStalledTask, PgNotificationRepository,
    },
    services::template::{SprintEnding, StalledTaskEmail},
};

use super::{board_url, stalled_task_age};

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

    pub async fn dispatch_sprint_reminders(
        &self,
        repository: &PgNotificationRepository,
    ) -> anyhow::Result<()> {
        let rows = repository.email_sprint_reminders().await?;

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
            if !repository.claim("sprint_ending", &dedupe_key).await? {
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

    pub async fn dispatch_stalled_tasks(
        &self,
        repository: &PgNotificationRepository,
    ) -> anyhow::Result<()> {
        let rows = repository.email_stalled_tasks().await?;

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
            if !repository.claim("stalled_task", &dedupe_key).await? {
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
