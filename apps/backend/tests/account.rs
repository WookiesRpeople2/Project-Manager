mod support;

use serde_json::json;
use support::{call, database, user};

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn a_password_can_be_set_once_and_then_only_changed_with_the_current_one() {
    let db = database().await;
    let id = user(&db, "Ana").await;
    let change = |body| call(&db, id, "PUT", "/api/auth/password", body);

    let (status, _) = change(json!({ "new_password": "short" })).await;
    assert_eq!(status, 400);

    let (status, body) = change(json!({ "new_password": "first-secret" })).await;
    assert_eq!((status, &body["has_password"]), (200, &json!(true)));

    for body in [
        json!({ "new_password": "stolen-session" }),
        json!({ "current_password": "wrong", "new_password": "stolen-session" }),
    ] {
        let (status, body) = change(body).await;
        assert_eq!(status, 400);
        assert_eq!(body["error"], "current password is incorrect");
    }

    let (_, account) = call(&db, id, "GET", "/api/auth/me", json!(null)).await;
    let (status, _) = change(json!({
        "current_password": "first-secret",
        "new_password": "second-secret",
    }))
    .await;
    assert_eq!(status, 200);

    for (password, expected) in [("first-secret", 401), ("second-secret", 400)] {
        let login = json!({ "email": account["email"], "password": password });
        let (status, _) = call(&db, id, "POST", "/api/auth/login", login).await;
        assert_eq!(status, expected, "{password}");
    }
}
