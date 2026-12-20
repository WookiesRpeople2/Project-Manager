use std::{net::SocketAddr, sync::Arc};

use anyhow::Context;
use dashmap::DashMap;
use sea_orm::{ConnectOptions, Database};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use project_manager::{
    app,
    discord::{self, client::DiscordBot, task_updates::DiscordTaskUpdates, DiscordChannel},
    email::{
        alerts::{self as email_alerts, EmailChannel},
        client::EmailClient,
        task_updates::EmailTaskUpdates,
    },
    http::{
        events::ProjectEvents,
        migration,
        platform::{env, files::ObjectStore, secret_box::SecretBox},
        services::{
            alert_settings::AlertSettings,
            features::Features,
            projects::Projects,
            sprints::Sprints,
            tasks::Tasks,
            watchers::{self, TaskUpdateChannel},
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

    let required = |name: &str| {
        env::optional(name).with_context(|| format!("{name} must be set; see .env.example"))
    };
    let database_url = required("DATABASE_URL")?;
    let jwt_secret = required("JWT_SECRET")?;
    let bind = required("BIND_ADDR")?;
    let origin = required("FRONTEND_ORIGIN")?;
    let github_client_id = env::optional("GITHUB_CLIENT_ID");
    let github_client_secret = env::optional("GITHUB_CLIENT_SECRET");
    let github_callback_url = env::optional("GITHUB_CALLBACK_URL")
        .unwrap_or_else(|| format!("{}/api/auth/github/callback", origin.trim_end_matches('/')));
    let email = EmailClient::from_env();
    if email.is_none() {
        tracing::warn!("RESEND_API_KEY not set; outbound email is disabled");
    }
    let discord = DiscordBot::from_env();
    let discord_client_secret = env::optional("DISCORD_CLIENT_SECRET");
    let discord_callback_url = env::optional("DISCORD_CALLBACK_URL")
        .unwrap_or_else(|| format!("{}/api/auth/discord/callback", origin.trim_end_matches('/')));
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
        email_alerts::spawn(db.clone(), EmailChannel::new(email, origin.clone()));
    }
    if let Some((bot, secrets)) = discord.clone().zip(integrations_secrets.clone()) {
        discord::alerts::spawn(
            db.clone(),
            DiscordChannel::new(bot, secrets),
            origin.clone(),
        );
    }

    let mut channels: Vec<Box<dyn TaskUpdateChannel>> = Vec::new();
    if let Some(email) = email.clone() {
        channels.push(Box::new(EmailTaskUpdates::new(email, origin.clone())));
    }
    if let Some(bot) = discord.clone() {
        channels.push(Box::new(DiscordTaskUpdates::new(bot, origin.clone())));
    }
    watchers::spawn(db.clone(), channels);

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
