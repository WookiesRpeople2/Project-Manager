mod common;

use std::sync::{
    atomic::{AtomicI64, Ordering},
    Arc,
};

use chrono::{DateTime, Duration, Utc};
use common::{
    challenge, oauth, MemoryOAuthRepository, CALLBACK as CLAUDE_CALLBACK, ORIGIN, VERIFIER,
};
use project_manager::{
    error::AppResult,
    models::{ConnectedApp, OAuthAuthorizationRequest},
    repositories::oauth::{
        AuthorizationCode, CodeClaim, Grant, OAuthClient, OAuthRepository, Staleness,
    },
    services::oauth::{
        ClientRegistration, OAuth, OAuthError, OAuthErrorCode, RevocationRequest, TokenRequest,
    },
};
use url::Url;
use uuid::Uuid;

fn invalid_grant(description: &str) -> OAuthError {
    OAuthError::new(OAuthErrorCode::InvalidGrant, description)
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

fn clocked() -> (OAuth, Arc<AtomicI64>) {
    let offset = Arc::new(AtomicI64::new(0));
    let clock_offset = offset.clone();
    let oauth =
        OAuth::new(MemoryOAuthRepository::default(), ORIGIN).with_clock(Arc::new(move || {
            Utc::now() + Duration::seconds(clock_offset.load(Ordering::SeqCst))
        }));
    (oauth, offset)
}

fn refresh_request(client_id: &str, refresh_token: &str) -> TokenRequest {
    TokenRequest {
        grant_type: Some("refresh_token".into()),
        refresh_token: Some(refresh_token.into()),
        client_id: Some(client_id.into()),
        ..TokenRequest::default()
    }
}

fn revocation(client_id: &str, token: &str) -> RevocationRequest {
    RevocationRequest {
        token: Some(token.into()),
        client_id: Some(client_id.into()),
        ..RevocationRequest::default()
    }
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
async fn reusing_an_authorization_code_revokes_the_tokens_it_issued() {
    let (oauth, offset) = clocked();
    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;
    let tokens = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();

    offset.store(60 * 60, Ordering::SeqCst);
    oauth.sweep().await.unwrap();
    let error = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(
        error,
        invalid_grant("the code was already used; the authorization was revoked")
    );
    assert_eq!(
        oauth.authenticate(&tokens.access_token).await.unwrap(),
        None
    );
    let refresh = oauth
        .exchange(refresh_request(&client_id, &tokens.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(refresh.code, OAuthErrorCode::InvalidGrant);

    let again = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(again, invalid_grant("unknown or already used code"));
}

/// Delivers a replay of the code while the first redemption is between claiming the code
/// and storing its grant.
#[derive(Clone, Default)]
struct ReplayBeforeGrant(MemoryOAuthRepository);

#[async_trait::async_trait]
impl OAuthRepository for ReplayBeforeGrant {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()> {
        self.0.insert_client(client).await
    }
    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>> {
        self.0.client(id).await
    }
    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()> {
        self.0.insert_code(code).await
    }
    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim> {
        self.0.claim_code(code_hash, grant_id).await
    }
    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool> {
        self.0.revoke_code(code_hash).await?;
        self.0.insert_grant(grant, code_hash).await
    }
    async fn grant_by_access_token(&self, hash: &str) -> AppResult<Option<Grant>> {
        self.0.grant_by_access_token(hash).await
    }
    async fn grant_by_refresh_token(&self, hash: &str) -> AppResult<Option<Grant>> {
        self.0.grant_by_refresh_token(hash).await
    }
    async fn rotate_grant(&self, previous: &str, grant: &Grant) -> AppResult<bool> {
        self.0.rotate_grant(previous, grant).await
    }
    async fn delete_grant_by_previous_refresh_token(&self, hash: &str) -> AppResult<bool> {
        self.0.delete_grant_by_previous_refresh_token(hash).await
    }
    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool> {
        self.0.revoke_code(code_hash).await
    }
    async fn delete_client_grant_by_token(&self, client_id: &str, hash: &str) -> AppResult<bool> {
        self.0.delete_client_grant_by_token(client_id, hash).await
    }
    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>> {
        self.0.connected_apps(user_id, now).await
    }
    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        self.0.delete_user_grant(user_id, id).await
    }
    async fn delete_stale(&self, staleness: Staleness) -> AppResult<()> {
        self.0.delete_stale(staleness).await
    }
}

#[tokio::test]
async fn a_replay_during_the_first_redemption_stops_its_grant_from_being_stored() {
    let oauth = OAuth::new(ReplayBeforeGrant::default(), ORIGIN);
    let user = Uuid::new_v4();
    let (client_id, code) = approved_code(&oauth, user).await;

    let error = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap_err();
    assert_eq!(
        error,
        invalid_grant("the code was already used; the authorization was revoked")
    );
    assert!(oauth.connected_apps(user).await.unwrap().is_empty());
}

#[tokio::test]
async fn users_see_and_revoke_their_connected_apps() {
    let (oauth, offset) = clocked();
    let user = Uuid::new_v4();
    let someone_else = Uuid::new_v4();
    let (client_id, code) = approved_code(&oauth, user).await;
    let tokens = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();
    let other_token = common::access_token(&oauth, someone_else).await;

    let apps = oauth.connected_apps(user).await.unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].client_name, "Claude");
    assert_eq!(apps[0].last_refreshed_at, None);

    offset.store(10 * 60, Ordering::SeqCst);
    let refreshed = oauth
        .exchange(refresh_request(&client_id, &tokens.refresh_token))
        .await
        .unwrap();
    let apps = oauth.connected_apps(user).await.unwrap();
    assert_eq!(apps.len(), 1);
    let last_refresh = apps[0].last_refreshed_at.expect("a refresh time");
    assert!(last_refresh >= apps[0].connected_at + Duration::minutes(10));

    assert!(!oauth.disconnect(someone_else, apps[0].id).await.unwrap());
    assert_eq!(
        oauth.authenticate(&refreshed.access_token).await.unwrap(),
        Some(user)
    );
    assert!(oauth.disconnect(user, apps[0].id).await.unwrap());
    assert_eq!(
        oauth.authenticate(&refreshed.access_token).await.unwrap(),
        None
    );
    assert!(oauth.connected_apps(user).await.unwrap().is_empty());
    assert!(!oauth.disconnect(user, apps[0].id).await.unwrap());
    assert_eq!(
        oauth.authenticate(&other_token).await.unwrap(),
        Some(someone_else)
    );

    offset.store(31 * 24 * 60 * 60, Ordering::SeqCst);
    assert!(oauth.connected_apps(someone_else).await.unwrap().is_empty());
}

#[tokio::test]
async fn clients_revoke_their_own_tokens() {
    let oauth = oauth();
    let user = Uuid::new_v4();
    let (client_id, code) = approved_code(&oauth, user).await;
    let tokens = oauth
        .exchange(code_exchange(&client_id, &code))
        .await
        .unwrap();
    let (other_id, other_code) = approved_code(&oauth, user).await;
    let other = oauth
        .exchange(code_exchange(&other_id, &other_code))
        .await
        .unwrap();

    oauth
        .revoke(revocation(&client_id, &other.access_token))
        .await
        .unwrap();
    assert_eq!(
        oauth.authenticate(&other.access_token).await.unwrap(),
        Some(user)
    );
    oauth
        .revoke(revocation(&client_id, "pm_at_unknown"))
        .await
        .unwrap();

    oauth
        .revoke(revocation(&client_id, &tokens.refresh_token))
        .await
        .unwrap();
    assert_eq!(
        oauth.authenticate(&tokens.access_token).await.unwrap(),
        None
    );

    oauth
        .revoke(revocation(&other_id, &other.access_token))
        .await
        .unwrap();
    assert_eq!(oauth.authenticate(&other.access_token).await.unwrap(), None);
    let refresh = oauth
        .exchange(refresh_request(&other_id, &other.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(refresh.code, OAuthErrorCode::InvalidGrant);

    let mut missing = revocation(&client_id, "");
    missing.token = None;
    assert_eq!(
        oauth.revoke(missing).await.unwrap_err().code,
        OAuthErrorCode::InvalidRequest
    );
    assert_eq!(
        oauth
            .revoke(revocation("pmc_unknown", &other.access_token))
            .await
            .unwrap_err()
            .code,
        OAuthErrorCode::InvalidClient
    );
}

#[tokio::test]
async fn cleanup_forgets_clients_that_never_completed_a_flow() {
    let (oauth, offset) = clocked();
    let user = Uuid::new_v4();
    let abandoned = oauth
        .register(registration(&[CLAUDE_CALLBACK]))
        .await
        .unwrap();
    let (pending, _) = approved_code(&oauth, user).await;
    let (connected, code) = approved_code(&oauth, user).await;
    oauth
        .exchange(code_exchange(&connected, &code))
        .await
        .unwrap();

    oauth.sweep().await.unwrap();
    assert!(oauth
        .review(&authorization(&abandoned.client_id, CLAUDE_CALLBACK))
        .await
        .is_ok());

    offset.store(2 * 24 * 60 * 60, Ordering::SeqCst);
    oauth.sweep().await.unwrap();
    for client_id in [&abandoned.client_id, &pending] {
        assert!(oauth
            .review(&authorization(client_id, CLAUDE_CALLBACK))
            .await
            .is_err());
    }
    assert!(oauth
        .review(&authorization(&connected, CLAUDE_CALLBACK))
        .await
        .is_ok());
}

#[tokio::test]
async fn the_token_endpoint_checks_the_pkce_verifier_client_and_redirect() {
    let oauth = oauth();
    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;

    let mut wrong_verifier = code_exchange(&client_id, &code);
    wrong_verifier.code_verifier = Some("x".repeat(43));
    assert_eq!(
        oauth.exchange(wrong_verifier).await.unwrap_err(),
        invalid_grant("PKCE verification failed")
    );

    let (client_id, code) = approved_code(&oauth, Uuid::new_v4()).await;
    let mut wrong_redirect = code_exchange(&client_id, &code);
    wrong_redirect.redirect_uri = Some("https://evil.example/callback".into());
    assert_eq!(
        oauth.exchange(wrong_redirect).await.unwrap_err(),
        invalid_grant("redirect_uri does not match")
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
    assert_eq!(
        error,
        invalid_grant("the code was issued to another client")
    );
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
        "vscode://vscode.github-authentication/did-authenticate",
        "com.example.agent:/oauth/callback",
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
        "mailto:someone@example.com",
        "intent://callback#Intent;scheme=x;end",
        "myapp://callback",
        "not a url",
    ] {
        let error = oauth.register(registration(&[rejected])).await.unwrap_err();
        assert_eq!(error.code, OAuthErrorCode::InvalidRedirectUri, "{rejected}");
    }
    let error = oauth.register(registration(&[])).await.unwrap_err();
    assert_eq!(error.code, OAuthErrorCode::InvalidRedirectUri);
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
    assert_eq!(error.code, OAuthErrorCode::InvalidClient);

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

    let refresh = |token: &str| refresh_request(&client_id, token);
    let second = oauth.exchange(refresh(&first.refresh_token)).await.unwrap();
    assert_eq!(
        oauth.authenticate(&second.access_token).await.unwrap(),
        Some(user)
    );
    assert_eq!(oauth.authenticate(&first.access_token).await.unwrap(), None);

    let replay = oauth
        .exchange(refresh(&first.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(
        replay,
        invalid_grant("the refresh token was already used; the authorization was revoked")
    );
    assert_eq!(
        oauth.authenticate(&second.access_token).await.unwrap(),
        None
    );
    let after_revocation = oauth
        .exchange(refresh(&second.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(after_revocation.code, OAuthErrorCode::InvalidGrant);
}

#[tokio::test]
async fn expired_access_tokens_and_codes_are_rejected() {
    let (oauth, offset) = clocked();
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
    assert_eq!(error, invalid_grant("the code expired"));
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
