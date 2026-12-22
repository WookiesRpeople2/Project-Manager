mod support;

use project_manager::http::{
    entities::{project_members, projects, tasks, users},
    error::AppError,
    services::accounts::delete_account,
    vocabulary::MemberRole,
};
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, Set};
use serde_json::{json, Value};
use support::{call, database, user};
use uuid::Uuid;

async fn join(db: &DatabaseConnection, project: Uuid, user: Uuid, role: MemberRole) {
    project_members::ActiveModel {
        project_id: Set(project),
        user_id: Set(user),
        role: Set(role),
    }
    .insert(db)
    .await
    .unwrap();
}

async fn project(db: &DatabaseConnection, owner: Uuid, name: &str) -> (Uuid, Uuid) {
    let (_, created) = call(db, owner, "POST", "/api/projects", json!({ "name": name })).await;
    let id: Uuid = created["id"].as_str().unwrap().parse().unwrap();
    let path = format!("/api/projects/{id}");
    let (_, board) = call(db, owner, "GET", &path, Value::Null).await;
    let body = json!({
        "title": "Task", "column_id": board["columns"][0]["id"], "assignee_id": owner,
    });
    let (_, task) = call(db, owner, "POST", &format!("{path}/tasks"), body).await;
    (id, task["id"].as_str().unwrap().parse().unwrap())
}

async fn email(db: &DatabaseConnection, user: Uuid) -> String {
    let row = users::Entity::find_by_id(user).one(db).await.unwrap();
    row.unwrap().email
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn deleting_an_account_removes_unshared_projects_and_keeps_shared_ones_owned() {
    let db = database().await;
    let (ana, ben) = (user(&db, "Ana").await, user(&db, "Ben").await);
    let (private, _) = project(&db, ana, "Private").await;
    let (shared, task) = project(&db, ana, "Shared").await;
    join(&db, shared, ben, MemberRole::Member).await;
    let address = email(&db, ana).await;

    assert!(matches!(
        delete_account(&db, ana, "someone@example.com").await,
        Err(AppError::BadRequest(_))
    ));
    let Err(AppError::BadRequest(message)) = delete_account(&db, ana, &address).await else {
        panic!("the shared project would have no owner");
    };
    assert!(message.ends_with(": Shared"), "{message}");
    let kept = projects::Entity::find_by_id(private).one(&db).await;
    assert!(kept.unwrap().is_some());

    let members = format!("/api/projects/{shared}/members");
    let promotion = json!({ "email": email(&db, ben).await, "role": "owner" });
    assert_eq!(call(&db, ana, "POST", &members, promotion).await.0, 200);
    let removed = delete_account(&db, ana, &address.to_uppercase()).await;
    assert_eq!(removed.unwrap(), [private]);

    let gone = projects::Entity::find_by_id(private).one(&db).await;
    assert!(gone.unwrap().is_none());
    let task = tasks::Entity::find_by_id(task).one(&db).await.unwrap();
    assert_eq!(task.unwrap().assignee_id, None);
    assert_eq!(
        call(&db, ana, "GET", "/api/auth/me", Value::Null).await.0,
        401
    );
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn two_owners_deleting_at_once_cannot_orphan_a_shared_project() {
    let db = database().await;
    let [ana, ben, cleo] = [
        user(&db, "Ana").await,
        user(&db, "Ben").await,
        user(&db, "Cleo").await,
    ];
    let (shared, _) = project(&db, ana, "Shared").await;
    join(&db, shared, ben, MemberRole::Owner).await;
    join(&db, shared, cleo, MemberRole::Member).await;
    let (ana_email, ben_email) = (email(&db, ana).await, email(&db, ben).await);

    let (first, second) = tokio::join!(
        delete_account(&db, ana, &ana_email),
        delete_account(&db, ben, &ben_email)
    );
    assert!(first.is_ok() != second.is_ok(), "{first:?} {second:?}");
}
