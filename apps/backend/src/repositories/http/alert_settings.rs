use uuid::Uuid;

use crate::{
    error::AppResult, repositories::notifications::PgNotificationRepository, vocabulary::MemberRole,
};

#[async_trait::async_trait]
pub trait AlertSettingsRepository: Send + Sync {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>>;
    async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32>;
    async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()>;
}

#[async_trait::async_trait]
impl AlertSettingsRepository for PgNotificationRepository {
    async fn member_role(&self, project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
        Ok(crate::repositories::membership::member_role(&self.db, project_id, user_id).await?)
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
