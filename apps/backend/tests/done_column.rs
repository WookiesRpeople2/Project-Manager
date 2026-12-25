mod support;

use serde_json::{json, Value};
use support::{call, database, user};

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn a_board_always_has_exactly_one_done_column() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let (_, project) = call(
        &db,
        owner,
        "POST",
        "/api/projects",
        json!({ "name": "Board" }),
    )
    .await;
    let path = format!("/api/projects/{}", project["id"].as_str().unwrap());
    let columns = async || {
        let (_, board) = call(&db, owner, "GET", &path, Value::Null).await;
        board["columns"].as_array().unwrap().clone()
    };
    let done = async || {
        let done: Vec<_> = columns()
            .await
            .into_iter()
            .filter(|column| column["is_done"] == true)
            .map(|column| column["name"].as_str().unwrap().to_owned())
            .collect();
        done
    };
    let change = async |name: &str, method: &str, body: Value| {
        let columns = columns().await;
        let column = columns.iter().find(|column| column["name"] == name);
        let id = column.unwrap()["id"].as_str().unwrap();
        call(&db, owner, method, &format!("{path}/columns/{id}"), body).await
    };
    assert_eq!(done().await, ["Done"]);

    let (status, column) = change("Validating", "PATCH", json!({ "is_done": true })).await;
    assert_eq!((status, &column["is_done"]), (200, &json!(true)));
    assert_eq!(done().await, ["Validating"]);
    let (status, _) = change("Validating", "PATCH", json!({ "is_done": true })).await;
    assert_eq!(status, 200);

    let (status, _) = change("Validating", "PATCH", json!({ "is_done": false })).await;
    assert_eq!(status, 400);
    assert_eq!(change("Validating", "DELETE", Value::Null).await.0, 400);
    assert_eq!(change("Done", "DELETE", Value::Null).await.0, 200);
    assert_eq!(
        change("Validating", "PATCH", json!({ "name": "Live" }))
            .await
            .0,
        200
    );
    assert_eq!(done().await, ["Live"]);
}
