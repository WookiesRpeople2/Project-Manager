use crate::http::services::{
    notifications::task_url,
    watchers::{TaskUpdate, TaskUpdateChannel},
};

use super::client::{DiscordBot, DiscordMessage};

/// Discord refuses longer messages.
const MAX_CONTENT: usize = 2_000;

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

pub fn message(update: &TaskUpdate, frontend_origin: &str) -> String {
    let url = task_url(frontend_origin, update.project_id, update.task_id);
    let text = format!(
        "**TASK-{}** ({}) in **{}**\n- {}",
        update.task_number,
        update.task_title,
        update.project_name,
        update.changes.join("\n- ")
    );
    // Discord counts UTF-16 units, so the link is kept by cutting the text first.
    let mut room = MAX_CONTENT.saturating_sub(url.len() + 2);
    let kept: String = text
        .chars()
        .take_while(|character| {
            let fits = character.len_utf16() <= room;
            room = room.saturating_sub(character.len_utf16());
            fits
        })
        .collect();
    format!("{kept}\n{url}")
}

#[async_trait::async_trait]
impl TaskUpdateChannel for DiscordTaskUpdates {
    async fn deliver(&self, update: &TaskUpdate) -> anyhow::Result<()> {
        let Some(discord_id) = &update.discord_id else {
            return Ok(());
        };
        let channel = self.bot.open_dm(discord_id).await?;
        let content = message(update, &self.frontend_origin);
        self.bot
            .send_message(&channel, &DiscordMessage { content })
            .await?;
        Ok(())
    }
}
