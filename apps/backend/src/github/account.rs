//! Linking a user's GitHub account through GitHub's OAuth web flow.

use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::http::{
    entities::users,
    error::{AppError, AppResult},
};

const AUTHORIZE_URL: &str = "https://github.com/login/oauth/authorize";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const USER_URL: &str = "https://api.github.com/user";

/// The OAuth app the user authorizes.
pub struct OAuthApp<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a str,
    pub callback_url: &'a str,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubUser {
    id: i64,
    login: String,
}

/// Where to send the user to authorize the app; GitHub echoes `state` back.
pub fn authorize_url(client_id: &str, callback_url: &str, state: &str) -> AppResult<String> {
    let mut url =
        reqwest::Url::parse(AUTHORIZE_URL).map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", callback_url)
        .append_pair("scope", "repo read:user")
        .append_pair("state", state);
    Ok(url.to_string())
}

/// Exchanges the callback's code for a token and links the GitHub account to `user_id`.
pub async fn connect(
    db: &impl ConnectionTrait,
    app: OAuthApp<'_>,
    code: &str,
    user_id: Uuid,
) -> AppResult<()> {
    let client = reqwest::Client::new();
    let token_res = client
        .post(TOKEN_URL)
        .header("Accept", "application/json")
        .header("User-Agent", "project-manager")
        .json(&serde_json::json!({
            "client_id": app.client_id,
            "client_secret": app.client_secret,
            "code": code,
            "redirect_uri": app.callback_url,
        }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if !token_res.status().is_success() {
        let body = token_res.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "GitHub token exchange failed: {body}"
        )));
    }

    let token_body: TokenResponse = token_res
        .json()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if let Some(err) = token_body.error {
        let desc = token_body.error_description.unwrap_or(err);
        return Err(AppError::BadRequest(desc));
    }

    let access_token = token_body
        .access_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| AppError::BadRequest("no access_token from GitHub".into()))?;

    let github_user: GithubUser = client
        .get(USER_URL)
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

    set_link(
        db,
        user_id,
        Some(github_user.id),
        Some(github_user.login),
        Some(access_token),
    )
    .await
}

/// Unlinks the user's GitHub account.
pub async fn disconnect(db: &impl ConnectionTrait, user_id: Uuid) -> AppResult<()> {
    set_link(db, user_id, None, None, None).await
}

/// The user's linked GitHub login, if any.
pub async fn login(db: &impl ConnectionTrait, user_id: Uuid) -> AppResult<Option<String>> {
    let login: Option<Option<String>> = users::Entity::find_by_id(user_id)
        .select_only()
        .column(users::Column::GithubLogin)
        .into_tuple()
        .one(db)
        .await?;
    Ok(login.flatten().filter(|login| !login.is_empty()))
}

/// The user's GitHub OAuth token, if they linked an account.
pub async fn user_token(db: &impl ConnectionTrait, user_id: Uuid) -> AppResult<Option<String>> {
    let token: Option<Option<String>> = users::Entity::find_by_id(user_id)
        .select_only()
        .column(users::Column::GithubAccessToken)
        .into_tuple()
        .one(db)
        .await?;
    Ok(token
        .flatten()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty()))
}

async fn set_link(
    db: &impl ConnectionTrait,
    user_id: Uuid,
    github_id: Option<i64>,
    login: Option<String>,
    token: Option<String>,
) -> AppResult<()> {
    users::Entity::update_many()
        .col_expr(users::Column::GithubId, Expr::value(github_id))
        .col_expr(users::Column::GithubLogin, Expr::value(login))
        .col_expr(users::Column::GithubAccessToken, Expr::value(token))
        .filter(users::Column::Id.eq(user_id))
        .exec(db)
        .await?;
    Ok(())
}
