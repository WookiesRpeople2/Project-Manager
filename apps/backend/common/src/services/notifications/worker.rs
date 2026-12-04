use std::time::Duration;

use crate::repositories::notifications::PgNotificationRepository;

use super::{
    discord::{self, DiscordDelivery, DiscordNotificationRepository},
    email::EmailChannel,
};

const POLL_INTERVAL: Duration = Duration::from_secs(15 * 60);

pub fn spawn(
    repository: PgNotificationRepository,
    email: Option<EmailChannel>,
    discord_repository: impl DiscordNotificationRepository + Send + 'static,
    discord: Option<impl DiscordDelivery + Send + 'static>,
    frontend_origin: String,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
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
                if let Err(error) = discord::dispatch_sprint_reminders(
                    &discord_repository,
                    discord,
                    &frontend_origin,
                )
                .await
                {
                    tracing::error!("discord sprint reminders failed: {error:#}");
                }
                if let Err(error) =
                    discord::dispatch_stalled_tasks(&discord_repository, discord, &frontend_origin)
                        .await
                {
                    tracing::error!("discord stalled task alerts failed: {error:#}");
                }
            }
        }
    });
}
