mod common;

use std::sync::{
    atomic::{AtomicI64, Ordering},
    Arc,
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, Utc};
use common::{oauth, MemoryOAuthRepository, ORIGIN};
use project_manager::{
    models::OAuthAuthorizationRequest,
    services::oauth::{ClientRegistration, OAuth, TokenRequest},
};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

const VERIFIER: &str = "dBjftJeZ4CVP-mJ92K9pPC6OoiZ7c1XQfyXqrd8IuWa";
const CLAUDE_CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn registration(redirect_uris: &[&str]) -> ClientRegistration {
    ClientRegistration {
        client_name: Some("Claude".into()),
        redirect_uris: Some(redirect_uris.iter().map(|uri| uri.to_string()).collect()),
        token_endpoint_auth_method: None,
    }
}

fn authorization(client_id: &str, redirect_uri: &str) -> OAuthAuthorizationRequest {
    OAuthAuthorizationRequest {
        response_type: Some("code".into()),
        client_id: Some(client_id.into()),
        redirect_uri: Some(redirect_uri.into()),
        code_challenge: Some(challenge(VERIFIER)),
        code_challenge_method: Some("S256".into()),
        scope: Some("mcp".into()),
        state: Some("xyz".into()),
        resource: Some(format!("{ORIGIN}/api/mcp")),
    }
}

fn code_exchange(client_id: &str, code: &str) -> TokenRequest {
    TokenRequest {
        grant_type: Some("authorization_code".into()),
        code: Some(code.into()),
        redirect_uri: Some(CLAUDE_CALLBACK.into()),
        code_verifier: Some(VERIFIER.into()),
        client_id: Some(client_id.into()),
        resource: Some(format!("{ORIGIN}/api/mcp")),
        ..TokenRequest::default()
    }
}

fn query(url: &str, key: &str) -> Option<String> {
    Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
}

async fn approved_code(oauth: &OAuth, user: Uuid) -> (String, String) {
    let client = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();
    let redirect = oauth
        .decide(
            user,
            &authorization(&client.client_id, CLAUDE_CALLBACK),
            true,
        )
        .await
        .unwrap();
    (client.client_id, query(&redirect, "code").unwrap())
}

#[tokio::test]
async fn approved_authorization_issues_a_token_for_the_mcp_server() {
    let oauth = oauth();
    let user = Uuid::new_v4();
    let client = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();

    let consent = oauth
        .review(&authorization(&client.client_id, CLAUDE_CALLBACK))
        .await
        .unwrap();
    assert_eq!(consent.client_name, "Claude");
    assert_eq!(consent.redirect_uri, CLAUDE_CALLBACK);
    assert_eq!(consent.error_redirect, None);
    assert!(!consent.local_redirect);

    let redirect = oauth
        .decide(
            user,
            &authorization(&client.client_id, CLAUDE_CALLBACK),
            true,
        )
        .await
        .unwrap();
    assert!(redirect.starts_with(CLAUDE_CALLBACK));
    assert_eq!(query(&redirect, "state").as_deref(), Some("xyz"));
    assert_eq!(query(&redirect, "iss").as_deref(), Some(ORIGIN));

    let code = query(&redirect, "code").unwrap();
    let tokens = oauth
        .exchange(code_exchange(&client.client_id, &code))
        .await
        .unwrap();
    assert_eq!(tokens.token_type, "Bearer");
    assert_eq!(tokens.scope, "mcp");
    assert_eq!(
        oauth.authenticate(&tokens.access_token).await.unwrap(),
        Some(user)
    );
    assert_eq!(oauth.authenticate("pm_at_forged").await.unwrap(), None);
}

#[tokio::test]
async fn an_authorization_code_can_be_redeemed_only_once() {
    let oauth = oauth();
    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;

    oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();
    let error = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(error.error, "invalid_grant");
}

