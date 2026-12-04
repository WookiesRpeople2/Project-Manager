use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppResult, repositories::membership::member_role,
    services::notifications::settings::AlertSettingsRepository, vocabulary::MemberRole,
};

#[derive(Clone)]
pub struct PgAlertSettingsRepository {
    db: PgPool,
}

impl PgAlertSettingsRepository {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

#[async_trait::async_trait]
impl AlertSettingsRepository for PgAlertSettingsRepository {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
        Ok(member_role(&self.db, project_id, user_id).await?)
    }

    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32> {
        Ok(
            sqlx::query_scalar("SELECT stalled_task_days FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_one(&self.db)
                .await?,
        )
    }

    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()> {
        sqlx::query("UPDATE projects SET stalled_task_days = $2 WHERE id = $1")
            .bind(project_id)
            .bind(days)
            .execute(&self.db)
            .await?;
        Ok(())
    }
}
