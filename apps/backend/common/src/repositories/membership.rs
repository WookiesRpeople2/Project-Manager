use sqlx::PgPool;
use uuid::Uuid;

use crate::vocabulary::MemberRole;

pub async fn member_role(
    db: &PgPool,
    project_id: Uuid,
    user_id: Uuid,
) -> Result<Option<MemberRole>, sqlx::Error> {
    sqlx::query_scalar("SELECT role FROM project_members WHERE project_id = $1 AND user_id = $2")
        .bind(project_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}
