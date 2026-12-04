use crate::http::ApiResult;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::http::models::StalledTaskAlerts;
use crate::{http::auth::AuthUser, http::state::AppState, http::Json};

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/stalled-task-alerts",
    tag = "notifications"
)]
pub async fn get_stalled_task_alerts(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<StalledTaskAlerts>> {
    Ok(Json(state.alert_settings.get(project_id, user.id).await?))
}

#[utoipa::path(
    put,
    path = "/api/projects/{project_id}/stalled-task-alerts",
    tag = "notifications"
)]
pub async fn save_stalled_task_alerts(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(settings): Json<StalledTaskAlerts>,
) -> ApiResult<Json<StalledTaskAlerts>> {
    Ok(Json(
        state
            .alert_settings
            .save(project_id, user.id, settings)
            .await?,
    ))
}
