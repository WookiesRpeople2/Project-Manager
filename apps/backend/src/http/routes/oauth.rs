use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::http::{
    error::AppError,
    models::{
        ConnectedApp, OAuthAuthorizationRequest, OAuthConsent, OAuthDecisionRequest, OAuthRedirect,
        OkResponse,
    },
};
use crate::{
    http::auth::AuthUser,
    http::state::AppState,
    http::{Json, Query},
};

use crate::mcp::oauth::service::InvalidAuthorization;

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
) -> ApiResult<Json<OAuthConsent>> {
    Ok(state
        .oauth
        .review(&request)
        .await
        .map(Json)
        .map_err(shown)?)
}

#[utoipa::path(post, path = "/api/oauth/consent", tag = "oauth")]
pub async fn decide_authorization(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OAuthDecisionRequest>,
) -> ApiResult<Json<OAuthRedirect>> {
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
) -> ApiResult<Json<Vec<ConnectedApp>>> {
    Ok(Json(state.oauth.connected_apps(user.id).await?))
}

#[utoipa::path(delete, path = "/api/oauth/connections/{connection_id}", tag = "oauth")]
pub async fn revoke_connected_app(
    State(state): State<AppState>,
    user: AuthUser,
    Path(connection_id): Path<Uuid>,
) -> ApiResult<Json<OkResponse>> {
    if !state.oauth.disconnect(user.id, connection_id).await? {
        return Err(AppError::NotFound.into());
    }
    Ok(Json(OkResponse { ok: true }))
}
