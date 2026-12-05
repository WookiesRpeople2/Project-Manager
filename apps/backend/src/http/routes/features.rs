use crate::http::ApiResult;
use axum::extract::{Path, State};
use sea_orm::{ColumnTrait, Condition, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::http::{
    entities::{features, set_some, update_where},
    error::AppError,
    events::ProjectEvent,
    models::{CreateFeatureRequest, Feature, OkResponse, UpdateFeatureRequest},
};
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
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
    let item = update_where(
        &state.db,
        features::ActiveModel {
            name: set_some(body.name),
            description: set_some(body.description),
            color: set_some(body.color),
            ..Default::default()
        },
        Condition::all()
            .add(features::Column::Id.eq(feature_id))
            .add(features::Column::ProjectId.eq(project_id)),
    )
    .await?
    .map(Feature::from)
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
    let res = features::Entity::delete_many()
        .filter(features::Column::Id.eq(feature_id))
        .filter(features::Column::ProjectId.eq(project_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(AppError::NotFound.into());
    }
    state
        .events
        .broadcast(project_id, ProjectEvent::FeatureDeleted { feature_id });
    Ok(Json(OkResponse { ok: true }))
}
