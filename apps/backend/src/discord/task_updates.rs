use crate::http::services::{
    notifications::task_url,
    watchers::{TaskUpdate, TaskUpdateChannel},
};

use super::client::{DiscordBot, DiscordEmbed};

const TASK_UPDATE_COLOR: u32 = 0x3D_DC97;

pub struct DiscordTaskUpdates {
    bot: DiscordBot,
    frontend_origin: String,
}

impl DiscordTaskUpdates {
    pub fn new(bot: DiscordBot, frontend_origin: String) -> Self {
        Self {
            bot,
            frontend_origin,
        }
    }
}

pub fn embed(update: &TaskUpdate, frontend_origin: &str) -> DiscordEmbed {
    DiscordEmbed::new(
        &format!("TASK-{} · {}", update.task_number, update.task_title),
        task_url(frontend_origin, update.project_id, update.task_id),
        TASK_UPDATE_COLOR,
    )
    .field("Project", &update.project_name)
    .field("Changes", &update.changes.join("\n"))
}

#[async_trait::async_trait]
impl TaskUpdateChannel for DiscordTaskUpdates {
    async fn deliver(&self, update: &TaskUpdate) -> anyhow::Result<()> {
        let Some(discord_id) = &update.discord_id else {
            return Ok(());
        };
        let channel = self.bot.open_dm(discord_id).await?;
        self.bot
            .send_embed(&channel, &embed(update, &self.frontend_origin))
            .await?;
        Ok(())
    }
}
