use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    repositories::membership::member_role,
    vocabulary::MemberRole,
};

pub async fn require_member(db: &PgPool, project_id: Uuid, user_id: Uuid) -> AppResult<MemberRole> {
    member_role(db, project_id, user_id)
        .await?
        .ok_or(AppError::Forbidden)
}
