use serde::{Deserialize, Serialize};

use crate::http::{
    error::{AppError, AppResult},
    platform::env,
};

const API: &str = "https://discord.com/api/v10";
const EMBED_TITLE_LIMIT: usize = 256;
const EMBED_FIELD_LIMIT: usize = 1024;
const VIEW_CHANNEL: u64 = 0x400;
const SEND_MESSAGES: u64 = 0x800;
const EMBED_LINKS: u64 = 0x4000;
pub const BOT_PERMISSIONS: u64 = VIEW_CHANNEL | SEND_MESSAGES | EMBED_LINKS;

#[derive(Clone)]
pub struct DiscordBot {
    http: reqwest::Client,
    token: String,
    pub client_id: String,
    interactions_key: Option<[u8; 32]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiscordEmbed {
    title: String,
    url: String,
    color: u32,
    fields: Vec<EmbedField>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct EmbedField {
    name: &'static str,
    value: String,
    inline: bool,
}

impl DiscordEmbed {
    pub fn new(title: &str, url: String, color: u32) -> Self {
        Self {
            title: truncate(title, EMBED_TITLE_LIMIT),
            url,
            color,
            fields: Vec::new(),
        }
    }

    pub fn field(mut self, name: &'static str, value: &str) -> Self {
        self.fields.push(EmbedField {
            name,
            value: truncate(value, EMBED_FIELD_LIMIT),
            inline: true,
        });
        self
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    text.chars().take(limit - 1).chain(['…']).collect()
}

#[derive(Serialize)]
struct MessagePayload<'a> {
    embeds: [&'a DiscordEmbed; 1],
}

#[derive(Serialize)]
struct CreateDmPayload<'a> {
    recipient_id: &'a str,
}

#[derive(Debug, Deserialize)]
struct ChannelResponse {
    id: String,
}

#[derive(Debug, Deserialize)]
struct GuildResponse {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct GuildChannelResponse {
    id: String,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: i32,
}

const GUILD_TEXT: i32 = 0;
const GUILD_ANNOUNCEMENT: i32 = 5;

fn is_alert_channel(kind: i32) -> bool {
    matches!(kind, GUILD_TEXT | GUILD_ANNOUNCEMENT)
}

impl DiscordBot {
    #[cfg(any(test, feature = "testing"))]
    pub fn with_interactions_key(key: [u8; 32]) -> Self {
        Self {
            http: reqwest::Client::new(),
            token: "test".into(),
            client_id: "test".into(),
            interactions_key: Some(key),
        }
    }

    pub fn from_env() -> Option<Self> {
        let token = env::optional("DISCORD_BOT_TOKEN")?;
        let client_id = env::optional("DISCORD_CLIENT_ID")?;
        let interactions_key = env::optional("INTEGRATIONS_ENCRYPTION_KEY").and_then(|value| {
            match hex::decode(value).ok().and_then(|key| key.try_into().ok()) {
                Some(key) => Some(key),
                None => {
                    tracing::warn!("INTEGRATIONS_ENCRYPTION_KEY must contain a 32-byte hex key");
                    None
                }
            }
        });
        Some(Self {
            http: reqwest::Client::new(),
            token,
            client_id,
            interactions_key,
        })
    }

    pub fn interactions_key(&self) -> Option<&[u8; 32]> {
        self.interactions_key.as_ref()
    }

    pub async fn register_task_commands(&self, commands: &[serde_json::Value]) -> AppResult<()> {
        self.http
            .put(format!("{API}/applications/{}/commands", self.client_id))
            .header("Authorization", format!("Bot {}", self.token))
            .timeout(std::time::Duration::from_secs(10))
            .json(commands)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| {
                AppError::Internal(format!(
                    "Discord could not register application commands: {error}"
                ))
            })?;
        Ok(())
    }

    pub async fn complete_task_command(&self, token: &str, content: &str) -> AppResult<()> {
        self.http
            .patch(format!(
                "{API}/webhooks/{}/{token}/messages/@original",
                self.client_id
            ))
            .timeout(std::time::Duration::from_secs(10))
            .json(&serde_json::json!({"content": content, "allowed_mentions":{"parse":[]}}))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| {
                AppError::Internal(format!(
                    "Discord could not send the task reply: {}",
                    error.without_url()
                ))
            })?;
        Ok(())
    }

    pub fn invite_url(&self) -> String {
        format!(
            "https://discord.com/oauth2/authorize?client_id={}&permissions={BOT_PERMISSIONS}&scope=bot%20applications.commands",
            self.client_id
        )
    }

    pub async fn send_embed(&self, channel_id: &str, embed: &DiscordEmbed) -> AppResult<()> {
        let response = self
            .http
            .post(format!("{API}/channels/{channel_id}/messages"))
            .header("Authorization", format!("Bot {}", self.token))
            .json(&MessagePayload { embeds: [embed] })
            .send()
            .await
            .map_err(|error| AppError::Internal(format!("discord send failed: {error}")))?;

        if response.status().is_success() {
            return Ok(());
        }
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        Err(AppError::Internal(format!(
            "discord rejected message ({status}): {body}"
        )))
    }

    pub async fn open_dm(&self, user_id: &str) -> AppResult<String> {
        let response = self
            .http
            .post(format!("{API}/users/@me/channels"))
            .header("Authorization", format!("Bot {}", self.token))
            .json(&CreateDmPayload {
                recipient_id: user_id,
            })
            .send()
            .await
            .map_err(|error| AppError::Internal(format!("discord open dm failed: {error}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "discord rejected dm open ({status}): {body}"
            )));
        }

        let channel: ChannelResponse = response
            .json()
            .await
            .map_err(|error| AppError::Internal(format!("discord dm response invalid: {error}")))?;
        Ok(channel.id)
    }

