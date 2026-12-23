use std::{collections::HashMap, sync::Arc};

use chrono::Utc;
use sea_orm::{
    sea_query::{Expr, ExprTrait, Func},
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
};
use uuid::Uuid;

use crate::http::{
    entities::{
        board_columns, features, project_members, projects, sprints, task_features, tasks, users,
    },
    error::{AppError, AppResult},
    events::{ProjectEvent, ProjectEvents},
    models::{CreateTaskRequest, Task, UpdateTaskRequest},
    services::{projects::member_role, watchers},
    vocabulary::{MemberRole, SprintStatus, TaskPriority},
};

#[async_trait::async_trait]
pub trait TaskRepository: Send + Sync {
    async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>>;
    async fn create(&self, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task>;
    async fn fetch_task(&self, project_id: Uuid, task_id: Uuid) -> AppResult<Task>;
    async fn update(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task>;
    async fn move_to_column(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        column_id: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task>;
    async fn delete(&self, project_id: Uuid, task_id: Uuid) -> AppResult<()>;
    async fn changed(
        &self,
        actor: Uuid,
        before: Option<&Task>,
        after: Option<&Task>,
    ) -> AppResult<()>;
    async fn projects(&self, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>>;
    async fn columns(&self, project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>>;
    async fn tasks(&self, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>>;
    async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid>;
    async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>>;
    async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid>;
    async fn columns_named(&self, project_id: Uuid, name: &str) -> AppResult<Vec<(Uuid, bool)>>;
}

#[derive(Clone)]
pub struct Tasks {
    repository: Arc<dyn TaskRepository>,
    events: ProjectEvents,
}

impl Tasks {
    pub fn new(repository: impl TaskRepository + 'static, events: ProjectEvents) -> Self {
        Self {
            repository: Arc::new(repository),
            events,
        }
    }

    pub async fn member_role(&self, user: Uuid, project: Uuid) -> AppResult<MemberRole> {
        self.repository
            .member_role(project, user)
            .await?
            .ok_or(AppError::Forbidden)
    }

    pub async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        self.member_role(user, project).await?;
        Ok(())
    }

    pub async fn check_editor(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        if !self.member_role(user, project).await?.can_edit() {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }

    pub async fn create(
        &self,
        user: Uuid,
        project: Uuid,
        mut body: CreateTaskRequest,
    ) -> AppResult<Task> {
        self.check_editor(user, project).await?;
        if body.title.trim().is_empty() {
            return Err(AppError::BadRequest("title required".into()));
        }
        check_story_points(body.story_points)?;
        body.title = body.title.trim().to_owned();
        let task = self.repository.create(project, body).await?;
        self.record_change(user, None, Some(&task)).await;
        self.events
            .broadcast(project, ProjectEvent::TaskCreated { task: task.clone() });
        Ok(task)
    }

    pub async fn get(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<Task> {
        self.check_member(user, project).await?;
        self.repository.fetch_task(project, id).await
    }

    pub async fn update(
        &self,
        user: Uuid,
        project: Uuid,
        id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        self.check_editor(user, project).await?;
        check_story_points(body.story_points.flatten())?;
        let before = self.repository.fetch_task(project, id).await?;
        let task = self.repository.update(project, id, body).await?;
        self.record_change(user, Some(&before), Some(&task)).await;
        self.events
            .broadcast(project, ProjectEvent::TaskUpdated { task: task.clone() });
        Ok(task)
    }

    pub async fn move_to_column(
        &self,
        user: Uuid,
        project: Uuid,
        id: Uuid,
        column: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task> {
        self.check_editor(user, project).await?;
        let before = self.repository.fetch_task(project, id).await?;
        let task = self
            .repository
            .move_to_column(project, id, column, position)
            .await?;
        self.record_change(user, Some(&before), Some(&task)).await;
        self.events
            .broadcast(project, ProjectEvent::TaskMoved { task: task.clone() });
        Ok(task)
    }

    pub async fn delete(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<()> {
        self.check_editor(user, project).await?;
        let task = self.repository.fetch_task(project, id).await?;
        // Recorded first because deleting the task forgets who watched it.
        self.record_change(user, Some(&task), None).await;
        self.repository.delete(project, id).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskDeleted { task_id: id });
        Ok(())
    }

    async fn record_change(&self, actor: Uuid, before: Option<&Task>, after: Option<&Task>) {
        if let Err(error) = self.repository.changed(actor, before, after).await {
            tracing::error!("telling task watchers failed: {error}");
        }
    }

    pub async fn projects(&self, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        self.repository.projects(user_id, query).await
    }

    pub async fn columns(&self, project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        self.repository.columns(project_id, query).await
    }

    pub async fn tasks(&self, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>> {
        self.repository.tasks(project_id, query).await
    }

    pub async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid> {
        self.repository.linked_user(discord_id).await
    }

    pub async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>> {
        self.repository.active_sprint(project_id).await
    }

    pub async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid> {
        self.repository.task_id(project_id, number).await
    }

    pub async fn columns_named(
        &self,
        project_id: Uuid,
        name: &str,
    ) -> AppResult<Vec<(Uuid, bool)>> {
        self.repository.columns_named(project_id, name).await
    }
}

#[async_trait::async_trait]
impl TaskRepository for DatabaseConnection {
    async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>> {
        member_role(self, project, user).await
    }

    async fn create(&self, project_id: Uuid, body: CreateTaskRequest) -> AppResult<Task> {
        ensure_column(self, project_id, body.column_id).await?;
        let feature_ids = body.feature_ids.unwrap_or_default();
        ensure_features(self, project_id, &feature_ids).await?;
        ensure_assignee(self, project_id, body.assignee_id).await?;
        ensure_sprint(self, project_id, body.sprint_id).await?;
        let position = last_position(self, body.column_id).await?.unwrap_or(-1.0) + 1.0;
        let inserted = tasks::ActiveModel {
            project_id: Set(project_id),
            column_id: Set(body.column_id),
            assignee_id: Set(body.assignee_id),
            sprint_id: Set(body.sprint_id),
            title: Set(body.title),
            description: Set(body.description.unwrap_or_default()),
            position: Set(position),
            priority: Set(body.priority.unwrap_or(TaskPriority::Medium)),
            story_points: Set(body.story_points),
            hidden_fields: Set(body.hidden_fields.unwrap_or_default()),
            ..Default::default()
        }
        .insert(self)
        .await?;
        replace_features(self, inserted.id, &feature_ids).await?;
        self.fetch_task(project_id, inserted.id).await
    }

    async fn fetch_task(&self, project_id: Uuid, task_id: Uuid) -> AppResult<Task> {
        let mut task = Task::from(find_task(self, project_id, task_id).await?);
        attach_feature_ids(self, std::slice::from_mut(&mut task)).await?;
        Ok(task)
    }

    async fn update(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        ensure_assignee(self, project_id, body.assignee_id.flatten()).await?;
        ensure_sprint(self, project_id, body.sprint_id.flatten()).await?;
        if let Some(feature_ids) = &body.feature_ids {
            ensure_features(self, project_id, feature_ids).await?;
        }
        let current = find_task(self, project_id, task_id).await?;
        let previous_column = current.column_id;
        let mut task = current.into_active_model();
        let now = Utc::now();
        if let Some(title) = body.title {
            task.title = Set(title);
        }
        if let Some(description) = body.description {
            task.description = Set(description);
        }
        if let Some(priority) = body.priority {
            task.priority = Set(priority);
        }
        if let Some(story_points) = body.story_points {
            task.story_points = Set(story_points);
        }
        if let Some(hidden_fields) = body.hidden_fields {
            task.hidden_fields = Set(hidden_fields);
        }
        if let Some(spec) = body.spec {
            task.spec = Set(spec);
        }
        if let Some(column) = body.column_id {
            if column != previous_column {
                task.column_entered_at = Set(now);
            }
            task.column_id = Set(column);
        }
        if let Some(assignee) = body.assignee_id {
            task.assignee_id = Set(assignee);
        }
        if let Some(sprint) = body.sprint_id {
            task.sprint_id = Set(sprint);
        }
        task.updated_at = Set(now);
        task.update(self).await?;
        if let Some(feature_ids) = body.feature_ids {
            replace_features(self, task_id, &feature_ids).await?;
        }
        self.fetch_task(project_id, task_id).await
    }

    async fn move_to_column(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        column_id: Uuid,
        position: Option<f64>,
    ) -> AppResult<Task> {
        ensure_column(self, project_id, column_id).await?;
        if let Some(current) = tasks::Entity::find_by_id(task_id)
            .filter(tasks::Column::ProjectId.eq(project_id))
            .one(self)
            .await?
        {
            let position = match position {
                Some(position) => position,
                None => last_position(self, column_id)
                    .await?
                    .map_or(0.0, |last| last + 1.0),
            };
            let now = Utc::now();
            let entered = current.column_id != column_id;
            let mut task = current.into_active_model();
            task.column_id = Set(column_id);
            task.position = Set(position);
            task.updated_at = Set(now);
            if entered {
                task.column_entered_at = Set(now);
            }
            task.update(self).await?;
        }
        self.fetch_task(project_id, task_id).await
    }

    async fn delete(&self, project_id: Uuid, task_id: Uuid) -> AppResult<()> {
        let deleted = tasks::Entity::delete_many()
            .filter(tasks::Column::Id.eq(task_id))
            .filter(tasks::Column::ProjectId.eq(project_id))
            .exec(self)
            .await?;
        if deleted.rows_affected == 0 {
            return Err(AppError::NotFound);
        }
        Ok(())
    }

    async fn changed(
        &self,
        actor: Uuid,
        before: Option<&Task>,
        after: Option<&Task>,
    ) -> AppResult<()> {
        watchers::task_changed(self, actor, before, after).await
    }

    async fn projects(&self, user_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        Ok(projects::Entity::find()
            .select_only()
            .columns([projects::Column::Id, projects::Column::Name])
            .inner_join(project_members::Entity)
            .filter(project_members::Column::UserId.eq(user_id))
            .filter(contains(
                Expr::col((projects::Entity, projects::Column::Name)),
                &query,
            ))
            .order_by_asc(Func::lower(Expr::col((
                projects::Entity,
                projects::Column::Name,
            ))))
            .order_by_asc(projects::Column::Id)
            .limit(25)
            .into_tuple()
            .all(self)
            .await?)
    }

    async fn columns(&self, project_id: Uuid, query: String) -> AppResult<Vec<(Uuid, String)>> {
        Ok(board_columns::Entity::find()
            .select_only()
            .columns([board_columns::Column::Id, board_columns::Column::Name])
            .filter(board_columns::Column::ProjectId.eq(project_id))
            .filter(contains(Expr::col(board_columns::Column::Name), &query))
            .order_by_asc(board_columns::Column::Position)
            .order_by_asc(board_columns::Column::Id)
            .limit(25)
            .into_tuple()
            .all(self)
            .await?)
    }

    async fn tasks(&self, project_id: Uuid, query: String) -> AppResult<Vec<(i32, String)>> {
        let number = strip_task_prefix(&query).to_owned();
        Ok(tasks::Entity::find()
            .select_only()
            .columns([tasks::Column::TaskNumber, tasks::Column::Title])
            .filter(tasks::Column::ProjectId.eq(project_id))
            .filter(tasks::Column::TaskNumber.gt(0))
            .filter(
                contains(Expr::col(tasks::Column::Title), &query).or(Expr::cust_with_values(
                    "starts_with(task_number::text, $1)",
                    [number],
                )),
            )
            .order_by_desc(tasks::Column::TaskNumber)
            .limit(25)
            .into_tuple()
            .all(self)
            .await?)
    }

    async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid> {
        users::Entity::find()
            .select_only()
            .column(users::Column::Id)
            .filter(users::Column::DiscordId.eq(discord_id))
            .into_tuple()
            .one(self)
            .await?
            .ok_or(AppError::Unauthorized)
    }

    async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>> {
        Ok(sprints::Entity::find()
            .select_only()
            .column(sprints::Column::Id)
            .filter(sprints::Column::ProjectId.eq(project_id))
            .filter(sprints::Column::Status.eq(SprintStatus::Active))
            .into_tuple()
            .one(self)
            .await?)
    }

    async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid> {
        tasks::Entity::find()
            .select_only()
            .column(tasks::Column::Id)
            .filter(tasks::Column::ProjectId.eq(project_id))
            .filter(tasks::Column::TaskNumber.eq(number))
            .into_tuple()
            .one(self)
            .await?
            .ok_or(AppError::NotFound)
    }

    async fn columns_named(&self, project_id: Uuid, name: &str) -> AppResult<Vec<(Uuid, bool)>> {
        let query = board_columns::Entity::find()
            .select_only()
            .column(board_columns::Column::Id)
            .column_as(board_columns::Column::Name.eq(name), "exact")
            .filter(board_columns::Column::ProjectId.eq(project_id));
        let query = match Uuid::parse_str(name) {
            Ok(id) => query.filter(board_columns::Column::Id.eq(id)),
            Err(_) => query.filter(
                Func::lower(Expr::col(board_columns::Column::Name)).eq(name.to_lowercase()),
            ),
        };
        Ok(query
            .order_by_desc(Expr::col("exact"))
            .limit(2)
            .into_tuple()
            .all(self)
            .await?)
    }
}

/// Leaves `12` from `TASK-12`, `#12` or `12`.
pub fn strip_task_prefix(key: &str) -> &str {
    match key.split_at_checked("TASK-".len()) {
        Some((prefix, number)) if prefix.eq_ignore_ascii_case("TASK-") => number,
        _ => key.trim_start_matches('#'),
    }
}

pub async fn attach_feature_ids(db: &impl ConnectionTrait, tasks: &mut [Task]) -> AppResult<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    let rows: Vec<(Uuid, Uuid)> = task_features::Entity::find()
        .select_only()
        .columns([
            task_features::Column::TaskId,
            task_features::Column::FeatureId,
        ])
        .inner_join(features::Entity)
        .filter(task_features::Column::TaskId.is_in(tasks.iter().map(|task| task.id)))
        .order_by_asc(features::Column::CreatedAt)
        .into_tuple()
        .all(db)
        .await?;
    let mut by_task: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (task, feature) in rows {
        by_task.entry(task).or_default().push(feature);
    }
    for task in tasks.iter_mut() {
        task.feature_ids = by_task.remove(&task.id).unwrap_or_default();
    }
    Ok(())
}

fn contains(column: Expr, query: &str) -> Expr {
    Expr::cust_with_exprs(
        "strpos(lower($1), lower($2)) > 0",
        [column, Expr::val(query)],
    )
}

pub async fn find_task(
    db: &impl ConnectionTrait,
    project: Uuid,
    task: Uuid,
) -> AppResult<tasks::Model> {
    tasks::Entity::find_by_id(task)
        .filter(tasks::Column::ProjectId.eq(project))
        .one(db)
        .await?
        .ok_or(AppError::NotFound)
}

async fn last_position(db: &impl ConnectionTrait, column: Uuid) -> AppResult<Option<f64>> {
    Ok(tasks::Entity::find()
        .select_only()
        .expr(Expr::col(tasks::Column::Position).max())
        .filter(tasks::Column::ColumnId.eq(column))
        .into_tuple::<Option<f64>>()
        .one(db)
        .await?
        .flatten())
}

async fn ensure_assignee(
    db: &impl ConnectionTrait,
    project: Uuid,
    assignee: Option<Uuid>,
) -> AppResult<()> {
    let Some(assignee) = assignee else {
        return Ok(());
    };
    if member_role(db, project, assignee).await?.is_none() {
        return Err(AppError::BadRequest(
            "assignee must be a project member".into(),
        ));
    }
    Ok(())
}

async fn ensure_features(
    db: &impl ConnectionTrait,
    project: Uuid,
    feature_ids: &[Uuid],
) -> AppResult<()> {
    if feature_ids.is_empty() {
        return Ok(());
    }
    let found = features::Entity::find()
        .filter(features::Column::ProjectId.eq(project))
        .filter(features::Column::Id.is_in(feature_ids.iter().copied()))
        .count(db)
        .await?;
    if found as usize != feature_ids.len() {
        return Err(AppError::BadRequest("invalid feature".into()));
    }
    Ok(())
}

async fn ensure_sprint(
    db: &impl ConnectionTrait,
    project: Uuid,
    sprint: Option<Uuid>,
) -> AppResult<()> {
    let Some(sprint) = sprint else {
        return Ok(());
    };
    let found = sprints::Entity::find_by_id(sprint)
        .filter(sprints::Column::ProjectId.eq(project))
        .count(db)
        .await?;
    if found == 0 {
        return Err(AppError::BadRequest("invalid sprint".into()));
    }
    Ok(())
}

async fn ensure_column(db: &impl ConnectionTrait, project: Uuid, column: Uuid) -> AppResult<()> {
    let found = board_columns::Entity::find_by_id(column)
        .filter(board_columns::Column::ProjectId.eq(project))
        .count(db)
        .await?;
    if found == 0 {
        return Err(AppError::BadRequest("invalid column".into()));
    }
    Ok(())
}

async fn replace_features(
    db: &impl ConnectionTrait,
    task: Uuid,
    feature_ids: &[Uuid],
) -> AppResult<()> {
    task_features::Entity::delete_many()
        .filter(task_features::Column::TaskId.eq(task))
        .exec(db)
        .await?;
    if feature_ids.is_empty() {
        return Ok(());
    }
    task_features::Entity::insert_many(feature_ids.iter().map(|feature| {
        task_features::ActiveModel {
            task_id: Set(task),
            feature_id: Set(*feature),
        }
    }))
    .on_conflict_do_nothing()
    .exec(db)
    .await?;
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
impl Tasks {
    pub fn closed() -> Self {
        Self::new(ClosedRepository, ProjectEvents::default())
    }
}

#[cfg(any(test, feature = "testing"))]
struct ClosedRepository;

#[cfg(any(test, feature = "testing"))]
#[async_trait::async_trait]
impl TaskRepository for ClosedRepository {
    async fn member_role(&self, _: Uuid, _: Uuid) -> AppResult<Option<MemberRole>> {
        unreachable!("task repository unused")
    }

    async fn create(&self, _: Uuid, _: CreateTaskRequest) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn fetch_task(&self, _: Uuid, _: Uuid) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn update(&self, _: Uuid, _: Uuid, _: UpdateTaskRequest) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn move_to_column(&self, _: Uuid, _: Uuid, _: Uuid, _: Option<f64>) -> AppResult<Task> {
        unreachable!("task repository unused")
    }

    async fn delete(&self, _: Uuid, _: Uuid) -> AppResult<()> {
        unreachable!("task repository unused")
    }

    async fn changed(&self, _: Uuid, _: Option<&Task>, _: Option<&Task>) -> AppResult<()> {
        unreachable!("task repository unused")
    }

    async fn projects(&self, _: Uuid, _: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("task repository unused")
    }

    async fn columns(&self, _: Uuid, _: String) -> AppResult<Vec<(Uuid, String)>> {
        unreachable!("task repository unused")
    }

    async fn tasks(&self, _: Uuid, _: String) -> AppResult<Vec<(i32, String)>> {
        unreachable!("task repository unused")
    }

    async fn linked_user(&self, _: &str) -> AppResult<Uuid> {
        unreachable!("task repository unused")
    }

    async fn active_sprint(&self, _: Uuid) -> AppResult<Option<Uuid>> {
        unreachable!("task repository unused")
    }

    async fn task_id(&self, _: Uuid, _: i32) -> AppResult<Uuid> {
        unreachable!("task repository unused")
    }

    async fn columns_named(&self, _: Uuid, _: &str) -> AppResult<Vec<(Uuid, bool)>> {
        unreachable!("task repository unused")
    }
}

fn check_story_points(points: Option<i32>) -> AppResult<()> {
    if points.is_some_and(|points| !(0..=100).contains(&points)) {
        return Err(AppError::BadRequest(
            "story points must be between 0 and 100".into(),
        ));
    }
    Ok(())
}
