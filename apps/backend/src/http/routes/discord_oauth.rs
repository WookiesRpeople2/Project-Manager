use crate::http::ApiResult;
use axum::extract::State;
use chrono::{Duration, Utc};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::{
    http::auth::AuthUser,
    http::state::{AppState, OAuthPending},
    http::{Json, Query, Redirect},
};
use common::{
    error::AppError,
    models::{DiscordStatus, OkResponse, StartOAuthRequest, StartOAuthResponse},
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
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
    let row: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT discord_id, discord_username FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_optional(&state.db)
            .await?;
    let (discord_id, username) = match row {
        Some((id, name)) => (
            id.filter(|value| !value.is_empty()),
            name.filter(|value| !value.is_empty()),
        ),
        None => (None, None),
    };
    Ok(Json(DiscordStatus {
        configured: state.discord_configured(),
        connected: discord_id.is_some(),
        username,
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

    let mut url = reqwest::Url::parse("https://discord.com/api/oauth2/authorize")
        .map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &state.discord_callback_url)
        .append_pair("response_type", "code")
        .append_pair("scope", "identify guilds")
        .append_pair("state", &state_key)
        .append_pair("prompt", "consent");

    Ok(Json(StartOAuthResponse {
        url: url.to_string(),
    }))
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
    let client = reqwest::Client::new();
    let token_res = client
        .post("https://discord.com/api/oauth2/token")
        .form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", state.discord_callback_url.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if !token_res.status().is_success() {
        let body = token_res.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("Discord token exchange failed: {body}")).into());
    }

    let token_body: TokenResponse = token_res
        .json()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if let Some(err) = token_body.error {
        let desc = token_body.error_description.unwrap_or(err);
        return Err(AppError::BadRequest(desc).into());
    }

    let access_token = token_body
        .access_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| AppError::BadRequest("no access_token from Discord".into()))?;

    let discord_user: DiscordUser = client
        .get("https://discord.com/api/v10/users/@me")
        .header("Authorization", format!("Bearer {access_token}"))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
        .error_for_status()
        .map_err(|e| AppError::BadRequest(e.to_string()))?
        .json()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    let username = discord_user
        .global_name
        .filter(|name| !name.is_empty())
        .unwrap_or(discord_user.username);

    let secrets = state.require_integrations_secrets()?;
    let encrypted_token = secrets.encrypt(&access_token)?;

    sqlx::query(
        "UPDATE users SET
            discord_id = $2,
            discord_username = $3,
            discord_access_token = $4
         WHERE id = $1",
    )
    .bind(pending.user_id)
    .bind(&discord_user.id)
    .bind(&username)
    .bind(&encrypted_token)
    .execute(&state.db)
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
    sqlx::query(
        "UPDATE users SET
            discord_id = NULL,
            discord_username = NULL,
            discord_access_token = NULL
         WHERE id = $1",
    )
    .bind(user.id)
    .execute(&state.db)
    .await?;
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
