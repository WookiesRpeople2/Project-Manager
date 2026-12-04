//! The OAuth flow as an MCP client (Claude, ChatGPT, Cursor) sees it over HTTP.

mod common;

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
    Router,
};
use common::{challenge, CALLBACK, ORIGIN, VERIFIER};
use project_manager::http::{auth, router};
use serde_json::{json, Value};
use tower::ServiceExt;
use url::Url;
use uuid::Uuid;

struct Reply {
    status: StatusCode,
    headers: header::HeaderMap,
    body: Value,
}

async fn send(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Reply {
        status,
        headers,
        body,
    }
}

fn app() -> Router {
    router::app().with_state(common::offline_state(common::oauth()))
}

fn get(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn an_unauthenticated_mcp_request_points_the_client_at_the_resource_metadata() {
    let reply = send(
        &app(),
        Request::post("/api/mcp")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let challenge = reply.headers[header::WWW_AUTHENTICATE].to_str().unwrap();
    assert!(challenge.starts_with("Bearer "), "{challenge}");
    assert!(
        challenge.contains(&format!(
            "resource_metadata=\"{ORIGIN}/.well-known/oauth-protected-resource/api/mcp\""
        )),
        "{challenge}"
    );
    assert!(challenge.contains("scope=\"mcp\""), "{challenge}");

    let reply = send(
        &app(),
        Request::post("/api/mcp")
            .header(header::AUTHORIZATION, "Bearer pm_at_unknown")
            .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let challenge = reply.headers[header::WWW_AUTHENTICATE].to_str().unwrap();
    assert!(challenge.contains("error=\"invalid_token\""), "{challenge}");
}

#[tokio::test]
async fn discovery_documents_describe_the_mcp_resource_and_its_authorization_server() {
    let app = app();
    for path in [
        "/.well-known/oauth-protected-resource/api/mcp",
        "/.well-known/oauth-protected-resource",
    ] {
        let reply = send(&app, get(path)).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(reply.body["resource"], format!("{ORIGIN}/api/mcp"));
        assert_eq!(reply.body["authorization_servers"], json!([ORIGIN]));
        assert_eq!(reply.body["scopes_supported"], json!(["mcp"]));
    }

    let metadata = send(&app, get("/.well-known/oauth-authorization-server"))
        .await
        .body;
    assert_eq!(metadata["issuer"], ORIGIN);
    assert_eq!(metadata["client_id_metadata_document_supported"], true);
    assert_eq!(
        metadata["authorization_endpoint"],
        format!("{ORIGIN}/oauth/authorize")
    );
    assert_eq!(
        metadata["token_endpoint"],
        format!("{ORIGIN}/api/oauth/token")
    );
    assert_eq!(
        metadata["registration_endpoint"],
        format!("{ORIGIN}/api/oauth/register")
    );
    assert_eq!(
        metadata["code_challenge_methods_supported"],
        json!(["S256"])
    );
    assert_eq!(
        metadata["authorization_response_iss_parameter_supported"],
        true
    );
}

#[tokio::test]
async fn a_client_registers_gets_consent_and_calls_mcp_with_the_issued_token() {
    let app = app();
    let login = auth::create_token(Uuid::nil(), common::JWT_SECRET).unwrap();

    let registered = send(
        &app,
        Request::post("/api/oauth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "client_name": "Claude",
                    "redirect_uris": [CALLBACK],
                    "grant_types": ["authorization_code", "refresh_token"],
                    "token_endpoint_auth_method": "client_secret_basic",
                })
                .to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(registered.status, StatusCode::CREATED);
    let client_id = registered.body["client_id"].as_str().unwrap().to_string();
    let client_secret = registered.body["client_secret"]
        .as_str()
        .unwrap()
        .to_string();

    let request = json!({
        "response_type": "code",
        "client_id": client_id,
        "redirect_uri": CALLBACK,
        "code_challenge": challenge(VERIFIER),
        "code_challenge_method": "S256",
        "scope": "mcp",
        "state": "abc",
        "resource": format!("{ORIGIN}/api/mcp"),
    });
    let mut consent_url = Url::parse("http://x/api/oauth/consent").unwrap();
    for (key, value) in request.as_object().unwrap() {
        consent_url
            .query_pairs_mut()
            .append_pair(key, value.as_str().unwrap());
    }
    let consent = send(
        &app,
        Request::get(&consent_url[url::Position::BeforePath..])
            .header(header::AUTHORIZATION, format!("Bearer {login}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(consent.status, StatusCode::OK);
    assert_eq!(consent.body["client_name"], "Claude");
    assert_eq!(consent.body["error_redirect"], Value::Null);

    let decision = send(
        &app,
        Request::post("/api/oauth/consent")
            .header(header::AUTHORIZATION, format!("Bearer {login}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "approve": true, "request": request }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(decision.status, StatusCode::OK);
    let redirect = Url::parse(decision.body["redirect_url"].as_str().unwrap()).unwrap();
    let code = redirect
        .query_pairs()
        .find(|(key, _)| key == "code")
        .unwrap()
        .1
        .into_owned();

    use base64::{engine::general_purpose::STANDARD, Engine};
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", &code)
        .append_pair("redirect_uri", CALLBACK)
        .append_pair("code_verifier", VERIFIER)
        .append_pair("resource", &format!("{ORIGIN}/api/mcp"))
        .finish();
    let tokens = send(
        &app,
        Request::post("/api/oauth/token")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(
                header::AUTHORIZATION,
                format!(
                    "Basic {}",
                    STANDARD.encode(format!("{client_id}:{client_secret}"))
                ),
            )
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert_eq!(tokens.status, StatusCode::OK, "{}", tokens.body);
    assert_eq!(tokens.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(tokens.body["token_type"], "Bearer");
    let access_token = tokens.body["access_token"].as_str().unwrap();

    let initialized = send(
        &app,
        Request::post("/api/mcp")
            .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(initialized.status, StatusCode::OK);
    assert_eq!(
        initialized.body["result"]["serverInfo"]["name"],
        "project-manager"
    );
}

#[tokio::test]
async fn token_errors_use_the_oauth_error_format() {
    let reply = send(
        &app(),
        Request::post("/api/oauth/token")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(
                "grant_type=authorization_code&client_id=pmc_unknown",
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.body["error"], "invalid_client");
    assert!(reply.body["error_description"].is_string());
    assert!(!reply.headers.contains_key(header::WWW_AUTHENTICATE));

    use base64::{engine::general_purpose::STANDARD, Engine};
    let basic = send(
        &app(),
        Request::post("/api/oauth/token")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(
                header::AUTHORIZATION,
                format!("Basic {}", STANDARD.encode("pmc_unknown:secret")),
            )
            .body(Body::from("grant_type=authorization_code"))
            .unwrap(),
    )
    .await;
    assert_eq!(basic.status, StatusCode::UNAUTHORIZED);
    assert_eq!(basic.headers[header::WWW_AUTHENTICATE], "Basic");
}

#[tokio::test]
async fn the_consent_api_requires_a_signed_in_user() {
    let reply = send(&app(), get("/api/oauth/consent?client_id=pmc_x")).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn mcp_clients_may_call_oauth_endpoints_cross_origin_but_not_the_app_api() {
    let app = app().layer(router::cors(ORIGIN.parse().unwrap()));
    let preflight = |path: &str| {
        Request::builder()
            .method(Method::OPTIONS)
            .uri(path)
            .header(header::ORIGIN, "https://inspector.example")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .body(Body::empty())
            .unwrap()
    };
    for path in [
        "/api/oauth/token",
        "/api/oauth/register",
        "/api/mcp",
        "/.well-known/oauth-authorization-server",
    ] {
        let reply = send(&app, preflight(path)).await;
        assert_eq!(
            reply.headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            "https://inspector.example",
            "{path}"
        );
    }
    for path in ["/api/oauth/consent", "/api/projects"] {
        let reply = send(&app, preflight(path)).await;
        assert!(
            !reply
                .headers
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            "{path}"
        );
    }
}
