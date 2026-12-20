pub mod prelude;

pub mod board_columns;
pub mod commits;
pub mod document_attachments;
pub mod document_folders;
pub mod documents;
pub mod email_dispatches;
pub mod features;
pub mod oauth_authorization_codes;
pub mod oauth_clients;
pub mod oauth_grants;
pub mod project_discord_destinations;
pub mod project_integrations;
pub mod project_members;
pub mod project_repos;
pub mod projects;
pub mod roadmap_items;
pub mod sprint_objectives;
pub mod sprints;
pub mod task_comments;
pub mod task_commits;
pub mod task_documents;
pub mod task_features;
pub mod task_mockups;
pub mod task_notifications;
pub mod task_watchers;
pub mod tasks;
pub mod users;

use sea_orm::{
    ActiveModelTrait, ActiveValue, Condition, ConnectionTrait, DbErr, EntityTrait, QueryFilter,
    Value,
};

pub fn set_some<V: Into<Value>>(value: Option<V>) -> ActiveValue<V> {
    value.map_or(ActiveValue::NotSet, ActiveValue::Set)
}

pub async fn update_where<A>(
    db: &impl ConnectionTrait,
    changes: A,
    filter: Condition,
) -> Result<Option<<A::Entity as EntityTrait>::Model>, DbErr>
where
    A: ActiveModelTrait + Send,
{
    if !changes.is_changed() {
        return A::Entity::find().filter(filter).one(db).await;
    }
    Ok(A::Entity::update_many()
        .set(changes)
        .filter(filter)
        .exec_with_returning(db)
        .await?
        .into_iter()
        .next())
}
