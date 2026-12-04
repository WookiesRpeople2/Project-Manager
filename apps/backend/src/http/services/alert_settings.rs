//! Stalled-task alert settings: only project owners may change them.

use std::sync::Arc;

use sea_orm::{
    sea_query::Expr, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect,
};
use uuid::Uuid;

use crate::http::{
    entities::projects,
    error::{AppError, AppResult},
    models::StalledTaskAlerts,
    services::projects::member_role,
    vocabulary::MemberRole,
};

/// What the alert settings service needs from storage. The database implements it;
/// tests swap in fakes.
#[async_trait::async_trait]
pub trait AlertSettingsRepository: Send + Sync {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>>;
    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32>;
    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()>;
}

#[async_trait::async_trait]
impl AlertSettingsRepository for DatabaseConnection {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
        member_role(self, project_id, user_id).await
    }

    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32> {
        projects::Entity::find_by_id(project_id)
            .select_only()
            .column(projects::Column::StalledTaskDays)
            .into_tuple()
            .one(self)
            .await?
            .ok_or(AppError::NotFound)
    }

    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()> {
        projects::Entity::update_many()
            .col_expr(projects::Column::StalledTaskDays, Expr::value(days))
            .filter(projects::Column::Id.eq(project_id))
            .exec(self)
            .await?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct AlertSettings {
    repository: Arc<dyn AlertSettingsRepository>,
}

impl AlertSettings {
    pub fn new(repository: impl AlertSettingsRepository + 'static) -> Self {
        Self {
            repository: Arc::new(repository),
        }
    }

    pub async fn get(&self, project_id: Uuid, user_id: Uuid) -> AppResult<StalledTaskAlerts> {
        if self
            .repository
            .member_role(project_id, user_id)
            .await?
            .is_none()
        {
            return Err(AppError::Forbidden);
        }
        let days_in_column = self.repository.stalled_task_days(project_id).await?;
        Ok(StalledTaskAlerts { days_in_column })
    }

    pub async fn save(
        &self,
        project_id: Uuid,
        user_id: Uuid,
        settings: StalledTaskAlerts,
    ) -> AppResult<StalledTaskAlerts> {
        if self.repository.member_role(project_id, user_id).await? != Some(MemberRole::Owner) {
            return Err(AppError::Forbidden);
        }
        if !(0..=30).contains(&settings.days_in_column) {
            return Err(AppError::BadRequest(
                "Stalled task threshold must be between 0 and 30 days".into(),
            ));
        }
        self.repository
            .set_stalled_task_days(project_id, settings.days_in_column)
            .await?;
        Ok(settings)
    }
}
