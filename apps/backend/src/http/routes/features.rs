use axum::extract::{Path, State};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    events::ProjectEvent,
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::Json,
    models::{Feature, OkResponse},
};

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFeatureRequest {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFeatureRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
}

#[utoipa::path(get, path = "/api/projects/{project_id}/features", tag = "features")]
pub async fn list_features(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> AppResult<Json<Vec<Feature>>> {
    Ok(Json(project_features(&state, &user, project_id).await?))
}

/// Features of a project the user is a member of.
pub async fn project_features(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
) -> AppResult<Vec<Feature>> {
    require_member(state, project_id, user.id).await?;
    let items = sqlx::query_as::<_, Feature>(
        "SELECT id, project_id, name, description, color, created_at
         FROM features WHERE project_id = $1 ORDER BY created_at",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(items)
}

#[utoipa::path(post, path = "/api/projects/{project_id}/features", tag = "features")]
pub async fn create_feature(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateFeatureRequest>,
) -> AppResult<Json<Feature>> {
    Ok(Json(insert_feature(&state, &user, project_id, body).await?))
}

/// Creates a feature for a project member and broadcasts it.
pub async fn insert_feature(
    state: &AppState,
    user: &AuthUser,
    project_id: Uuid,
    body: CreateFeatureRequest,
) -> AppResult<Feature> {
    require_member(state, project_id, user.id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()));
    }
    let color = body.color.unwrap_or_else(|| "#0D9488".into());
    let item = sqlx::query_as::<_, Feature>(
        "INSERT INTO features (project_id, name, description, color)
         VALUES ($1, $2, $3, $4)
         RETURNING id, project_id, name, description, color, created_at",
    )
    .bind(project_id)
    .bind(name)
    .bind(body.description.unwrap_or_default())
    .bind(color)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::FeatureCreated {
            feature: item.clone(),
        },
    );
    Ok(item)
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
) -> AppResult<Json<Feature>> {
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
) -> AppResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let res = sqlx::query("DELETE FROM features WHERE id = $1 AND project_id = $2")
        .bind(feature_id)
        .bind(project_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    state
        .events
        .broadcast(project_id, ProjectEvent::FeatureDeleted { feature_id });
    Ok(Json(OkResponse { ok: true }))
}
