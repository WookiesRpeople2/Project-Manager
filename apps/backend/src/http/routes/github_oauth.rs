use crate::http::ApiResult;
use axum::extract::State;
use chrono::{Duration, Utc};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    http::auth::AuthUser,
    http::state::{AppState, OAuthPending},
    http::{Json, Query, Redirect},
};
use common::{
    error::AppError,
    models::{GithubStatus, OkResponse, StartOAuthRequest, StartOAuthResponse},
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
struct GhUser {
    id: i64,
    login: String,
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
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT github_login FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_optional(&state.db)
            .await?;

    let login = row.and_then(|r| r.0).filter(|s| !s.is_empty());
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

    let mut url = reqwest::Url::parse("https://github.com/login/oauth/authorize")
        .map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &state.github_callback_url)
        .append_pair("scope", "repo read:user")
        .append_pair("state", &state_key);

    Ok(Json(StartOAuthResponse {
        url: url.to_string(),
    }))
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
    let client = reqwest::Client::new();
    let token_res = client
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .header("User-Agent", "project-manager")
        .json(&serde_json::json!({
            "client_id": client_id,
            "client_secret": client_secret,
            "code": code,
            "redirect_uri": state.github_callback_url,
        }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if !token_res.status().is_success() {
        let body = token_res.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("GitHub token exchange failed: {body}")).into());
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
        .ok_or_else(|| AppError::BadRequest("no access_token from GitHub".into()))?;

    let gh_user: GhUser = client
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "project-manager")
        .bearer_auth(&access_token)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
        .error_for_status()
        .map_err(|e| AppError::BadRequest(e.to_string()))?
        .json()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    sqlx::query(
        "UPDATE users SET
            github_id = $2,
            github_login = $3,
            github_access_token = $4
         WHERE id = $1",
    )
    .bind(pending.user_id)
    .bind(gh_user.id)
    .bind(&gh_user.login)
    .bind(&access_token)
    .execute(&state.db)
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
    sqlx::query(
        "UPDATE users SET
            github_id = NULL,
            github_login = NULL,
            github_access_token = NULL
         WHERE id = $1",
    )
    .bind(user.id)
    .execute(&state.db)
    .await?;
    Ok(Json(OkResponse { ok: true }))
}

pub async fn user_github_token(state: &AppState, user_id: Uuid) -> ApiResult<Option<String>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT github_access_token FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
    Ok(row
        .and_then(|r| r.0)
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty()))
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
