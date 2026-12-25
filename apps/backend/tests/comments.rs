mod support;

use project_manager::http::{
    entities::{project_members, users},
    vocabulary::MemberRole,
};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use serde_json::{json, Value};
use support::{call, database, user};

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn members_comment_on_tasks_and_only_authors_edit() {
    let db = database().await;
    let [owner, ana, ben, stranger] = [
        user(&db, "Owner").await,
        user(&db, "Ana").await,
        user(&db, "Ben").await,
        user(&db, "Stranger").await,
    ];
    let project = async |name: &str| {
        let (_, created) = call(&db, owner, "POST", "/api/projects", json!({ "name": name })).await;
        let path = format!("/api/projects/{}", created["id"].as_str().unwrap());
        let (_, board) = call(&db, owner, "GET", &path, Value::Null).await;
        let task = json!({ "title": "Task", "column_id": board["columns"][0]["id"] });
        let (_, task) = call(&db, owner, "POST", &format!("{path}/tasks"), task).await;
        (path, task["id"].as_str().unwrap().to_owned())
    };
    let (path, task) = project("Board").await;
    for member in [ana, ben] {
        project_members::ActiveModel {
            project_id: Set(path.rsplit('/').next().unwrap().parse().unwrap()),
            user_id: Set(member),
            role: Set(MemberRole::Member),
        }
        .insert(&db)
        .await
        .unwrap();
    }
    let comments = format!("{path}/tasks/{task}/comments");
    let post = |author, body: &str| call(&db, author, "POST", &comments, json!({ "body": body }));

    let (status, first) = post(ana, "  Looks **good**  ").await;
    assert_eq!(status, 200);
    assert_eq!(first["body"], "Looks **good**");
    assert_eq!(first["author_name"], "Ana");
    let (_, second) = post(ben, "Second").await;
    for body in ["  ".to_owned(), "é".repeat(10_001)] {
        assert_eq!(post(ana, &body).await.0, 400);
    }
    assert_eq!(post(stranger, "hi").await.0, 403);
    assert_eq!(
        call(&db, stranger, "GET", &comments, Value::Null).await.0,
        403
    );

    let (other, _) = project("Other").await;
    let crossed = format!("{other}/tasks/{task}/comments");
    assert_eq!(call(&db, owner, "GET", &crossed, Value::Null).await.0, 404);

    let one = |comment: &Value| format!("{comments}/{}", comment["id"].as_str().unwrap());
    let edit = async |editor, path: String, body: &str| {
        call(&db, editor, "PATCH", &path, json!({ "body": body })).await
    };
    for editor in [owner, ben, stranger] {
        assert_eq!(edit(editor, one(&first), "Hijacked").await.0, 403);
    }
    assert_eq!(edit(ana, one(&first), "  ").await.0, 400);
    let crossed = format!("{crossed}/{}", first["id"].as_str().unwrap());
    assert_eq!(edit(owner, crossed, "Moved").await.0, 404);
    let (status, edited) = edit(ana, one(&first), "  Looks *great*  ").await;
    assert_eq!(status, 200);
    assert_eq!(edited["body"], "Looks *great*");
    assert_eq!(edited["author_name"], "Ana");
    assert_eq!(edited["created_at"], first["created_at"]);
    let (_, listed) = call(&db, ana, "GET", &comments, Value::Null).await;
    assert_eq!(listed[0], edited);

    assert_eq!(
        call(&db, ben, "DELETE", &one(&first), Value::Null).await.0,
        403
    );
    assert_eq!(
        call(&db, ben, "DELETE", &one(&second), Value::Null).await.0,
        200
    );

    users::Entity::delete_by_id(ana).exec(&db).await.unwrap();
    let (_, left) = call(&db, owner, "GET", &comments, Value::Null).await;
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["author_name"], Value::Null);
    assert_eq!(
        call(&db, owner, "DELETE", &one(&first), Value::Null)
            .await
            .0,
        200
    );
}
