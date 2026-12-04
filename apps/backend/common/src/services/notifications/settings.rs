use std::sync::Arc;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::StalledTaskAlerts,
    vocabulary::MemberRole,
};

#[async_trait::async_trait]
pub trait AlertSettingsRepository: Send + Sync {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>>;
    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32>;
    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()>;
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
