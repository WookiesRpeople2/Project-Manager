use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{CreateFeatureRequest, Feature, OkResponse, UpdateFeatureRequest},
};

#[utoipa::path(get, path = "/api/projects/{project_id}/features", tag = "features")]
pub async fn list_features(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Feature>>> {
    Ok(Json(state.features.list(user.id, project_id).await?))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/features", tag = "features")]
pub async fn create_feature(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateFeatureRequest>,
) -> ApiResult<Json<Feature>> {
    Ok(Json(
        state.features.create(user.id, project_id, body).await?,
    ))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/features/{feature_id}",
    tag = "features"
)]
pub async fn update_feature(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateFeatureRequest>,
) -> ApiResult<Json<Feature>> {
    require_member(&state, project_id, user.id).await?;
    let item = sqlx::query_as::<_, Feature>(
        "UPDATE features SET
            name = COALESCE($3, name),
            description = COALESCE($4, description),
            color = COALESCE($5, color)
         WHERE id = $1 AND project_id = $2
         RETURNING id, project_id, name, description, color, created_at",
    )
    .bind(feature_id)
    .bind(project_id)
    .bind(body.name)
    .bind(body.description)
    .bind(body.color)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    state.events.broadcast(
        project_id,
        ProjectEvent::FeatureUpdated {
            feature: item.clone(),
        },
    );
    Ok(Json(item))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/features/{feature_id}",
    tag = "features"
)]
pub async fn delete_feature(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let res = sqlx::query("DELETE FROM features WHERE id = $1 AND project_id = $2")
        .bind(feature_id)
        .bind(project_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound.into());
    }
    state
        .events
        .broadcast(project_id, ProjectEvent::FeatureDeleted { feature_id });
    Ok(Json(OkResponse { ok: true }))
}
