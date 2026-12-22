mod support;

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use project_manager::{
    app,
    http::{
        auth::create_token,
        entities::{project_members, tasks},
        router,
        vocabulary::MemberRole,
    },
};
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, Set};
use serde_json::{json, Map, Value};
use support::{call, database, oauth, state, user, JWT_SECRET};
use tower::ServiceExt;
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

async fn project(db: &DatabaseConnection, owner: Uuid) -> Uuid {
    let body = json!({ "name": "Board" });
    let (_, created) = call(db, owner, "POST", "/api/projects", body).await;
    assert_eq!(created["role"], "owner");
    created["id"].as_str().unwrap().parse().unwrap()
}

/// The smallest value the contract accepts for a schema.
fn sample(contract: &Value, schema: &Value) -> Value {
    if let Some(reference) = schema["$ref"].as_str() {
        let target = contract.pointer(reference.trim_start_matches('#'));
        return sample(contract, target.unwrap());
    }
    if let Some(first) = schema["enum"].get(0) {
        return first.clone();
    }
    let kind = schema["type"].as_str().or(schema["type"][0].as_str());
    match (kind, schema["format"].as_str()) {
        (Some("object"), _) => {
            let required = schema["required"].as_array().into_iter().flatten();
            let fields: Map<String, Value> = required
                .map(|name| {
                    let name = name.as_str().unwrap();
                    let value = sample(contract, &schema["properties"][name]);
                    (name.to_owned(), value)
                })
                .collect();
            Value::Object(fields)
        }
        (Some("string"), Some("uuid")) => json!(Uuid::new_v4()),
        (Some("string"), _) => json!("x"),
        (Some("array"), _) => json!([]),
        (Some("boolean"), _) => json!(true),
        (Some("integer" | "number"), _) => json!(1),
        _ => Value::Null,
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn viewers_read_everything_and_write_nothing() {
    let db = database().await;
    let (owner, viewer) = (user(&db, "Owner").await, user(&db, "Viewer").await);
    let project = project(&db, owner).await;
    join(&db, project, viewer, MemberRole::Viewer).await;
    let board = format!("/api/projects/{project}");
    let (status, body) = call(&db, viewer, "GET", &board, Value::Null).await;
    assert_eq!((status, &body["project"]["role"]), (200, &json!("viewer")));

    let contract = serde_json::to_value(router::contract()).unwrap();
    let token = create_token(viewer, JWT_SECRET).unwrap();
    let app = app::router(state(db.clone(), oauth()));
    let mut checked = 0;
    for (path, operations) in contract["paths"].as_object().unwrap() {
        let Some(rest) = path.strip_prefix("/api/projects/{project_id}") else {
            continue;
        };
        // Watching only changes what the viewer hears about.
        if rest == "/tasks/{task_id}/watch" {
            continue;
        }
        let rest: String = rest
            .split('/')
            .map(|part| match part.starts_with('{') {
                true => Uuid::new_v4().to_string(),
                false => part.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("/");
        for (method, operation) in operations.as_object().unwrap() {
            if !["post", "put", "patch", "delete"].contains(&method.as_str()) {
                continue;
            }
            let content = &operation["requestBody"]["content"];
            let (kind, body) = if content["multipart/form-data"].is_object() {
                let body = "--x\r\nContent-Disposition: form-data; name=\"file\"; \
                            filename=\"a.md\"\r\n\r\nhi\r\n--x--\r\n";
                ("multipart/form-data; boundary=x", body.to_owned())
            } else {
                let body = sample(&contract, &content["application/json"]["schema"]);
                ("application/json", body.to_string())
            };
            let request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(format!("{board}{rest}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, kind)
                .body(Body::from(body))
                .unwrap();
            let status = app.clone().oneshot(request).await.unwrap().status();
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            checked += 1;
        }
    }
    assert!(checked > 40, "only {checked} write routes found");

    let body = json!({ "title": "Task", "column_id": body["columns"][0]["id"] });
    let (_, task) = call(&db, owner, "POST", &format!("{board}/tasks"), body).await;
    let task = format!("{board}/tasks/{}", task["id"].as_str().unwrap());
    let watch = format!("{task}/watch");
    assert_eq!(call(&db, viewer, "PUT", &watch, Value::Null).await.0, 200);
    let (_, watchers) = call(&db, viewer, "GET", &format!("{task}/watchers"), Value::Null).await;
    assert_eq!(watchers["user_ids"], json!([viewer]));
    assert_eq!(
        call(&db, viewer, "DELETE", &watch, Value::Null).await.0,
        200
    );
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn owners_manage_members_but_never_leave_a_project_without_an_owner() {
    let db = database().await;
    let (owner, ana) = (user(&db, "Owner").await, user(&db, "Ana").await);
    let project = project(&db, owner).await;
    let email = async |id| {
        let (_, account) = call(&db, id, "GET", "/api/auth/me", Value::Null).await;
        account["email"].clone()
    };
    let (owner_email, ana_email) = (email(owner).await, email(ana).await);
    let members = format!("/api/projects/{project}/members");
    let set = |actor, body| call(&db, actor, "POST", &members, body);
    let remove = async |actor, target: Uuid| {
        let path = format!("{members}/{target}");
        call(&db, actor, "DELETE", &path, Value::Null).await.0
    };

    let (status, added) = set(owner, json!({ "email": ana_email, "role": "viewer" })).await;
    assert_eq!((status, &added["role"]), (200, &json!("viewer")));
    let (_, again) = set(owner, json!({ "email": ana_email })).await;
    assert_eq!(again["role"], "viewer", "adding again keeps the role");
    let promotion = json!({ "email": ana_email, "role": "owner" });
    assert_eq!(set(ana, promotion.clone()).await.0, 403);
    assert_eq!(remove(ana, owner).await, 403);

    let demotion = json!({ "email": owner_email, "role": "member" });
    assert_eq!(set(owner, demotion.clone()).await.0, 400);
    assert_eq!(remove(owner, owner).await, 400);
    assert_eq!(set(owner, promotion).await.0, 200);
    assert_eq!(set(owner, demotion).await.0, 200);

    let path = format!("/api/projects/{project}");
    let (_, board) = call(&db, owner, "GET", &path, Value::Null).await;
    let body = json!({
        "title": "Task", "column_id": board["columns"][0]["id"], "assignee_id": owner,
    });
    let (_, task) = call(&db, owner, "POST", &format!("{path}/tasks"), body).await;
    assert_eq!(remove(ana, owner).await, 200);
    assert_eq!(remove(ana, owner).await, 404);
    let task: Uuid = task["id"].as_str().unwrap().parse().unwrap();
    let task = tasks::Entity::find_by_id(task).one(&db).await.unwrap();
    assert_eq!(task.unwrap().assignee_id, None);
    assert_eq!(call(&db, owner, "GET", &path, Value::Null).await.0, 403);
}
