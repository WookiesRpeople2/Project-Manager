use crate::http::ApiResult;
use axum::extract::State;
use chrono::{Duration, Utc};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::http::{
    error::AppError,
    models::{DiscordStatus, OkResponse, StartOAuthRequest, StartOAuthResponse},
};
use crate::{
    discord::account,
    http::auth::AuthUser,
    http::state::{AppState, OAuthPending},
    http::{Json, Query, Redirect},
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

fn sanitize_return_to(path: Option<&str>) -> String {
    let p = path.unwrap_or("/").trim();
    if p.starts_with('/') && !p.starts_with("//") && !p.contains('\\') {
        p.to_string()
    } else {
        "/".into()
    }
}

#[utoipa::path(get, path = "/api/auth/discord", tag = "discord")]
pub async fn discord_status(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<DiscordStatus>> {
    let linked = account::linked(&state.db, user.id).await?;
    Ok(Json(DiscordStatus {
        configured: state.discord_configured(),
        connected: linked.discord_id.is_some(),
        username: linked.username,
        bot_invite_url: state.discord.as_ref().map(|bot| bot.invite_url()),
    }))
}

#[utoipa::path(post, path = "/api/auth/discord", tag = "discord")]
pub async fn discord_start(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StartOAuthRequest>,
) -> ApiResult<Json<StartOAuthResponse>> {
    let _ = state.require_integrations_secrets()?;
    let (client_id, _) = state.discord_oauth_creds()?;
    let state_key: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect();

    state.oauth_states.insert(
        state_key.clone(),
        OAuthPending {
            user_id: user.id,
            return_to: sanitize_return_to(body.return_to.as_deref()),
            expires_at: Utc::now() + Duration::minutes(10),
        },
    );

    let url = account::authorize_url(&client_id, &state.discord_callback_url, &state_key)?;

    Ok(Json(StartOAuthResponse { url }))
}

#[utoipa::path(
    get,
    path = "/api/auth/discord/callback",
    tag = "discord",
    params(CallbackQuery),
    security(()),
)]
pub async fn discord_callback(
    State(state): State<AppState>,
    Query(q): Query<CallbackQuery>,
) -> Redirect {
    match handle_callback(&state, q).await {
        Ok(redirect) => redirect,
        Err(err) => {
            tracing::warn!("discord oauth callback failed: {err}");
            let dest = format!(
                "{}?discord=error&message={}",
                state.frontend_origin.trim_end_matches('/'),
                urlencoding_encode(&err.to_string())
            );
            Redirect(dest)
        }
    }
}

async fn handle_callback(state: &AppState, q: CallbackQuery) -> ApiResult<Redirect> {
    if let Some(err) = q.error {
        let desc = q.error_description.unwrap_or(err);
        return Err(AppError::BadRequest(desc).into());
    }
    let code = q
        .code
        .filter(|c| !c.is_empty())
        .ok_or_else(|| AppError::BadRequest("missing code".into()))?;
    let state_key = q
        .state
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("missing state".into()))?;

    let pending = state
        .oauth_states
        .remove(&state_key)
        .map(|(_, v)| v)
        .ok_or_else(|| AppError::BadRequest("invalid or expired OAuth state".into()))?;

    if pending.expires_at < Utc::now() {
        return Err(AppError::BadRequest("OAuth state expired".into()).into());
    }

    let (client_id, client_secret) = state.discord_oauth_creds()?;
    let secrets = state.require_integrations_secrets()?;
    account::connect(
        &state.db,
        account::OAuthApp {
            client_id: &client_id,
            client_secret: &client_secret,
            callback_url: &state.discord_callback_url,
        },
        secrets,
        &code,
        pending.user_id,
    )
    .await?;

    let dest = format!(
        "{}{}{}discord=connected",
        state.frontend_origin.trim_end_matches('/'),
        pending.return_to,
        if pending.return_to.contains('?') {
            "&"
        } else {
            "?"
        }
    );
    Ok(Redirect(dest))
}

#[utoipa::path(delete, path = "/api/auth/discord", tag = "discord")]
pub async fn discord_disconnect(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<OkResponse>> {
    account::disconnect(&state.db, user.id).await?;
    Ok(Json(OkResponse { ok: true }))
}

fn urlencoding_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
