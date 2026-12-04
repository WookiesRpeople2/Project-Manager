use axum::{
    extract::FromRequestParts,
    http::{
        header::{AUTHORIZATION, WWW_AUTHENTICATE},
        request::Parts,
        HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
};
use serde_json::json;
use uuid::Uuid;

use crate::http::services::oauth::{OAuth, MCP_SCOPE};

use super::McpState;
use crate::http::ApiError;

/// A user authenticated by an OAuth access token issued for the MCP endpoint.
/// Login tokens are not accepted: MCP servers must only accept tokens issued for them.
pub struct McpUser(pub Uuid);

impl FromRequestParts<McpState> for McpUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &McpState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim);
        let Some(token) = token else {
            return Err(challenge(&state.oauth, None));
        };
        match state.oauth.authenticate(token).await {
            Ok(Some(id)) => Ok(Self(id)),
            Ok(None) => Err(challenge(
                &state.oauth,
                Some("the access token is invalid or expired"),
            )),
            Err(error) => Err(ApiError(error).into_response()),
        }
    }
}

/// 401 with the RFC 9728 `WWW-Authenticate` challenge MCP clients use to find the
/// authorization server.
fn challenge(oauth: &OAuth, invalid_token: Option<&str>) -> Response {
    let mut value = format!(
        "Bearer resource_metadata=\"{}\", scope=\"{MCP_SCOPE}\"",
        oauth.resource_metadata_url()
    );
    if let Some(description) = invalid_token {
        value.push_str(&format!(
            ", error=\"invalid_token\", error_description=\"{description}\""
        ));
    }
    let mut response = (
        StatusCode::UNAUTHORIZED,
        axum::Json(json!({ "error": "unauthorized" })),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(WWW_AUTHENTICATE, value);
    }
    response
}
