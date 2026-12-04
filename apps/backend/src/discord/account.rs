//! Linking a user's Discord account through Discord's OAuth flow. The access token
//! is stored encrypted, since it lists the user's servers.

use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::http::{
    entities::users,
    error::{AppError, AppResult},
    platform::secret_box::SecretBox,
};

const AUTHORIZE_URL: &str = "https://discord.com/api/oauth2/authorize";
const TOKEN_URL: &str = "https://discord.com/api/oauth2/token";
const USER_URL: &str = "https://discord.com/api/v10/users/@me";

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
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
}

/// The linked Discord account's id and display name.
pub struct LinkedAccount {
    pub discord_id: Option<String>,
    pub username: Option<String>,
}

/// Where to send the user to authorize the app; Discord echoes `state` back.
pub fn authorize_url(client_id: &str, callback_url: &str, state: &str) -> AppResult<String> {
    let mut url =
        reqwest::Url::parse(AUTHORIZE_URL).map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", callback_url)
        .append_pair("response_type", "code")
        .append_pair("scope", "identify guilds")
        .append_pair("state", state)
        .append_pair("prompt", "consent");
    Ok(url.to_string())
}

/// Exchanges the callback's code for a token and links the Discord account to `user_id`.
pub async fn connect(
    db: &impl ConnectionTrait,
    app: OAuthApp<'_>,
    secrets: &SecretBox,
    code: &str,
    user_id: Uuid,
) -> AppResult<()> {
    let client = reqwest::Client::new();
    let token_res = client
        .post(TOKEN_URL)
        .form(&[
            ("client_id", app.client_id),
            ("client_secret", app.client_secret),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", app.callback_url),
        ])
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if !token_res.status().is_success() {
        let body = token_res.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "Discord token exchange failed: {body}"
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
        .ok_or_else(|| AppError::BadRequest("no access_token from Discord".into()))?;

    let discord_user: DiscordUser = client
        .get(USER_URL)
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
    let encrypted_token = secrets.encrypt(&access_token)?;

    set_link(
        db,
        user_id,
        Some(discord_user.id),
        Some(username),
        Some(encrypted_token),
    )
    .await
}

/// Unlinks the user's Discord account.
pub async fn disconnect(db: &impl ConnectionTrait, user_id: Uuid) -> AppResult<()> {
    set_link(db, user_id, None, None, None).await
}

/// The user's linked Discord account; both fields are `None` when none is linked.
pub async fn linked(db: &impl ConnectionTrait, user_id: Uuid) -> AppResult<LinkedAccount> {
    let row: Option<(Option<String>, Option<String>)> = users::Entity::find_by_id(user_id)
        .select_only()
        .columns([users::Column::DiscordId, users::Column::DiscordUsername])
        .into_tuple()
        .one(db)
        .await?;
    let (discord_id, username) = row.unwrap_or_default();
    Ok(LinkedAccount {
        discord_id: discord_id.filter(|value| !value.is_empty()),
        username: username.filter(|value| !value.is_empty()),
    })
}

/// The user's decrypted Discord OAuth token, if they linked an account. Decrypting
/// it needs `secrets`.
pub async fn user_token(
    db: &impl ConnectionTrait,
    secrets: Option<&SecretBox>,
    user_id: Uuid,
) -> AppResult<Option<String>> {
    let packed: Option<Option<String>> = users::Entity::find_by_id(user_id)
        .select_only()
        .column(users::Column::DiscordAccessToken)
        .into_tuple()
        .one(db)
        .await?;
    let packed = packed
        .flatten()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty());
    let Some(packed) = packed else {
        return Ok(None);
    };
    let secrets = secrets.ok_or_else(|| {
        AppError::BadRequest(
            "INTEGRATIONS_ENCRYPTION_KEY is not configured; cannot store Discord secrets".into(),
        )
    })?;
    Ok(Some(secrets.decrypt(&packed)?))
}

async fn set_link(
    db: &impl ConnectionTrait,
    user_id: Uuid,
    discord_id: Option<String>,
    username: Option<String>,
    token: Option<String>,
) -> AppResult<()> {
    users::Entity::update_many()
        .col_expr(users::Column::DiscordId, Expr::value(discord_id))
        .col_expr(users::Column::DiscordUsername, Expr::value(username))
        .col_expr(users::Column::DiscordAccessToken, Expr::value(token))
        .filter(users::Column::Id.eq(user_id))
        .exec(db)
        .await?;
    Ok(())
}
