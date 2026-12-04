use axum::{
    extract::DefaultBodyLimit,
    http::{header::WWW_AUTHENTICATE, HeaderName, HeaderValue},
    routing::{get, post},
    Router,
};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use utoipa::{openapi::OpenApi as OpenApiDocument, OpenApi as _};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    http::oauth,
    http::openapi::{finalize, ApiDoc},
    http::routes,
    http::state::AppState,
    http::ws,
    http::MAX_UPLOAD_BYTES,
    services::oauth::MCP_PATH,
};

fn upload_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(routes::documents::upload_document))
        .routes(routes!(routes::doc_attachments::upload_attachment))
        .routes(routes!(routes::mockups::upload_mockup))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
}

fn documented_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(routes::auth::register))
        .routes(routes!(routes::auth::login))
        .routes(routes!(routes::auth::verify_email))
        .routes(routes!(routes::auth::resend_verification))
        .routes(routes!(routes::auth::current_user))
        .routes(routes!(routes::auth::request_magic_link))
        .routes(routes!(routes::auth::consume_magic_link))
        .routes(routes!(
            routes::oauth::review_authorization,
            routes::oauth::decide_authorization
        ))
        .routes(routes!(routes::oauth::list_connected_apps))
        .routes(routes!(routes::oauth::revoke_connected_app))
        .routes(routes!(
            routes::github_oauth::github_status,
            routes::github_oauth::github_start,
            routes::github_oauth::github_disconnect
        ))
        .routes(routes!(routes::github_oauth::github_callback))
        .routes(routes!(
            routes::discord_oauth::discord_status,
            routes::discord_oauth::discord_start,
            routes::discord_oauth::discord_disconnect
        ))
        .routes(routes!(routes::discord_oauth::discord_callback))
        .routes(routes!(
            routes::projects::list_projects,
            routes::projects::create_project
        ))
        .routes(routes!(
            routes::projects::get_project,
            routes::projects::update_project
        ))
        .routes(routes!(
            routes::projects::list_members,
            routes::projects::add_member
        ))
        .routes(routes!(routes::projects::create_column))
        .routes(routes!(
            routes::projects::update_column,
            routes::projects::delete_column
        ))
        .routes(routes!(
            routes::features::list_features,
            routes::features::create_feature
        ))
        .routes(routes!(
            routes::features::update_feature,
            routes::features::delete_feature
        ))
        .routes(routes!(
            routes::roadmap::list_roadmap_items,
            routes::roadmap::create_roadmap_item
        ))
        .routes(routes!(
            routes::roadmap::update_roadmap_item,
            routes::roadmap::delete_roadmap_item
        ))
        .routes(routes!(
            routes::sprints::list_sprints,
            routes::sprints::create_sprint
        ))
        .routes(routes!(
            routes::sprints::get_sprint,
            routes::sprints::update_sprint,
            routes::sprints::delete_sprint
        ))
        .routes(routes!(
            routes::sprints::get_sprint_automation,
            routes::sprints::save_sprint_automation
        ))
        .routes(routes!(
            routes::notifications::get_stalled_task_alerts,
            routes::notifications::save_stalled_task_alerts
        ))
        .routes(routes!(
            routes::integrations::get_integrations,
            routes::integrations::save_integrations
        ))
        .routes(routes!(routes::integrations::list_discord_guilds))
        .routes(routes!(routes::integrations::list_discord_channels))
        .routes(routes!(routes::integrations::list_discord_destinations))
        .routes(routes!(routes::sprints::start_sprint))
        .routes(routes!(routes::sprints::end_sprint))
        .routes(routes!(routes::sprints::create_objective))
        .routes(routes!(
            routes::sprints::update_objective,
            routes::sprints::delete_objective
        ))
        .routes(routes!(routes::tasks::create_task))
        .routes(routes!(
            routes::tasks::get_task,
            routes::tasks::update_task,
            routes::tasks::delete_task
        ))
        .routes(routes!(routes::tasks::move_task))
        .routes(routes!(
            routes::mockups::list_mockups,
            routes::mockups::create_iframe_mockup
        ))
        .routes(routes!(routes::mockups::delete_mockup))
        .routes(routes!(
            routes::repos::list_repos,
            routes::repos::create_repo
        ))
        .routes(routes!(
            routes::repos::update_repo,
            routes::repos::delete_repo
        ))
        .routes(routes!(routes::commits::list_commits))
        .routes(routes!(routes::commits::sync_commits))
        .routes(routes!(routes::commits::commit_counts))
        .routes(routes!(routes::commits::list_task_commits))
        .routes(routes!(
            routes::task_documents::list_task_documents,
            routes::task_documents::link_document
        ))
        .routes(routes!(routes::task_documents::unlink_document))
        .routes(routes!(
            routes::folders::list_folders,
            routes::folders::create_folder
        ))
        .routes(routes!(
            routes::folders::update_folder,
            routes::folders::delete_folder
        ))
        .routes(routes!(routes::documents::list_documents))
        .routes(routes!(routes::documents::create_text_document))
        .routes(routes!(routes::documents::export_documents_zip))
        .routes(routes!(
            routes::documents::update_document,
            routes::documents::delete_document
        ))
        .routes(routes!(routes::documents::toggle_pin))
        .routes(routes!(routes::documents::raw_document))
        .routes(routes!(routes::doc_attachments::list_attachments))
        .routes(routes!(routes::doc_attachments::delete_attachment))
        .routes(routes!(routes::doc_attachments::raw_attachment))
        .routes(routes!(routes::documents::raw_mockup))
        .merge(upload_routes())
}

pub fn app() -> Router<AppState> {
    let (router, _contract) = documented_routes().split_for_parts();
    router
        .route("/api/health", get(|| async { "ok" }))
        .route(MCP_PATH, post(super::mcp::handle))
        .route("/ws/projects/{project_id}", get(ws::ws_handler))
        .merge(oauth::routes())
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

pub fn contract() -> OpenApiDocument {
    finalize(documented_routes().into_openapi())
}
