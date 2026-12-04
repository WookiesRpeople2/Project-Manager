//! Composes the top-level modules into one server: the `http` REST API, then the
//! routes the `mcp` and `discord` integrations serve themselves.

use axum::{
    http::{header::WWW_AUTHENTICATE, HeaderName, HeaderValue},
    Router,
};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};

use crate::{
    discord,
    http::{router, state::AppState},
    mcp::{self, oauth, McpState},
};

pub fn router(state: AppState) -> Router {
    let mcp = McpState {
        oauth: state.oauth.clone(),
        projects: state.projects.clone(),
        features: state.features.clone(),
        sprints: state.sprints.clone(),
        tasks: state.tasks.clone(),
    };
    let discord = discord::router(state.tasks.clone(), state.discord.clone());
    let oauth = oauth::router(state.oauth.clone());
    router::app()
        .with_state(state)
        .merge(oauth)
        .merge(mcp::router(mcp))
        .merge(discord)
}

/// The web app may call every route; MCP clients may call the OAuth and MCP routes from any origin.
pub fn cors(frontend_origin: HeaderValue) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin, parts| {
            origin == frontend_origin || oauth::is_agent_path(parts.uri.path())
        }))
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([
            WWW_AUTHENTICATE,
            HeaderName::from_static("mcp-session-id"),
            HeaderName::from_static("mcp-protocol-version"),
        ])
}
