mod support;

use std::time::Duration;

use project_manager::{
    discord::{client::DiscordEmbed, task_updates::embed},
    email::task_updates::render,
    http::{
        entities::project_members,
        services::watchers::{take_due, TaskUpdate},
        vocabulary::MemberRole,
    },
};
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, ModelTrait, Set};
use serde_json::{json, Value};
use support::{call, database, user};
use uuid::Uuid;

/// Other tests share the database, so only this project's updates count.
async fn due(db: &DatabaseConnection, project: Uuid) -> Vec<(String, Vec<String>)> {
    let mut updates: Vec<_> = take_due(db, Duration::ZERO)
        .await
        .unwrap()
        .into_iter()
        .filter(|update| update.project_id == project)
        .map(|update| (update.recipient_name, update.changes))
        .collect();
    updates.sort();
    updates
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn watchers_hear_about_every_change_but_their_own() {
    let db = database().await;
    let [owner, ana, ben] = [
        user(&db, "Owner").await,
        user(&db, "Ana").await,
        user(&db, "Ben").await,
    ];
    let (_, created) = call(&db, owner, "POST", "/api/projects", json!({ "name": "B" })).await;
    let project: Uuid = created["id"].as_str().unwrap().parse().unwrap();
    for member in [ana, ben] {
        project_members::ActiveModel {
            project_id: Set(project),
            user_id: Set(member),
            role: Set(MemberRole::Member),
        }
        .insert(&db)
        .await
        .unwrap();
    }
    let path = format!("/api/projects/{project}");
    let (_, board) = call(&db, owner, "GET", &path, Value::Null).await;
    let sprint = json!({ "name": "Launch" });
    let (_, sprint) = call(&db, owner, "POST", &format!("{path}/sprints"), sprint).await;
    let column = |index: usize| board["columns"][index]["id"].clone();
    let body = json!({ "title": "Task", "column_id": column(0) });
    let (_, task) = call(&db, owner, "POST", &format!("{path}/tasks"), body).await;
    let task = format!("{path}/tasks/{}", task["id"].as_str().unwrap());
    let patch = |actor, body| call(&db, actor, "PATCH", &task, body);
    let watching = async || {
        let (_, ids) = call(&db, owner, "GET", &format!("{task}/watchers"), Value::Null).await;
        ids["user_ids"].as_array().unwrap().len()
    };
    let told = |name: &str, changes: &[&str]| {
        let changes = changes.iter().map(|change| (*change).to_owned()).collect();
        (name.to_owned(), changes)
    };
    assert_eq!(watching().await, 0);
    assert!(due(&db, project).await.is_empty());

    assert_eq!(patch(owner, json!({ "assignee_id": ana })).await.0, 200);
    assert_eq!(watching().await, 1);
    assert_eq!(
        due(&db, project).await,
        [told("Ana", &["Owner assigned it to Ana"])]
    );

    let watch = format!("{task}/watch");
    assert_eq!(call(&db, ben, "PUT", &watch, Value::Null).await.0, 200);
    assert_eq!(call(&db, ben, "PUT", &watch, Value::Null).await.0, 200);
    let moved = json!({ "column_id": column(1), "position": 0.0 });
    call(&db, ana, "PATCH", &format!("{task}/move"), moved).await;
    let reordered = json!({ "column_id": column(1), "position": 5.0 });
    call(&db, ana, "PATCH", &format!("{task}/move"), reordered).await;
    patch(ana, json!({ "sprint_id": sprint["id"], "title": "T1" })).await;
    patch(ana, json!({ "title": "T2" })).await;
    let comment = json!({ "body": "Ready for review" });
    call(&db, ben, "POST", &format!("{task}/comments"), comment).await;
    let name = board["columns"][1]["name"].as_str().unwrap();
    assert_eq!(
        due(&db, project).await,
        [
            told("Ana", &["Ben commented: Ready for review"]),
            told(
                "Ben",
                &[
                    &format!("Ana moved it to {name}"),
                    "Ana moved it to the sprint Launch",
                    "Ana changed the title",
                ]
            ),
        ]
    );
    assert!(due(&db, project).await.is_empty(), "sent once");

    assert_eq!(call(&db, ana, "DELETE", &watch, Value::Null).await.0, 200);
    patch(owner, json!({ "priority": "high" })).await;
    assert!(take_due(&db, Duration::from_secs(60)).await.is_ok());
    assert_eq!(
        due(&db, project).await,
        [told("Ben", &["Owner set the priority to high"])],
        "still held back while the task is changing, and Ana no longer watches"
    );

    let (_, hidden) = patch(owner, json!({ "hidden_fields": ["mockups"] })).await;
    assert_eq!(hidden["hidden_fields"], json!(["mockups"]));
    assert_eq!(
        patch(owner, json!({ "hidden_fields": ["title"] })).await.0,
        400
    );
    let (_, estimated) = patch(owner, json!({ "story_points": 5 })).await;
    assert_eq!(estimated["story_points"], 5);
    let (_, renamed) = patch(owner, json!({ "priority": "high" })).await;
    assert_eq!(renamed["story_points"], 5, "kept when not sent");
    assert_eq!(renamed["hidden_fields"], json!(["mockups"]));
    assert_eq!(patch(owner, json!({ "story_points": 101 })).await.0, 400);
    let (_, cleared) = patch(owner, json!({ "story_points": null })).await;
    assert_eq!(cleared["story_points"], Value::Null);
    assert_eq!(
        due(&db, project).await,
        [told(
            "Ben",
            &[
                "Owner set the story points to 5",
                "Owner removed the story points"
            ]
        )]
    );

    call(&db, ana, "PUT", &watch, Value::Null).await;
    let membership = project_members::Entity::find_by_id((project, ana))
        .one(&db)
        .await;
    membership.unwrap().unwrap().delete(&db).await.unwrap();
    call(&db, owner, "DELETE", &task, Value::Null).await;
    assert_eq!(
        due(&db, project).await,
        [told("Ben", &["Owner deleted the task"])],
        "Ana watches but left the project"
    );
}

#[test]
fn messages_link_to_the_task() {
    let update = TaskUpdate {
        project_id: Uuid::nil(),
        project_name: "Apollo".into(),
        task_id: Uuid::nil(),
        task_number: 7,
        task_title: "<b>Title</b>".into(),
        changes: vec!["Ben commented: hi".into(), "Ben moved it to Done".into()],
        recipient_name: "Ana".into(),
        email: None,
        discord_id: None,
    };
    let link = format!("https://pm.test/projects/{0}/tasks/{0}", Uuid::nil());

    let (html, text) = render(&update, "https://pm.test/").unwrap();
    assert!(html.contains(&link) && text.contains(&link));
    assert!(!html.contains("<b>Title</b>"), "titles are escaped");

    let expected = DiscordEmbed::new("TASK-7 · <b>Title</b>", link, 0x3D_DC97)
        .field("Project", "Apollo")
        .field("Changes", &update.changes.join("\n"));
    assert_eq!(embed(&update, "https://pm.test/"), expected);
}
