use std::sync::Arc;

use chrono::{DateTime, Utc};
use dashmap::DashMap;
use sea_orm::DatabaseConnection;
use uuid::Uuid;

use crate::{
    discord::client::DiscordBot,
    email::client::EmailClient,
    http::{
        error::AppError,
        platform::secret_box::SecretBox,
        services::{features::Features, projects::Projects, sprints::Sprints, tasks::Tasks},
    },
};

use crate::{
    http::{platform::files::ObjectStore, services::alert_settings::AlertSettings},
    mcp::oauth::service::OAuth,
};

#[derive(Clone)]
pub struct OAuthPending {
    pub user_id: Uuid,
    pub return_to: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub alert_settings: AlertSettings,
    pub jwt_secret: String,
    pub frontend_origin: String,
    pub github_client_id: Option<String>,
    pub github_client_secret: Option<String>,
    pub github_callback_url: String,
    pub github_token: Option<String>,
    pub email: Option<EmailClient>,
    pub discord: Option<DiscordBot>,
    pub discord_client_secret: Option<String>,
    pub discord_callback_url: String,
    pub integrations_secrets: Option<SecretBox>,
    pub oauth_states: Arc<DashMap<String, OAuthPending>>,
    pub store: ObjectStore,
    pub events: crate::http::events::ProjectEvents,
    pub tasks: Tasks,
    pub projects: Projects,
    pub features: Features,
    pub sprints: Sprints,
    pub oauth: OAuth,
}

impl AppState {
    pub fn github_oauth_configured(&self) -> bool {
        self.github_client_id.is_some() && self.github_client_secret.is_some()
    }

    pub fn github_oauth_creds(&self) -> Result<(String, String), AppError> {
        self.github_client_id
            .clone()
            .zip(self.github_client_secret.clone())
            .ok_or_else(|| {
                AppError::BadRequest(
                    "GitHub OAuth is not configured (set GITHUB_CLIENT_ID / GITHUB_CLIENT_SECRET)"
                        .into(),
                )
            })
    }

    pub fn discord_configured(&self) -> bool {
        self.discord.is_some()
            && self.discord_client_secret.is_some()
            && self.integrations_secrets.is_some()
    }

    pub fn discord_oauth_creds(&self) -> Result<(String, String), AppError> {
        let bot = self.discord.as_ref().ok_or_else(|| {
            AppError::BadRequest(
                "Discord bot is not configured (set DISCORD_BOT_TOKEN / DISCORD_CLIENT_ID)".into(),
            )
        })?;
        let secret = self.discord_client_secret.clone().ok_or_else(|| {
            AppError::BadRequest(
                "Discord OAuth is not configured (set DISCORD_CLIENT_SECRET)".into(),
            )
        })?;
        Ok((bot.client_id.clone(), secret))
    }

    pub fn require_integrations_secrets(&self) -> Result<&SecretBox, AppError> {
        self.integrations_secrets.as_ref().ok_or_else(|| {
            AppError::BadRequest(
                "INTEGRATIONS_ENCRYPTION_KEY is not configured; cannot store Discord secrets"
                    .into(),
            )
        })
    }
}
