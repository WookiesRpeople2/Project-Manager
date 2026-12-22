use crate::http::services::{
    notifications::task_url,
    watchers::{TaskUpdate, TaskUpdateChannel},
};

use super::{
    client::{EmailClient, OutboundEmail},
    templates::TaskUpdateEmail,
};

pub struct EmailTaskUpdates {
    email: EmailClient,
    frontend_origin: String,
}

impl EmailTaskUpdates {
    pub fn new(email: EmailClient, frontend_origin: String) -> Self {
        Self {
            email,
            frontend_origin,
        }
    }
}

pub fn render(update: &TaskUpdate, frontend_origin: &str) -> anyhow::Result<(String, String)> {
    Ok(TaskUpdateEmail {
        recipient: &update.recipient_name,
        task_number: update.task_number,
        title: &update.task_title,
        changes: &update.changes,
        project: &update.project_name,
        task_url: &task_url(frontend_origin, update.project_id, update.task_id),
    }
    .render()?)
}

#[async_trait::async_trait]
impl TaskUpdateChannel for EmailTaskUpdates {
    async fn deliver(&self, update: &TaskUpdate) -> anyhow::Result<()> {
        let Some(to) = update.email.clone() else {
            return Ok(());
        };
        let (html, text) = render(update, &self.frontend_origin)?;
        self.email
            .send(&OutboundEmail {
                to,
                subject: format!("TASK-{} {}", update.task_number, update.task_title),
                html,
                text,
                idempotency_key: None,
            })
            .await?;
        Ok(())
    }
}
