//! OAuth endpoints MCP clients call directly: discovery metadata (RFC 9728, RFC 8414),
//! dynamic client registration (RFC 7591), the token endpoint and token revocation (RFC 7009). They speak the
//! OAuth wire formats rather than the app's JSON API, so they stay out of OpenAPI.
//! The authorization endpoint itself is the SPA consent page at `/oauth/authorize`.

pub(crate) mod fetch;
pub mod service;
pub mod store;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use axum::{
    body::Bytes,
    extract::{rejection::FormRejection, State},
    http::{
        header::{AUTHORIZATION, CACHE_CONTROL, PRAGMA, WWW_AUTHENTICATE},
        HeaderMap, HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    routing::{get, post},
    Form, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;

use crate::mcp::oauth::service::{
    ClientRegistration, OAuth, OAuthError, OAuthErrorCode, RevocationRequest, TokenRequest,
    AUTH_METHODS, GRANT_TYPES, MCP_PATH, MCP_SCOPE, PROTECTED_RESOURCE_PATH,
};

pub const AUTHORIZE_PAGE: &str = "/oauth/authorize";
const AUTHORIZATION_SERVER: &str = "/.well-known/oauth-authorization-server";
const REGISTER: &str = "/api/oauth/register";
const TOKEN: &str = "/api/oauth/token";
const REVOKE: &str = "/api/oauth/revoke";

pub fn router(oauth: OAuth) -> Router {
    Router::new()
        .route(PROTECTED_RESOURCE_PATH, get(protected_resource))
        .route(
            &format!("{PROTECTED_RESOURCE_PATH}{MCP_PATH}"),
            get(protected_resource),
        )
        .route(AUTHORIZATION_SERVER, get(authorization_server))
        .route(REGISTER, post(register))
        .route(TOKEN, post(token))
        .route(REVOKE, post(revoke))
        .with_state(oauth)
}

/// Paths MCP clients call from arbitrary origins (browser-based clients such as the
/// MCP Inspector). None of them read cookies, so any origin may call them.
pub fn is_agent_path(path: &str) -> bool {
    path.starts_with("/.well-known/oauth-") || [REGISTER, TOKEN, REVOKE, MCP_PATH].contains(&path)
}

async fn protected_resource(State(oauth): State<OAuth>) -> Response {
    axum::Json(json!({
        "resource": oauth.resource(),
        "authorization_servers": [oauth.issuer()],
        "scopes_supported": [MCP_SCOPE],
        "bearer_methods_supported": ["header"],
        "resource_name": "Project Manager",
    }))
    .into_response()
}

async fn authorization_server(State(oauth): State<OAuth>) -> Response {
    let issuer = oauth.issuer();
    axum::Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}{AUTHORIZE_PAGE}"),
        "token_endpoint": format!("{issuer}{TOKEN}"),
        "client_id_metadata_document_supported": true,
        "registration_endpoint": format!("{issuer}{REGISTER}"),
        "revocation_endpoint": format!("{issuer}{REVOKE}"),
        "revocation_endpoint_auth_methods_supported": AUTH_METHODS,
        "scopes_supported": [MCP_SCOPE],
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": GRANT_TYPES,
        "token_endpoint_auth_methods_supported": AUTH_METHODS,
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
    }))
    .into_response()
}

fn no_store(status: StatusCode, body: serde_json::Value) -> Response {
    let mut response = (status, axum::Json(body)).into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

fn oauth_error(error: OAuthError) -> Response {
    let status = match error.code {
        OAuthErrorCode::InvalidClient => StatusCode::UNAUTHORIZED,
        OAuthErrorCode::ServerError => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    no_store(
        status,
        json!({ "error": error.code.as_str(), "error_description": error.description }),
    )
}

async fn register(State(oauth): State<OAuth>, body: Bytes) -> Response {
    let registration: ClientRegistration = match serde_json::from_slice(&body) {
        Ok(registration) => registration,
        Err(error) => {
            return oauth_error(OAuthError::new(
                OAuthErrorCode::InvalidClientMetadata,
                error.to_string(),
            ))
        }
    };
    match oauth.register(registration).await {
        Ok(client) => no_store(StatusCode::CREATED, json!(client)),
        Err(error) => oauth_error(error),
    }
}

async fn token(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
    form: Result<Form<TokenRequest>, FormRejection>,
) -> Response {
    let mut request = match form {
        Ok(Form(request)) => request,
        Err(rejection) => return invalid_form(rejection),
    };
    let used_basic =
        apply_basic_credentials(&headers, &mut request.client_id, &mut request.client_secret);
    match oauth.exchange(request).await {
        Ok(tokens) => no_store(StatusCode::OK, json!(tokens)),
        Err(error) => client_error(error, used_basic),
    }
}

async fn revoke(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
    form: Result<Form<RevocationRequest>, FormRejection>,
) -> Response {
    let mut request = match form {
        Ok(Form(request)) => request,
        Err(rejection) => return invalid_form(rejection),
    };
    let used_basic =
        apply_basic_credentials(&headers, &mut request.client_id, &mut request.client_secret);
    match oauth.revoke(request).await {
        Ok(()) => no_store(StatusCode::OK, json!({})),
        Err(error) => client_error(error, used_basic),
    }
}

fn invalid_form(rejection: FormRejection) -> Response {
    oauth_error(OAuthError::new(
        OAuthErrorCode::InvalidRequest,
        rejection.body_text(),
    ))
}

/// An OAuth error that challenges for Basic auth when the client authenticated with it.
fn client_error(error: OAuthError, used_basic: bool) -> Response {
    let invalid_client = error.code == OAuthErrorCode::InvalidClient;
    let mut response = oauth_error(error);
    if invalid_client && used_basic {
        response
            .headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Basic"));
    }
    response
}

/// Replaces form client credentials with `Authorization: Basic` ones when present, which
/// take precedence; returns whether Basic auth was used.
fn apply_basic_credentials(
    headers: &HeaderMap,
    client_id: &mut Option<String>,
    client_secret: &mut Option<String>,
) -> bool {
    let Some((id, secret)) = basic_credentials(headers) else {
        return false;
    };
    *client_id = Some(id);
    *client_secret = Some(secret);
    true
}

/// `Authorization: Basic` client credentials, each form-urlencoded (RFC 6749 §2.3.1).
fn basic_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let encoded = headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Basic ")?;
    let decoded = String::from_utf8(STANDARD.decode(encoded.trim()).ok()?).ok()?;
    let (id, secret) = decoded.split_once(':')?;
    let unescape = |value: &str| {
        url::form_urlencoded::parse(format!("v={value}").as_bytes())
            .next()
            .map(|(_, value)| value.into_owned())
    };
    Some((unescape(id)?, unescape(secret)?))
}
