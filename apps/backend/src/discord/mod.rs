pub mod account;
pub mod alerts;
pub mod client;
pub mod destinations;
mod interactions;
pub mod task_updates;
pub use interactions::{register_commands, router};

use self::alerts::DiscordDelivery;

use crate::{
    discord::client::{DiscordBot, DiscordMessage},
    http::{platform::secret_box::SecretBox, vocabulary::DiscordTargetKind},
};

pub struct DiscordChannel {
    bot: DiscordBot,
    secrets: SecretBox,
}

impl DiscordChannel {
    pub fn new(bot: DiscordBot, secrets: SecretBox) -> Self {
        Self { bot, secrets }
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
}

impl DiscordDelivery for DiscordChannel {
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
}
