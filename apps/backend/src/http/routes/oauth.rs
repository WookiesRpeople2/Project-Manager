use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    http::auth::AuthUser,
    http::state::AppState,
    http::{Json, Query},
    models::{
        ConnectedApp, OAuthAuthorizationRequest, OAuthConsent, OAuthDecisionRequest, OAuthRedirect,
        OkResponse,
    },
    services::oauth::InvalidAuthorization,
};

fn shown(InvalidAuthorization(message): InvalidAuthorization) -> AppError {
    AppError::BadRequest(message)
}

#[utoipa::path(
    get,
    path = "/api/oauth/consent",
    tag = "oauth",
    params(OAuthAuthorizationRequest)
)]
pub async fn review_authorization(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(request): Query<OAuthAuthorizationRequest>,
) -> AppResult<Json<OAuthConsent>> {
    state.oauth.review(&request).await.map(Json).map_err(shown)
}

#[utoipa::path(post, path = "/api/oauth/consent", tag = "oauth")]
pub async fn decide_authorization(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OAuthDecisionRequest>,
) -> AppResult<Json<OAuthRedirect>> {
    let redirect_url = state
        .oauth
        .decide(user.id, &body.request, body.approve)
        .await
        .map_err(shown)?;
    Ok(Json(OAuthRedirect { redirect_url }))
}

#[utoipa::path(get, path = "/api/oauth/connections", tag = "oauth")]
pub async fn list_connected_apps(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<ConnectedApp>>> {
    state.oauth.connected_apps(user.id).await.map(Json)
}

#[utoipa::path(delete, path = "/api/oauth/connections/{connection_id}", tag = "oauth")]
pub async fn revoke_connected_app(
    State(state): State<AppState>,
    user: AuthUser,
    Path(connection_id): Path<Uuid>,
) -> AppResult<Json<OkResponse>> {
    if !state.oauth.disconnect(user.id, connection_id).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(OkResponse { ok: true }))
}
