//! Discord sprint reminders and stalled-task alerts: what is due, whether it was
//! already sent, and the message each destination gets.

use std::future::Future;

use common::{
    models::{DiscordSprintReminder, DiscordStalledTask},
    repositories::DiscordNotificationRepository,
    services::notifications::{board_url, stalled_task_age, worker::POLL_INTERVAL},
    vocabulary::DiscordTargetKind,
};

pub trait DiscordDelivery: Sync {
    fn resolve_channel_id(
        &self,
        kind: DiscordTargetKind,
        channel_id: Option<&str>,
        user_id: Option<&str>,
    ) -> impl Future<Output = Option<String>> + Send;

    fn send(&self, channel_id: &str, content: String) -> impl Future<Output = ()> + Send;
}

/// Sends due Discord reminders and alerts every notification poll interval.
pub fn spawn(
    repository: impl DiscordNotificationRepository + 'static,
    delivery: impl DiscordDelivery + Send + 'static,
    frontend_origin: String,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) =
                dispatch_sprint_reminders(&repository, &delivery, &frontend_origin).await
            {
                tracing::error!("discord sprint reminders failed: {error:#}");
            }
            if let Err(error) =
                dispatch_stalled_tasks(&repository, &delivery, &frontend_origin).await
            {
                tracing::error!("discord stalled task alerts failed: {error:#}");
            }
        }
    });
}

pub async fn dispatch_sprint_reminders(
    repository: &impl DiscordNotificationRepository,
    delivery: &impl DiscordDelivery,
    frontend_origin: &str,
) -> anyhow::Result<()> {
    let rows = repository.discord_sprint_reminders().await?;

    for row in rows {
        let DiscordSprintReminder {
            event,
            destination_id,
            target_kind,
            channel_id,
            user_id,
        } = row;
        let Some(destination) = delivery
            .resolve_channel_id(target_kind, channel_id.as_deref(), user_id.as_deref())
            .await
        else {
            continue;
        };
        let dedupe_key = format!(
            "discord:sprint_ending:{}:{}:{}",
            event.sprint_id, event.ends_on, destination_id
        );
        if !repository.claim("sprint_ending", &dedupe_key).await? {
            continue;
        }

        let board_url = board_url(frontend_origin, event.project_id);
        let content = format!(
            "**{}** in **{}** ends tomorrow ({}).\n{}",
            event.sprint_name, event.project_name, event.ends_on, board_url
        );
        delivery.send(&destination, content).await;
    }
    Ok(())
}

pub async fn dispatch_stalled_tasks(
    repository: &impl DiscordNotificationRepository,
    delivery: &impl DiscordDelivery,
    frontend_origin: &str,
) -> anyhow::Result<()> {
    let rows = repository.discord_stalled_tasks().await?;

    for row in rows {
        let DiscordStalledTask {
            event,
            destination_id,
            target_kind,
            channel_id,
            user_id,
        } = row;
        let Some(destination) = delivery
            .resolve_channel_id(target_kind, channel_id.as_deref(), user_id.as_deref())
            .await
        else {
            continue;
        };
        let entered_day = event.column_entered_at.date_naive();
        let dedupe_key = format!(
            "discord:stalled_task:{}:{}:{}:{}",
            event.task_id, entered_day, event.stalled_task_days, destination_id
        );
        if !repository.claim("stalled_task", &dedupe_key).await? {
            continue;
        }

        let age_days = stalled_task_age(&event);
        let board_url = board_url(frontend_origin, event.project_id);
        let content = format!(
            "**TASK-{}** ({}) has sat in **{}** for {} days.\nAssignee: {}\nProject: {}\n{}",
            event.task_number,
            event.title,
            event.column_name,
            age_days,
            event.assignee_name,
            event.project_name,
            board_url
        );
        delivery.send(&destination, content).await;
    }
    Ok(())
}