#[tokio::test]
async fn the_token_endpoint_checks_the_pkce_verifier_client_and_redirect() {
    let oauth = oauth();
    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;

    let mut wrong_verifier = code_exchange(&client_id, &code);
    wrong_verifier.code_verifier = Some("x".repeat(43));
    assert_eq!(
        oauth.exchange(wrong_verifier).await.unwrap_err().error,
        "invalid_grant"
    );

    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;
    let mut wrong_redirect = code_exchange(&client_id, &code);
    wrong_redirect.redirect_uri = Some("https://evil.example/callback".into());
    assert_eq!(
        oauth.exchange(wrong_redirect).await.unwrap_err().error,
        "invalid_grant"
    );

    let (_, code) = approved_code(&oauth, Uuid::new_v4()).await;
    let other = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();
    let error = oauth
        .exchange(code_exchange(&other.client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(error.error, "invalid_grant");
}

#[tokio::test]
async fn authorization_errors_that_cannot_be_trusted_are_shown_instead_of_redirected() {
    let oauth = oauth();
    let client = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();

    assert!(oauth
        .review(&authorization("pmc_unknown", CLAUDE_CALLBACK))
        .await
        .is_err());
    assert!(oauth
        .review(&authorization(
            &client.client_id,
            "https://evil.example/callback"
        ))
        .await
        .is_err());
    assert!(oauth
        .decide(
            Uuid::new_v4(),
            &authorization(&client.client_id, "https://evil.example/callback"),
            true
        )
        .await
        .is_err());
}

#[tokio::test]
async fn invalid_authorization_parameters_redirect_back_with_an_error() {
    let oauth = oauth();
    let client = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();

    let mut plain_pkce = authorization(&client.client_id, CLAUDE_CALLBACK);
    plain_pkce.code_challenge_method = Some("plain".into());
    let url = oauth
        .review(&plain_pkce)
        .await
        .unwrap()
        .error_redirect
        .unwrap();
    assert_eq!(query(&url, "error").as_deref(), Some("invalid_request"));
    assert_eq!(query(&url, "state").as_deref(), Some("xyz"));
    assert_eq!(query(&url, "iss").as_deref(), Some(ORIGIN));

    let mut other_resource = authorization(&client.client_id, CLAUDE_CALLBACK);
    other_resource.resource = Some("https://other.example/mcp".into());
    let url = oauth
        .review(&other_resource)
        .await
        .unwrap()
        .error_redirect
        .unwrap();
    assert_eq!(query(&url, "error").as_deref(), Some("invalid_target"));
    let refused = oauth
        .decide(Uuid::new_v4(), &other_resource, true)
        .await
        .unwrap();
    assert_eq!(query(&refused, "error").as_deref(), Some("invalid_target"));

    let denied = oauth
        .decide(
            Uuid::new_v4(),
            &authorization(&client.client_id, CLAUDE_CALLBACK),
            false,
        )
        .await
        .unwrap();
    assert_eq!(query(&denied, "error").as_deref(), Some("access_denied"));
    assert_eq!(query(&denied, "code"), None);
}

#[tokio::test]
async fn the_resource_indicator_is_compared_in_canonical_form() {
    let oauth = oauth();
    let client = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();
    for resource in [
        "https://PM.example.com/api/mcp/".to_string(),
        format!("{ORIGIN}/api/mcp"),
    ] {
        let mut request = authorization(&client.client_id, CLAUDE_CALLBACK);
        request.resource = Some(resource);
        assert_eq!(oauth.review(&request).await.unwrap().error_redirect, None);
    }
}

#[tokio::test]
async fn loopback_redirects_match_on_any_port() {
    let oauth = oauth();
    let client = oauth
        .register(registration(&["http://127.0.0.1/callback"]))
        .await
        .unwrap();

    let request = authorization(&client.client_id, "http://127.0.0.1:53682/callback");
    let consent = oauth.review(&request).await.unwrap();
    assert_eq!(consent.redirect_uri, "http://127.0.0.1:53682/callback");
    assert!(consent.local_redirect);

    let other_path = authorization(&client.client_id, "http://127.0.0.1:53682/other");
    assert!(oauth.review(&other_path).await.is_err());
}

#[tokio::test]
async fn registration_accepts_https_loopback_and_native_app_redirects_only() {
    let oauth = oauth();
    for accepted in [
        CLAUDE_CALLBACK,
        "http://localhost:3000/callback",
        "cursor://anysphere.cursor-retrieval/oauth/user-project-manager/callback",
    ] {
        assert!(
            oauth.register(registration(&[accepted])).await.is_ok(),
            "{accepted}"
        );
    }
    for rejected in [
        "http://attacker.example/callback",
        "https://claude.ai/callback#fragment",
        "javascript:alert(1)",
        "not a url",
    ] {
        let error = oauth.register(registration(&[rejected])).await.unwrap_err();
        assert_eq!(error.error, "invalid_redirect_uri", "{rejected}");
    }
    let error = oauth.register(registration(&[])).await.unwrap_err();
    assert_eq!(error.error, "invalid_redirect_uri");
}

#[tokio::test]
async fn confidential_clients_must_present_their_secret() {
    let oauth = oauth();
    let mut confidential = registration(&[CLAUDE_CALLBACK]);
    confidential.token_endpoint_auth_method = Some("client_secret_post".into());
    let client = oauth.register(confidential).await.unwrap();
    let secret = client.client_secret.clone().expect("a client secret");

    let redirect = oauth
        .decide(
            Uuid::new_v4(),
            &authorization(&client.client_id, CLAUDE_CALLBACK),
            true,
        )
        .await
        .unwrap();
    let code = query(&redirect, "code").unwrap();

    let error = oauth
        .exchange(code_exchange(&client.client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(error.error, "invalid_client");

    let mut with_secret = code_exchange(&client.client_id, &code);
    with_secret.client_secret = Some(secret);
    assert!(oauth.exchange(with_secret).await.is_ok());
}

#[tokio::test]
async fn refresh_tokens_rotate_and_cannot_be_replayed() {
    let oauth = oauth();
    let user = Uuid::new_v4();
    let (client_id, code) = approved_code(&oauth, user).await;
    let first = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();

    let refresh = |token: &str| TokenRequest {
        grant_type: Some("refresh_token".into()),
        refresh_token: Some(token.into()),
        client_id: Some(client_id.clone()),
        ..TokenRequest::default()
    };
    let second = oauth.exchange(refresh(&first.refresh_token)).await.unwrap();
    assert_ne!(second.refresh_token, first.refresh_token);
    assert_eq!(
        oauth.authenticate(&second.access_token).await.unwrap(),
        Some(user)
    );
    assert_eq!(oauth.authenticate(&first.access_token).await.unwrap(), None);

    let replay = oauth
        .exchange(refresh(&first.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(replay.error, "invalid_grant");
}

#[tokio::test]
async fn expired_access_tokens_and_codes_are_rejected() {
    let offset = Arc::new(AtomicI64::new(0));
    let clock_offset = offset.clone();
    let oauth =
        OAuth::new(MemoryOAuthRepository::default(), ORIGIN).with_clock(Arc::new(move || {
            Utc::now() + Duration::seconds(clock_offset.load(Ordering::SeqCst))
        }));
    let user = Uuid::new_v4();

    let (client_id, code) = approved_code(&oauth, user).await;
    let tokens = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();
    offset.store(2 * 60 * 60, Ordering::SeqCst);
    assert_eq!(
        oauth.authenticate(&tokens.access_token).await.unwrap(),
        None
    );

    let (client_id, code) = approved_code(&oauth, user).await;
    offset.store(3 * 60 * 60, Ordering::SeqCst);
    let error = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(error.error, "invalid_grant");
}

#[tokio::test]
async fn tokens_are_only_accepted_by_the_mcp_server_they_were_issued_for() {
    let shared = MemoryOAuthRepository::default();
    let issuing = OAuth::new(shared.clone(), ORIGIN);
    let other = OAuth::new(shared, "https://other.example.com");
    let user = Uuid::new_v4();

    let token = common::access_token(&issuing, user).await;
    assert_eq!(issuing.authenticate(&token).await.unwrap(), Some(user));
    assert_eq!(other.authenticate(&token).await.unwrap(), None);
}
