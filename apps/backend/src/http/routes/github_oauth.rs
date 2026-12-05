use crate::http::ApiResult;
use axum::extract::State;
use chrono::{Duration, Utc};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::http::{
    error::AppError,
    models::{GithubStatus, OkResponse, StartOAuthRequest, StartOAuthResponse},
};
use crate::{
    github::account,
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

#[utoipa::path(get, path = "/api/auth/github", tag = "github")]
pub async fn github_status(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<GithubStatus>> {
    let login = account::login(&state.db, user.id).await?;
    Ok(Json(GithubStatus {
        connected: login.is_some(),
        login,
        configured: state.github_oauth_configured(),
    }))
}

#[utoipa::path(post, path = "/api/auth/github", tag = "github")]
pub async fn github_start(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StartOAuthRequest>,
) -> ApiResult<Json<StartOAuthResponse>> {
    let (client_id, _) = state.github_oauth_creds()?;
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

    let url = account::authorize_url(&client_id, &state.github_callback_url, &state_key)?;

    Ok(Json(StartOAuthResponse { url }))
}

#[utoipa::path(
    get,
    path = "/api/auth/github/callback",
    tag = "github",
    params(CallbackQuery),
    security(()),
)]
pub async fn github_callback(
    State(state): State<AppState>,
    Query(q): Query<CallbackQuery>,
) -> Redirect {
    match handle_callback(&state, q).await {
        Ok(redirect) => redirect,
        Err(err) => {
            tracing::warn!("github oauth callback failed: {err}");
            let dest = format!(
                "{}?github=error&message={}",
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

    let (client_id, client_secret) = state.github_oauth_creds()?;
    account::connect(
        &state.db,
        account::OAuthApp {
            client_id: &client_id,
            client_secret: &client_secret,
            callback_url: &state.github_callback_url,
        },
        &code,
        pending.user_id,
    )
    .await?;

    let dest = format!(
        "{}{}{}github=connected",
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

#[utoipa::path(delete, path = "/api/auth/github", tag = "github")]
pub async fn github_disconnect(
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
