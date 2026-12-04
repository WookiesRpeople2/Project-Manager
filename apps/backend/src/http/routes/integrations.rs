use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    models::{
        DiscordChannelOption, DiscordDestination, DiscordGuild, DiscordTargetUpdate,
        DiscordTargetView, ProjectIntegrations, UpdateProjectIntegrations,
    },
    platform::{
        discord::{list_user_guilds, DiscordBot},
        secret_box::SecretBox,
    },
    vocabulary::{DiscordTargetKind, MemberRole},
};

#[derive(Debug, sqlx::FromRow)]
struct IntegrationFlags {
    email_enabled: bool,
    discord_enabled: bool,
    stalled_task_days: i32,
}

#[derive(Debug, sqlx::FromRow)]
struct DestinationRow {
    id: Uuid,
    kind: DiscordTargetKind,
    guild_id: Option<String>,
    channel_id: Option<String>,
    user_id: Option<String>,
    label: Option<String>,
}

fn snowflake(value: &str, field: &str) -> ApiResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err(
            AppError::BadRequest(format!("{field} must be a numeric discord snowflake")).into(),
        );
    }
    Ok(trimmed.to_string())
}

fn validate_target(target: &DiscordTargetUpdate) -> ApiResult<()> {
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

fn destination_view(
    row: DestinationRow,
    secrets: Option<&SecretBox>,
) -> ApiResult<DiscordTargetView> {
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

async fn ensure_integrations(state: &AppState, project_id: Uuid) -> ApiResult<IntegrationFlags> {
    sqlx::query(
        "INSERT INTO project_integrations (project_id) VALUES ($1)
         ON CONFLICT (project_id) DO NOTHING",
    )
    .bind(project_id)
    .execute(&state.db)
    .await?;

    sqlx::query_as::<_, IntegrationFlags>(
        "SELECT i.email_enabled, i.discord_enabled, p.stalled_task_days
         FROM projects p
         JOIN project_integrations i ON i.project_id = p.id
         WHERE p.id = $1",
    )
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound.into())
}

async fn load_destinations(
    state: &AppState,
    project_id: Uuid,
) -> ApiResult<Vec<DiscordTargetView>> {
    let rows = sqlx::query_as::<_, DestinationRow>(
        "SELECT id, kind, guild_id, channel_id, user_id, label
         FROM project_discord_destinations
         WHERE project_id = $1
         ORDER BY created_at, id",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    let secrets = state.integrations_secrets.as_ref();
    rows.into_iter()
        .map(|row| destination_view(row, secrets))
        .collect()
}

async fn load_integrations(state: &AppState, project_id: Uuid) -> ApiResult<ProjectIntegrations> {
    let flags = ensure_integrations(state, project_id).await?;
    let discord_targets = load_destinations(state, project_id).await?;
    Ok(ProjectIntegrations {
        email_enabled: flags.email_enabled,
        discord_enabled: flags.discord_enabled,
        discord_configured: !discord_targets.is_empty(),
        discord_targets,
        days_in_column: flags.stalled_task_days,
    })
}

async fn replace_destinations(
    state: &AppState,
    project_id: Uuid,
    targets: &[DiscordTargetUpdate],
) -> ApiResult<()> {
    if targets.len() > 25 {
        return Err(
            AppError::BadRequest("at most 25 Discord destinations per project".into()).into(),
        );
    }
    for target in targets {
        validate_target(target)?;
    }
    let secrets = state.require_integrations_secrets()?;

    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM project_discord_destinations WHERE project_id = $1")
        .bind(project_id)
        .execute(&mut *tx)
        .await?;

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
        sqlx::query(
            "INSERT INTO project_discord_destinations
                (project_id, kind, guild_id, channel_id, user_id, label)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(project_id)
        .bind(target.kind)
        .bind(guild_id)
        .bind(channel_id)
        .bind(user_id)
        .bind(
            target
                .label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/integrations",
    tag = "notifications"
)]
pub async fn get_integrations(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<ProjectIntegrations>> {
    require_member(&state, project_id, user.id).await?;
    Ok(Json(load_integrations(&state, project_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/projects/{project_id}/integrations",
    tag = "notifications"
)]
pub async fn save_integrations(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<UpdateProjectIntegrations>,
) -> ApiResult<Json<ProjectIntegrations>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    if !(0..=30).contains(&body.days_in_column) {
        return Err(AppError::BadRequest("days_in_column must be between 0 and 30".into()).into());
    }

    ensure_integrations(&state, project_id).await?;

    sqlx::query(
        "UPDATE project_integrations
         SET email_enabled = $2, discord_enabled = $3
         WHERE project_id = $1",
    )
    .bind(project_id)
    .bind(body.email_enabled)
    .bind(body.discord_enabled)
    .execute(&state.db)
    .await?;

    match &body.discord_targets {
        None => {}
        Some(None) => replace_destinations(&state, project_id, &[]).await?,
        Some(Some(targets)) => replace_destinations(&state, project_id, targets).await?,
    }

    sqlx::query("UPDATE projects SET stalled_task_days = $2 WHERE id = $1")
        .bind(project_id)
        .bind(body.days_in_column)
        .execute(&state.db)
        .await?;

    Ok(Json(load_integrations(&state, project_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/integrations/discord/guilds",
    tag = "notifications"
)]
pub async fn list_discord_guilds(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DiscordGuild>>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    let bot = require_bot(&state)?;
    let user_token = user_discord_token(&state, user.id)
        .await?
        .ok_or_else(|| AppError::BadRequest("connect Discord first".into()))?;

    let user_guilds = list_user_guilds(&reqwest::Client::new(), &user_token).await?;
    let bot_guilds = bot.list_bot_guilds().await?;
    let bot_ids: std::collections::HashSet<_> =
        bot_guilds.iter().map(|(id, _)| id.as_str()).collect();

    Ok(Json(
        user_guilds
            .into_iter()
            .filter(|(id, _)| bot_ids.contains(id.as_str()))
            .map(|(id, name)| DiscordGuild { id, name })
            .collect(),
    ))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/integrations/discord/guilds/{guild_id}/channels",
    tag = "notifications"
)]
pub async fn list_discord_channels(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, guild_id)): Path<(Uuid, String)>,
) -> ApiResult<Json<Vec<DiscordChannelOption>>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    snowflake(&guild_id, "guild_id")?;
    let bot = require_bot(&state)?;
    let channels = bot.list_text_channels(&guild_id).await?;
    Ok(Json(
        channels
            .into_iter()
            .map(|(id, name)| DiscordChannelOption { id, name })
            .collect(),
    ))
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/integrations/discord/guilds/{guild_id}/destinations",
    tag = "notifications"
)]
pub async fn list_discord_destinations(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, guild_id)): Path<(Uuid, String)>,
) -> ApiResult<Json<Vec<DiscordDestination>>> {
    if require_member(&state, project_id, user.id).await? != MemberRole::Owner {
        return Err(AppError::Forbidden.into());
    }
    snowflake(&guild_id, "guild_id")?;
    let bot = require_bot(&state)?;

    let (channels, members) = tokio::join!(
        bot.list_text_channels(&guild_id),
        bot.list_guild_members(&guild_id),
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
    Ok(Json(destinations))
}

fn require_bot(state: &AppState) -> ApiResult<&DiscordBot> {
    Ok(state.discord.as_ref().ok_or_else(|| {
        AppError::BadRequest(
            "Discord bot is not configured (set DISCORD_BOT_TOKEN / DISCORD_CLIENT_ID)".into(),
        )
    })?)
}

async fn user_discord_token(state: &AppState, user_id: Uuid) -> ApiResult<Option<String>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT discord_access_token FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
    let packed = row
        .and_then(|r| r.0)
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let Some(packed) = packed else {
        return Ok(None);
    };
    let secrets = state.require_integrations_secrets()?;
    Ok(Some(secrets.decrypt(&packed)?))
}
