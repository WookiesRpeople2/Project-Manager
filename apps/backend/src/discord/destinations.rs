//! Where a project's Discord alerts go: channels and DMs, stored with their Discord
//! ids encrypted, and the guilds, channels and members to choose them from.

use std::collections::HashSet;

use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use uuid::Uuid;

use super::client::{list_user_guilds, DiscordBot};
use crate::http::{
    entities::project_discord_destinations as destinations,
    error::{AppError, AppResult},
    models::{
        DiscordChannelOption, DiscordDestination, DiscordGuild, DiscordTargetUpdate,
        DiscordTargetView,
    },
    platform::secret_box::SecretBox,
    vocabulary::DiscordTargetKind,
};

const MAX_DESTINATIONS: usize = 25;

/// A Discord id, which is all digits.
pub fn snowflake(value: &str, field: &str) -> AppResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(format!(
            "{field} must be a numeric discord snowflake"
        )));
    }
    Ok(trimmed.to_string())
}

fn validate(target: &DiscordTargetUpdate) -> AppResult<()> {
    match target.kind {
        DiscordTargetKind::Channel => {
            let guild = target.guild_id.as_deref().ok_or_else(|| {
                AppError::BadRequest("guild_id required for channel target".into())
            })?;
            let channel = target.channel_id.as_deref().ok_or_else(|| {
                AppError::BadRequest("channel_id required for channel target".into())
            })?;
            snowflake(guild, "guild_id")?;
            snowflake(channel, "channel_id")?;
            Ok(())
        }
        DiscordTargetKind::Dm => {
            let user = target
                .user_id
                .as_deref()
                .ok_or_else(|| AppError::BadRequest("user_id required for dm target".into()))?;
            snowflake(user, "user_id")?;
            if let Some(guild) = target.guild_id.as_deref() {
                snowflake(guild, "guild_id")?;
            }
            Ok(())
        }
    }
}

/// A destination as the API shows it; without `secrets` its ids stay hidden.
fn view(row: destinations::Model, secrets: Option<&SecretBox>) -> AppResult<DiscordTargetView> {
    let Some(secrets) = secrets else {
        return Ok(DiscordTargetView {
            id: row.id,
            kind: row.kind,
            guild_id: None,
            channel_id: None,
            user_id: None,
            label: row.label,
        });
    };
    Ok(DiscordTargetView {
        id: row.id,
        kind: row.kind,
        guild_id: secrets.decrypt_optional(row.guild_id.as_deref())?,
        channel_id: secrets.decrypt_optional(row.channel_id.as_deref())?,
        user_id: secrets.decrypt_optional(row.user_id.as_deref())?,
        label: row.label,
    })
}

/// The project's destinations, oldest first.
pub async fn list(
    db: &impl ConnectionTrait,
    secrets: Option<&SecretBox>,
    project_id: Uuid,
) -> AppResult<Vec<DiscordTargetView>> {
    destinations::Entity::find()
        .filter(destinations::Column::ProjectId.eq(project_id))
        .order_by_asc(destinations::Column::CreatedAt)
        .order_by_asc(destinations::Column::Id)
        .all(db)
        .await?
        .into_iter()
        .map(|row| view(row, secrets))
        .collect()
}

/// Replaces all of the project's destinations with `targets`.
pub async fn replace(
    db: &DatabaseConnection,
    secrets: &SecretBox,
    project_id: Uuid,
    targets: &[DiscordTargetUpdate],
) -> AppResult<()> {
    if targets.len() > MAX_DESTINATIONS {
        return Err(AppError::BadRequest(format!(
            "at most {MAX_DESTINATIONS} Discord destinations per project"
        )));
    }
    for target in targets {
        validate(target)?;
    }

    let mut rows = Vec::with_capacity(targets.len());
    for target in targets {
        let (guild_id, channel_id, user_id) = match target.kind {
            DiscordTargetKind::Channel => (
                secrets.encrypt_optional(target.guild_id.as_deref())?,
                secrets.encrypt_optional(target.channel_id.as_deref())?,
                None,
            ),
            DiscordTargetKind::Dm => (
                secrets.encrypt_optional(target.guild_id.as_deref())?,
                None,
                secrets.encrypt_optional(target.user_id.as_deref())?,
            ),
        };
        let label = target
            .label
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        rows.push(destinations::ActiveModel {
            project_id: Set(project_id),
            kind: Set(target.kind),
            guild_id: Set(guild_id),
            channel_id: Set(channel_id),
            user_id: Set(user_id),
            label: Set(label),
            ..Default::default()
        });
    }

    let tx = db.begin().await?;
    destinations::Entity::delete_many()
        .filter(destinations::Column::ProjectId.eq(project_id))
        .exec(&tx)
        .await?;
    if !rows.is_empty() {
        destinations::Entity::insert_many(rows).exec(&tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The guilds both the user (through their OAuth token) and the bot are in.
pub async fn shared_guilds(bot: &DiscordBot, user_token: &str) -> AppResult<Vec<DiscordGuild>> {
    let user_guilds = list_user_guilds(&reqwest::Client::new(), user_token).await?;
    let bot_guilds = bot.list_bot_guilds().await?;
    let bot_ids: HashSet<_> = bot_guilds.iter().map(|(id, _)| id.as_str()).collect();
    Ok(user_guilds
        .into_iter()
        .filter(|(id, _)| bot_ids.contains(id.as_str()))
        .map(|(id, name)| DiscordGuild { id, name })
        .collect())
}

/// The guild's text channels.
pub async fn channels(bot: &DiscordBot, guild_id: &str) -> AppResult<Vec<DiscordChannelOption>> {
    snowflake(guild_id, "guild_id")?;
    Ok(bot
        .list_text_channels(guild_id)
        .await?
        .into_iter()
        .map(|(id, name)| DiscordChannelOption { id, name })
        .collect())
}

/// The guild's text channels and, when the bot may list them, its members to DM.
pub async fn choices(bot: &DiscordBot, guild_id: &str) -> AppResult<Vec<DiscordDestination>> {
    snowflake(guild_id, "guild_id")?;
    let (channels, members) = tokio::join!(
        bot.list_text_channels(guild_id),
        bot.list_guild_members(guild_id),
    );
    let channels = channels?;
    let members = match members {
        Ok(members) => members,
        Err(error) => {
            tracing::warn!(%guild_id, %error, "discord member list unavailable");
            Vec::new()
        }
    };

    let mut destinations = Vec::with_capacity(channels.len() + members.len());
    destinations.extend(channels.into_iter().map(|(id, name)| DiscordDestination {
        kind: DiscordTargetKind::Channel,
        id,
        label: format!("#{name}"),
    }));
    destinations.extend(members.into_iter().map(|(id, name)| DiscordDestination {
        kind: DiscordTargetKind::Dm,
        id,
        label: format!("@{name}"),
    }));
    Ok(destinations)
}
