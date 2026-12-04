use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};
use sea_orm::{sea_query::Expr, ColumnTrait, EntityTrait, QueryFilter, Set};

use crate::{
    discord::{account, client::DiscordBot, destinations},
    http::{
        entities::{project_integrations as integrations, projects},
        error::AppError,
        models::{
            DiscordChannelOption, DiscordDestination, DiscordGuild, ProjectIntegrations,
            UpdateProjectIntegrations,
        },
        vocabulary::MemberRole,
    },
};

/// The project's alert switches, created with their defaults on first use.
async fn ensure_integrations(state: &AppState, project_id: Uuid) -> ApiResult<integrations::Model> {
    integrations::Entity::insert(integrations::ActiveModel {
        project_id: Set(project_id),
        ..Default::default()
    })
    .on_conflict_do_nothing()
    .exec_without_returning(&state.db)
    .await?;
    Ok(integrations::Entity::find_by_id(project_id)
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?)
}

async fn load_integrations(state: &AppState, project_id: Uuid) -> ApiResult<ProjectIntegrations> {
    let flags = ensure_integrations(state, project_id).await?;
    let days_in_column = projects::Entity::find_by_id(project_id)
        .one(&state.db)
        .await?
        .ok_or(AppError::NotFound)?
        .stalled_task_days;
    let discord_targets =
        destinations::list(&state.db, state.integrations_secrets.as_ref(), project_id).await?;
    Ok(ProjectIntegrations {
        email_enabled: flags.email_enabled,
        discord_enabled: flags.discord_enabled,
        discord_configured: !discord_targets.is_empty(),
        discord_targets,
        days_in_column,
    })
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

    integrations::Entity::update_many()
        .set(integrations::ActiveModel {
            email_enabled: Set(body.email_enabled),
            discord_enabled: Set(body.discord_enabled),
            ..Default::default()
        })
        .filter(integrations::Column::ProjectId.eq(project_id))
        .exec(&state.db)
        .await?;

    if let Some(targets) = &body.discord_targets {
        let secrets = state.require_integrations_secrets()?;
        let targets = targets.as_deref().unwrap_or_default();
        destinations::replace(&state.db, secrets, project_id, targets).await?;
    }

    projects::Entity::update_many()
        .col_expr(
            projects::Column::StalledTaskDays,
            Expr::value(body.days_in_column),
        )
        .filter(projects::Column::Id.eq(project_id))
        .exec(&state.db)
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
    let user_token = account::user_token(&state.db, state.integrations_secrets.as_ref(), user.id)
        .await?
        .ok_or_else(|| AppError::BadRequest("connect Discord first".into()))?;
    Ok(Json(destinations::shared_guilds(bot, &user_token).await?))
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
    let bot = require_bot(&state)?;
    Ok(Json(destinations::channels(bot, &guild_id).await?))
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
    let bot = require_bot(&state)?;
    Ok(Json(destinations::choices(bot, &guild_id).await?))
}

fn require_bot(state: &AppState) -> ApiResult<&DiscordBot> {
    Ok(state.discord.as_ref().ok_or_else(|| {
        AppError::BadRequest(
            "Discord bot is not configured (set DISCORD_BOT_TOKEN / DISCORD_CLIENT_ID)".into(),
        )
    })?)
}
