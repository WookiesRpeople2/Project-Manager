use std::future::Future;

use uuid::Uuid;

use crate::{
    models::{SprintEndingEvent, StalledTaskEvent},
    vocabulary::DiscordTargetKind,
};

use super::{board_url, stalled_task_age};

#[derive(Debug)]
pub struct DiscordSprintReminder {
    pub event: SprintEndingEvent,
    pub destination_id: Uuid,
    pub target_kind: DiscordTargetKind,
    pub channel_id: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug)]
pub struct DiscordStalledTask {
    pub event: StalledTaskEvent,
    pub destination_id: Uuid,
    pub target_kind: DiscordTargetKind,
    pub channel_id: Option<String>,
    pub user_id: Option<String>,
}

pub trait DiscordNotificationRepository: Sync {
    fn discord_sprint_reminders(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<DiscordSprintReminder>>> + Send;
    fn discord_stalled_tasks(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<DiscordStalledTask>>> + Send;
    fn claim(
        &self,
        kind: &str,
        dedupe_key: &str,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}

pub trait DiscordDelivery: Sync {
    fn resolve_channel_id(
        &self,
        kind: DiscordTargetKind,
        channel_id: Option<&str>,
        user_id: Option<&str>,
    ) -> impl Future<Output = Option<String>> + Send;

    fn send(&self, channel_id: &str, content: String) -> impl Future<Output = ()> + Send;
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