    pub async fn list_bot_guilds(&self) -> AppResult<Vec<(String, String)>> {
        let response = self
            .http
            .get(format!("{API}/users/@me/guilds"))
            .header("Authorization", format!("Bot {}", self.token))
            .send()
            .await
            .map_err(|error| AppError::Internal(format!("discord list guilds failed: {error}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "discord list guilds rejected ({status}): {body}"
            )));
        }

        let guilds: Vec<GuildResponse> = response.json().await.map_err(|error| {
            AppError::Internal(format!("discord guilds response invalid: {error}"))
        })?;
        Ok(guilds
            .into_iter()
            .map(|guild| (guild.id, guild.name))
            .collect())
    }

    pub async fn list_text_channels(&self, guild_id: &str) -> AppResult<Vec<(String, String)>> {
        let response = self
            .http
            .get(format!("{API}/guilds/{guild_id}/channels"))
            .header("Authorization", format!("Bot {}", self.token))
            .send()
            .await
            .map_err(|error| {
                AppError::Internal(format!("discord list channels failed: {error}"))
            })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(AppError::BadRequest(format!(
                "cannot list channels for that server ({status}): {body}"
            )));
        }

        let channels: Vec<GuildChannelResponse> = response.json().await.map_err(|error| {
            AppError::Internal(format!("discord channels response invalid: {error}"))
        })?;

        let mut channels: Vec<_> = channels
            .into_iter()
            .filter(|channel| is_alert_channel(channel.kind))
            .filter_map(|channel| {
                let name = channel.name?;
                Some((channel.id, name))
            })
            .collect();
        channels.sort_by_key(|(_, name)| name.to_lowercase());
        Ok(channels)
    }

    pub async fn list_guild_members(&self, guild_id: &str) -> AppResult<Vec<(String, String)>> {
        let mut members = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let mut url = reqwest::Url::parse(&format!("{API}/guilds/{guild_id}/members"))
                .map_err(|error| AppError::Internal(error.to_string()))?;
            url.query_pairs_mut().append_pair("limit", "1000");
            if let Some(after_id) = &after {
                url.query_pairs_mut().append_pair("after", after_id);
            }

            let response = self
                .http
                .get(url)
                .header("Authorization", format!("Bot {}", self.token))
                .send()
                .await
                .map_err(|error| {
                    AppError::Internal(format!("discord list members failed: {error}"))
                })?;

            if !response.status().is_success() {
                let status = response.status();
                let body = response.text().await.unwrap_or_default();
                return Err(AppError::BadRequest(format!(
                    "cannot list members for that server ({status}). Enable Server Members Intent for the bot. {body}"
                )));
            }

            let page: Vec<GuildMemberResponse> = response.json().await.map_err(|error| {
                AppError::Internal(format!("discord members response invalid: {error}"))
            })?;
            if page.is_empty() {
                break;
            }
            let last_id = page
                .last()
                .and_then(|member| member.user.as_ref().map(|u| u.id.clone()));
            for member in page {
                let Some(user) = member.user else {
                    continue;
                };
                if user.bot.unwrap_or(false) {
                    continue;
                }
                let name = member
                    .nick
                    .filter(|nick| !nick.is_empty())
                    .or_else(|| user.global_name.filter(|name| !name.is_empty()))
                    .unwrap_or(user.username);
                members.push((user.id, name));
            }
            match last_id {
                Some(id) if after.as_ref() != Some(&id) => after = Some(id),
                _ => break,
            }
            if members.len() >= 5000 {
                break;
            }
        }
        members.sort_by_key(|(_, name)| name.to_lowercase());
        Ok(members)
    }
}

#[derive(Debug, Deserialize)]
struct GuildMemberResponse {
    user: Option<GuildMemberUser>,
    nick: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GuildMemberUser {
    id: String,
    username: String,
    global_name: Option<String>,
    bot: Option<bool>,
}

pub async fn list_user_guilds(
    http: &reqwest::Client,
    user_access_token: &str,
) -> AppResult<Vec<(String, String)>> {
    let response = http
        .get(format!("{API}/users/@me/guilds"))
        .header("Authorization", format!("Bearer {user_access_token}"))
        .send()
        .await
        .map_err(|error| AppError::Internal(format!("discord user guilds failed: {error}")))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "discord user guilds rejected ({status}): {body}"
        )));
    }

    let guilds: Vec<GuildResponse> = response
        .json()
        .await
        .map_err(|error| AppError::Internal(format!("discord user guilds invalid: {error}")))?;
    Ok(guilds
        .into_iter()
        .map(|guild| (guild.id, guild.name))
        .collect())
}

#[cfg(test)]
#[test]
fn embed_text_stays_within_the_limits_discord_rejects_messages_over() {
    let embed = DiscordEmbed::new(&"é".repeat(300), "https://pm.example".into(), 0)
        .field("Project", &"é".repeat(2000));
    assert_eq!(embed.title.chars().count(), EMBED_TITLE_LIMIT);
    assert!(embed.title.ends_with('…'));
    assert_eq!(embed.fields[0].value.chars().count(), EMBED_FIELD_LIMIT);
    assert_eq!(truncate("short", EMBED_TITLE_LIMIT), "short");
}
