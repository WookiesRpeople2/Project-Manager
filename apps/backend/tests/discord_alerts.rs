use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use chrono::NaiveDate;
use project_manager::{
    repositories::{
        discord::notifications::{
            DiscordNotificationRepository, DiscordSprintReminder, DiscordStalledTask,
        },
        notifications::SprintEndingEvent,
    },
    services::notifications::discord::{dispatch_sprint_reminders, DiscordDelivery},
    vocabulary::DiscordTargetKind,
};
use uuid::Uuid;

struct Notifications {
    project: Uuid,
    sprint: Uuid,
    claims: Mutex<HashSet<(String, String)>>,
}

impl DiscordNotificationRepository for Notifications {
    async fn discord_sprint_reminders(&self) -> anyhow::Result<Vec<DiscordSprintReminder>> {
        Ok([("channel-a", 1), ("channel-b", 2), ("unreachable", 3)]
            .map(|(channel, destination)| DiscordSprintReminder {
                event: SprintEndingEvent {
                    sprint_id: self.sprint,
                    sprint_name: "Release".into(),
                    ends_on: NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(),
                    project_id: self.project,
                    project_name: "Board".into(),
                },
                destination_id: Uuid::from_u128(destination),
                target_kind: DiscordTargetKind::Channel,
                channel_id: Some(channel.into()),
                user_id: None,
            })
            .into())
    }

    async fn discord_stalled_tasks(&self) -> anyhow::Result<Vec<DiscordStalledTask>> {
        Ok(Vec::new())
    }

    async fn claim(&self, kind: &str, dedupe_key: &str) -> anyhow::Result<bool> {
        Ok(self
            .claims
            .lock()
            .unwrap()
            .insert((kind.into(), dedupe_key.into())))
    }
}

#[derive(Default)]
struct Delivery {
    delivered: Mutex<Vec<(String, String)>>,
    third_channel_available: AtomicBool,
}

impl DiscordDelivery for Delivery {
    async fn resolve_channel_id(
        &self,
        kind: DiscordTargetKind,
        channel_id: Option<&str>,
        user_id: Option<&str>,
    ) -> Option<String> {
        assert_eq!(kind, DiscordTargetKind::Channel);
        assert!(user_id.is_none());
        channel_id
            .filter(|id| {
                *id != "unreachable" || self.third_channel_available.load(Ordering::Relaxed)
            })
            .map(str::to_owned)
    }

    async fn send(&self, channel_id: &str, content: String) {
        self.delivered
            .lock()
            .unwrap()
            .push((channel_id.into(), content));
    }
}

#[tokio::test]
async fn discord_reminders_deliver_once_per_reachable_destination() {
    let repository = Notifications {
        project: Uuid::new_v4(),
        sprint: Uuid::new_v4(),
        claims: Mutex::default(),
    };
    let delivery = Delivery::default();

    for _ in 0..2 {
        dispatch_sprint_reminders(&repository, &delivery, "https://board.example/")
            .await
            .unwrap();
    }

    let content = format!(
        "**Release** in **Board** ends tomorrow (2026-12-05).\nhttps://board.example/projects/{}",
        repository.project
    );
    assert_eq!(
        *delivery.delivered.lock().unwrap(),
        [
            ("channel-a".into(), content.clone()),
            ("channel-b".into(), content.clone()),
        ]
    );
    delivery
        .third_channel_available
        .store(true, Ordering::Relaxed);
    dispatch_sprint_reminders(&repository, &delivery, "https://board.example/")
        .await
        .unwrap();
    assert_eq!(
        *delivery.delivered.lock().unwrap(),
        [
            ("channel-a".into(), content.clone()),
            ("channel-b".into(), content.clone()),
            ("unreachable".into(), content),
        ]
    );
}
