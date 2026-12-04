use std::time::Duration;

use sea_orm::DatabaseConnection;

use super::email::EmailChannel;

pub const POLL_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Sends due email reminders and alerts every [`POLL_INTERVAL`]. Discord alerts
/// are scheduled by the Discord entry point.
pub fn spawn(db: DatabaseConnection, email: EmailChannel) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) = email.dispatch_sprint_reminders(&db).await {
                tracing::error!("email sprint reminders failed: {error:#}");
            }
            if let Err(error) = email.dispatch_stalled_tasks(&db).await {
                tracing::error!("email stalled task alerts failed: {error:#}");
            }
        }
    });
}
