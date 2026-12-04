use common::{
    error::AppResult, repositories::membership::member_role,
    services::notifications::settings::AlertSettingsRepository, vocabulary::MemberRole,
};
use uuid::Uuid;

common::repository! {
    /// Stalled-task alert settings, stored on the project row.
    pub struct PgAlertSettingsRepository;

    #[async_trait::async_trait]
    impl AlertSettingsRepository {
        fn member_role(project_id: Uuid, user_id: Uuid) -> AppResult<Option<MemberRole>> {
            |db| Ok(member_role(db, project_id, user_id).await?)
        }

        fn stalled_task_days(project_id: Uuid) -> AppResult<i32> {
            query_scalar fetch_one "SELECT stalled_task_days FROM projects WHERE id = $1"
        }

        fn set_stalled_task_days(project_id: Uuid, days: i32) -> AppResult<()> {
            query execute "UPDATE projects SET stalled_task_days = $2 WHERE id = $1"
        }
    }
}
