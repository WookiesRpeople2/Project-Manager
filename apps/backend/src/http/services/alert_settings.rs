//! Stalled-task alert settings: only project owners may change them.

use std::sync::Arc;

use uuid::Uuid;

use common::{
    error::{AppError, AppResult},
    models::StalledTaskAlerts,
    repositories::AlertSettingsRepository,
    vocabulary::MemberRole,
};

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
