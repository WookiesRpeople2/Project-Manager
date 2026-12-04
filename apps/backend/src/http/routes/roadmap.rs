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
    models::{CreateRoadmapItemRequest, OkResponse, RoadmapItem, UpdateRoadmapItemRequest},
    vocabulary::RoadmapStatus,
};

const ITEM_COLS: &str = "id, project_id, title, description, status, starts_on, ends_on, color, position, sprint_id, created_at";

#[utoipa::path(get, path = "/api/projects/{project_id}/roadmap", tag = "roadmap")]
pub async fn list_roadmap_items(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RoadmapItem>>> {
    require_member(&state, project_id, user.id).await?;
    let items = sqlx::query_as::<_, RoadmapItem>(&format!(
        "SELECT {ITEM_COLS} FROM roadmap_items
         WHERE project_id = $1
         ORDER BY position, created_at"
    ))
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(items))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/roadmap", tag = "roadmap")]
pub async fn create_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateRoadmapItemRequest>,
) -> ApiResult<Json<RoadmapItem>> {
    require_member(&state, project_id, user.id).await?;
    let title = body.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("title required".into()).into());
    }
    let status = body.status.unwrap_or(RoadmapStatus::Planned);
    let color = body
        .color
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or("#3ddc97");

    if let Some(sprint_id) = body.sprint_id {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM sprints WHERE id = $1 AND project_id = $2")
                .bind(sprint_id)
                .bind(project_id)
                .fetch_optional(&state.db)
                .await?;
        if ok.is_none() {
            return Err(AppError::BadRequest("sprint not found".into()).into());
        }
    }

    let max_pos: Option<(f64,)> = sqlx::query_as(
        "SELECT COALESCE(MAX(position), 0) FROM roadmap_items WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?;
    let position = max_pos.map(|(p,)| p + 1.0).unwrap_or(1.0);

    let item = sqlx::query_as::<_, RoadmapItem>(&format!(
        "INSERT INTO roadmap_items
            (project_id, title, description, status, starts_on, ends_on, color, position, sprint_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING {ITEM_COLS}"
    ))
    .bind(project_id)
    .bind(title)
    .bind(body.description.unwrap_or_default())
    .bind(status)
    .bind(body.starts_on)
    .bind(body.ends_on)
    .bind(color)
    .bind(position)
    .bind(body.sprint_id)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(item))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/roadmap/{item_id}",
    tag = "roadmap"
)]
pub async fn update_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, item_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateRoadmapItemRequest>,
) -> ApiResult<Json<RoadmapItem>> {
    require_member(&state, project_id, user.id).await?;

    let existing = sqlx::query_as::<_, RoadmapItem>(&format!(
        "SELECT {ITEM_COLS} FROM roadmap_items WHERE id = $1 AND project_id = $2"
    ))
    .bind(item_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(&existing.title);
    let description = body.description.as_deref().unwrap_or(&existing.description);
    let status = body.status.unwrap_or(existing.status);
    let color = body
        .color
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or(&existing.color);
    let position = body.position.unwrap_or(existing.position);
    let starts_on = match body.starts_on {
        Some(v) => v,
        None => existing.starts_on,
    };
    let ends_on = match body.ends_on {
        Some(v) => v,
        None => existing.ends_on,
    };
    let sprint_id = match body.sprint_id {
        Some(v) => v,
        None => existing.sprint_id,
    };

    if let Some(sid) = sprint_id {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM sprints WHERE id = $1 AND project_id = $2")
                .bind(sid)
                .bind(project_id)
                .fetch_optional(&state.db)
                .await?;
        if ok.is_none() {
            return Err(AppError::BadRequest("sprint not found".into()).into());
        }
    }

    let item = sqlx::query_as::<_, RoadmapItem>(&format!(
        "UPDATE roadmap_items SET
            title = $3,
            description = $4,
            status = $5,
            starts_on = $6,
            ends_on = $7,
            color = $8,
            position = $9,
            sprint_id = $10
         WHERE id = $1 AND project_id = $2
         RETURNING {ITEM_COLS}"
    ))
    .bind(item_id)
    .bind(project_id)
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(starts_on)
    .bind(ends_on)
    .bind(color)
    .bind(position)
    .bind(sprint_id)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(item))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/roadmap/{item_id}",
    tag = "roadmap"
)]
pub async fn delete_roadmap_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let res = sqlx::query("DELETE FROM roadmap_items WHERE id = $1 AND project_id = $2")
        .bind(item_id)
        .bind(project_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(Json(OkResponse { ok: true }))
}
