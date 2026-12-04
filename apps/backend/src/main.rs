use std::{net::SocketAddr, sync::Arc};

use dashmap::DashMap;
use sea_orm::{ConnectOptions, Database};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use project_manager::{
    app,
    discord::{self, client::DiscordBot, DiscordChannel},
    http::{
        events::ProjectEvents,
        migration,
        platform::{email::EmailClient, files::ObjectStore, secret_box::SecretBox},
        services::{
            alert_settings::AlertSettings,
            features::Features,
            notifications::{email::EmailChannel, worker},
            projects::Projects,
            sprints::Sprints,
            tasks::Tasks,
        },
        state::AppState,
    },
    mcp::oauth::service::OAuth,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "project_manager=debug,tower_http=info,sqlx=warn,sea_orm=warn".into()
            }),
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

    let mut options = ConnectOptions::new(database_url);
    options.max_connections(10).sqlx_logging(false);
    let db = Database::connect(options).await?;

    migration::run(&db).await?;

    if let Some(email) = email.clone() {
        worker::spawn(db.clone(), EmailChannel::new(email, origin.clone()));
    }
    if let Some((bot, secrets)) = discord.clone().zip(integrations_secrets.clone()) {
        discord::alerts::spawn(
            db.clone(),
            DiscordChannel::new(bot, secrets),
            origin.clone(),
        );
    }

    let events = ProjectEvents::default();
    let tasks = Tasks::new(db.clone(), events.clone());
    let projects = Projects::new(db.clone(), events.clone());
    let features = Features::new(db.clone(), events.clone());
    let sprints = Sprints::new(db.clone(), events.clone());
    let oauth = OAuth::new(db.clone(), &origin);
    oauth.clone().spawn_cleanup();
    discord::register_commands(discord.as_ref());
    let alert_settings = AlertSettings::new(db.clone());
    let state = AppState {
        events,
        tasks,
        projects,
        features,
        sprints,
        oauth,
        db,
        alert_settings,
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

    let app = app::router(state).layer(app::cors(origin.parse()?));

    let addr: SocketAddr = bind.parse()?;
    tracing::info!("listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
