use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use chrono::{Duration, NaiveDate, Utc};
use project_manager::discord::{
    alerts::{
        dispatch_sprint_reminders, dispatch_stalled_tasks, DiscordDelivery,
        DiscordNotificationRepository, DiscordSprintReminder, DiscordStalledTask,
    },
    client::DiscordEmbed,
};
use project_manager::http::{
    models::{SprintEndingEvent, StalledTaskEvent},
    vocabulary::DiscordTargetKind,
};
use serde_json::json;
use uuid::Uuid;

struct Notifications {
    project: Uuid,
    sprint: Uuid,
    task: Uuid,
    claims: Mutex<HashSet<(String, String)>>,
}

#[async_trait::async_trait]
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
        Ok(vec![DiscordStalledTask {
            event: StalledTaskEvent {
                task_id: self.task,
                task_number: 12,
                title: "Fix login".into(),
                column_name: "Reviewing".into(),
                column_entered_at: Utc::now() - Duration::days(4),
                project_id: self.project,
                project_name: "Board".into(),
                stalled_task_days: 2,
                assignee_name: "Ana".into(),
            },
            destination_id: Uuid::from_u128(1),
            target_kind: DiscordTargetKind::Channel,
            channel_id: Some("channel-a".into()),
            user_id: None,
        }])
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
    delivered: Mutex<Vec<(String, DiscordEmbed)>>,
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

    async fn send(&self, channel_id: &str, embed: DiscordEmbed) {
        self.delivered
            .lock()
            .unwrap()
            .push((channel_id.into(), embed));
    }
}

#[tokio::test]
async fn discord_reminders_deliver_once_per_reachable_destination() {
    let repository = Notifications {
        project: Uuid::new_v4(),
        sprint: Uuid::new_v4(),
        task: Uuid::new_v4(),
        claims: Mutex::default(),
    };
    let delivery = Delivery::default();

    for _ in 0..2 {
        dispatch_sprint_reminders(&repository, &delivery, "https://board.example/")
            .await
            .unwrap();
    }

    let embed = DiscordEmbed::new(
        "Release ends tomorrow",
        format!("https://board.example/projects/{}", repository.project),
        0x3ddc97,
    )
    .field("Project", "Board")
    .field("Ends on", "2026-12-05");
    assert_eq!(
        *delivery.delivered.lock().unwrap(),
        [
            ("channel-a".into(), embed.clone()),
            ("channel-b".into(), embed.clone()),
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
            ("channel-a".into(), embed.clone()),
            ("channel-b".into(), embed.clone()),
            ("unreachable".into(), embed),
        ]
    );
}

#[tokio::test]
async fn stalled_task_alerts_link_to_the_task() {
    let repository = Notifications {
        project: Uuid::new_v4(),
        sprint: Uuid::new_v4(),
        task: Uuid::new_v4(),
        claims: Mutex::default(),
    };
    let delivery = Delivery::default();

    dispatch_stalled_tasks(&repository, &delivery, "https://board.example/")
        .await
        .unwrap();

    let delivered = delivery.delivered.lock().unwrap();
    assert_eq!(
        serde_json::to_value(&delivered[0].1).unwrap(),
        json!({
            "title": "TASK-12 · Fix login",
            "url": format!(
                "https://board.example/projects/{}/tasks/{}",
                repository.project, repository.task
            ),
            "color": 0xffb020,
            "fields": [
                { "name": "Stalled for", "value": "4 days in Reviewing", "inline": true },
                { "name": "Assignee", "value": "Ana", "inline": true },
                { "name": "Project", "value": "Board", "inline": true },
            ],
        })
    );
}
