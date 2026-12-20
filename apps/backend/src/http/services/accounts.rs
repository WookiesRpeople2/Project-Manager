use sea_orm::{
    sea_query::LockType, ColumnTrait, DatabaseConnection, EntityTrait, ModelTrait, QueryFilter,
    QueryOrder, QuerySelect, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{project_members, projects, users},
    error::{AppError, AppResult},
    vocabulary::MemberRole,
};

/// Deletes the user and the projects nobody else belongs to, and returns those projects' ids.
/// Refuses while a shared project would be left without an owner.
pub async fn delete_account(
    db: &DatabaseConnection,
    user_id: Uuid,
    confirmed_email: &str,
) -> AppResult<Vec<Uuid>> {
    let tx = db.begin().await?;
    let user = users::Entity::find_by_id(user_id)
        .one(&tx)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if user.email != confirmed_email.trim().to_lowercase() {
        return Err(AppError::BadRequest(
            "type your account email to confirm".into(),
        ));
    }

    let joined: Vec<Uuid> = project_members::Entity::find()
        .select_only()
        .column(project_members::Column::ProjectId)
        .filter(project_members::Column::UserId.eq(user_id))
        .into_tuple()
        .all(&tx)
        .await?;
    // Locked in id order, so co-owners leaving at once cannot both count on each other.
    let projects = projects::Entity::find()
        .filter(projects::Column::Id.is_in(joined))
        .order_by_asc(projects::Column::Id)
        .lock(LockType::Update)
        .all(&tx)
        .await?;
    let others = project_members::Entity::find()
        .filter(project_members::Column::ProjectId.is_in(projects.iter().map(|p| p.id)))
        .filter(project_members::Column::UserId.ne(user_id))
        .all(&tx)
        .await?;

    let mut unshared = Vec::new();
    let mut ownerless = Vec::new();
    for project in &projects {
        let mut members = others
            .iter()
            .filter(|member| member.project_id == project.id)
            .peekable();
        if members.peek().is_none() {
            unshared.push(project.id);
        } else if !members.any(|member| member.role == MemberRole::Owner) {
            ownerless.push(project.name.as_str());
        }
    }
    if !ownerless.is_empty() {
        return Err(AppError::BadRequest(format!(
            "make another member an owner in project settings first: {}",
            ownerless.join(", ")
        )));
    }

    projects::Entity::delete_many()
        .filter(projects::Column::Id.is_in(unshared.iter().copied()))
        .exec(&tx)
        .await?;
    user.delete(&tx).await?;
    tx.commit().await?;
    Ok(unshared)
}
