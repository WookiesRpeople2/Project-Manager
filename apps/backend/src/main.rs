use std::{net::SocketAddr, sync::Arc};

use dashmap::DashMap;
use sqlx::postgres::PgPoolOptions;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use project_manager::{
    discord::{self, DiscordChannel},
    http::{router, state::AppState},
    platform::{
        discord::DiscordBot, email::EmailClient, files::ObjectStore, migrations,
        secret_box::SecretBox,
    },
    repositories::notifications::PgNotificationRepository,
    services::notifications::{
        discord as discord_alerts, email::EmailChannel, settings::AlertSettings,
    },
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "project_manager=debug,tower_http=info,sqlx=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://pm:pm@localhost:5432/project_manager".into());
    let jwt_secret = std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".into());
    let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let origin =
        std::env::var("FRONTEND_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".into());
    let github_client_id = std::env::var("GITHUB_CLIENT_ID")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let github_client_secret = std::env::var("GITHUB_CLIENT_SECRET")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let github_callback_url = std::env::var("GITHUB_CALLBACK_URL")
        .unwrap_or_else(|_| format!("{}/api/auth/github/callback", origin.trim_end_matches('/')));
    let github_token = std::env::var("GITHUB_TOKEN")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let email = EmailClient::from_env();
    if email.is_none() {
        tracing::warn!("RESEND_API_KEY not set; outbound email is disabled");
    }
    let discord = DiscordBot::from_env();
    let discord_client_secret = std::env::var("DISCORD_CLIENT_SECRET")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let discord_callback_url = std::env::var("DISCORD_CALLBACK_URL")
        .unwrap_or_else(|_| format!("{}/api/auth/discord/callback", origin.trim_end_matches('/')));
    let integrations_secrets = SecretBox::from_env();
    if discord.is_none() {
        tracing::warn!(
            "DISCORD_BOT_TOKEN / DISCORD_CLIENT_ID not set; Discord alerts are disabled"
        );
    } else if discord_client_secret.is_none() {
        tracing::warn!("DISCORD_CLIENT_SECRET not set; Discord OAuth connect is disabled");
    } else if integrations_secrets.is_none() {
        tracing::warn!(
            "INTEGRATIONS_ENCRYPTION_KEY not set; Discord OAuth tokens and destinations cannot be stored"
        );
    }

    let store = ObjectStore::from_env().await?;

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;

    migrations::run(&db).await?;

    let notifications = PgNotificationRepository::new(db.clone());
    spawn_notifications(
        notifications.clone(),
        email
            .clone()
            .map(|client| EmailChannel::new(client, origin.clone())),
        discord
            .clone()
            .zip(integrations_secrets.clone())
            .map(|(bot, secrets)| DiscordChannel::new(bot, secrets)),
        origin.clone(),
    );

    let events = project_manager::events::ProjectEvents::default();
    let tasks = project_manager::services::tasks::Tasks::new(
        project_manager::repositories::tasks::PgTaskRepository::new(db.clone()),
        events.clone(),
    );
    let discord_routes = discord::router(tasks.clone(), discord.clone());
    discord::register_commands(discord.as_ref());
    let state = AppState {
        events,
        tasks,
        db,
        alert_settings: AlertSettings::new(notifications),
        jwt_secret,
        frontend_origin: origin.clone(),
        github_client_id,
        github_client_secret,
        github_callback_url,
        github_token,
        email,
        discord,
        discord_client_secret,
        discord_callback_url,
        integrations_secrets,
        oauth_states: Arc::new(DashMap::new()),
        store,
    };

    let cors = CorsLayer::new()
        .allow_origin(origin.parse::<axum::http::HeaderValue>()?)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = router::app()
        .with_state(state)
        .merge(discord_routes)
        .layer(cors);

    let addr: SocketAddr = bind.parse()?;
    tracing::info!("listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn spawn_notifications(
    repository: PgNotificationRepository,
    email: Option<EmailChannel>,
    discord: Option<DiscordChannel>,
    frontend_origin: String,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60 * 15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Some(email) = &email {
                if let Err(error) = email.dispatch_sprint_reminders(&repository).await {
                    tracing::error!("email sprint reminders failed: {error:#}");
                }
                if let Err(error) = email.dispatch_stalled_tasks(&repository).await {
                    tracing::error!("email stalled task alerts failed: {error:#}");
                }
            }
            if let Some(discord) = &discord {
                if let Err(error) = discord_alerts::dispatch_sprint_reminders(
                    &repository,
                    discord,
                    &frontend_origin,
                )
                .await
                {
                    tracing::error!("discord sprint reminders failed: {error:#}");
                }
                if let Err(error) =
                    discord_alerts::dispatch_stalled_tasks(&repository, discord, &frontend_origin)
                        .await
                {
                    tracing::error!("discord stalled task alerts failed: {error:#}");
                }
            }
        }
    });
}
