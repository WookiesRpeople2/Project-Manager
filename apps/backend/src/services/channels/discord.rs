use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    services::{
        channels::{board_url, claim, SprintEndingEvent, StalledTaskEvent},
        discord::{DiscordBot, DiscordMessage},
        secret_box::SecretBox,
    },
    vocabulary::DiscordTargetKind,
};

pub struct DiscordChannel {
    bot: DiscordBot,
    secrets: SecretBox,
    frontend_origin: String,
}

#[derive(Debug, sqlx::FromRow)]
struct SprintReminder {
    #[sqlx(flatten)]
    event: SprintEndingEvent,
    destination_id: Uuid,
    target_kind: DiscordTargetKind,
    channel_id: Option<String>,
    user_id: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct StalledTask {
    #[sqlx(flatten)]
    event: StalledTaskEvent,
    destination_id: Uuid,
    target_kind: DiscordTargetKind,
    channel_id: Option<String>,
    user_id: Option<String>,
}

impl DiscordChannel {
    pub fn new(bot: DiscordBot, secrets: SecretBox, frontend_origin: String) -> Self {
        Self {
            bot,
            secrets,
            frontend_origin,
        }
    }

    fn decrypt_id(&self, value: Option<&str>) -> Option<String> {
        match self.secrets.decrypt_optional(value) {
            Ok(id) => id,
            Err(error) => {
                tracing::error!("discord destination decrypt failed: {error}");
                None
            }
        }
    }

    async fn resolve_channel_id(
        &self,
        kind: DiscordTargetKind,
        channel_id: Option<&str>,
        user_id: Option<&str>,
    ) -> Option<String> {
        match kind {
            DiscordTargetKind::Channel => self.decrypt_id(channel_id),
            DiscordTargetKind::Dm => {
                let user_id = self.decrypt_id(user_id)?;
                match self.bot.open_dm(&user_id).await {
                    Ok(id) => Some(id),
                    Err(error) => {
                        tracing::error!("discord open dm failed: {error}");
                        None
                    }
                }
            }
        }
    }

    async fn send(&self, channel_id: &str, content: String) {
        if let Err(error) = self
            .bot
            .send_message(channel_id, &DiscordMessage { content })
            .await
        {
            tracing::error!("discord send failed: {error}");
        }
    }

    pub async fn dispatch_sprint_reminders(&self, db: &PgPool) -> anyhow::Result<()> {
        let rows: Vec<SprintReminder> = sqlx::query_as(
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
        .fetch_all(db)
        .await?;

        for row in rows {
            let SprintReminder {
                event,
                destination_id,
                target_kind,
                channel_id,
                user_id,
            } = row;
            let Some(destination) = self
                .resolve_channel_id(target_kind, channel_id.as_deref(), user_id.as_deref())
                .await
            else {
                continue;
            };
            let dedupe_key = format!(
                "discord:sprint_ending:{}:{}:{}",
                event.sprint_id, event.ends_on, destination_id
            );
            if !claim(db, "sprint_ending", &dedupe_key).await? {
                continue;
            }

            let board_url = board_url(&self.frontend_origin, event.project_id);
            let content = format!(
                "**{}** in **{}** ends tomorrow ({}).\n{}",
                event.sprint_name, event.project_name, event.ends_on, board_url
            );
            self.send(&destination, content).await;
        }
        Ok(())
    }

    pub async fn dispatch_stalled_tasks(&self, db: &PgPool) -> anyhow::Result<()> {
        let rows: Vec<StalledTask> = sqlx::query_as(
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
        .fetch_all(db)
        .await?;

        for row in rows {
            let StalledTask {
                event,
                destination_id,
                target_kind,
                channel_id,
                user_id,
            } = row;
            let Some(destination) = self
                .resolve_channel_id(target_kind, channel_id.as_deref(), user_id.as_deref())
                .await
            else {
                continue;
            };
            let entered_day = event.entered_day();
            let dedupe_key = format!(
                "discord:stalled_task:{}:{}:{}:{}",
                event.task_id, entered_day, event.stalled_task_days, destination_id
            );
            if !claim(db, "stalled_task", &dedupe_key).await? {
                continue;
            }

            let age_days = event.age_days();
            let board_url = board_url(&self.frontend_origin, event.project_id);
            let content = format!(
                "**TASK-{}** ({}) has sat in **{}** for {} days.\nAssignee: {}\nProject: {}\n{}",
                event.task_number,
                event.title,
                event.column_name,
                age_days,
                event.assignee_name,
                event.project_name,
                board_url
            );
            self.send(&destination, content).await;
        }
        Ok(())
    }
}
