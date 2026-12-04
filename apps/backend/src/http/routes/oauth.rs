use axum::extract::State;

use crate::{
    error::{AppError, AppResult},
    http::auth::AuthUser,
    http::state::AppState,
    http::{Json, Query},
    models::{OAuthAuthorizationRequest, OAuthConsent, OAuthDecisionRequest, OAuthRedirect},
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
