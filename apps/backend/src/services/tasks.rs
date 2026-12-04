use crate::{
    error::AppResult,
    events::{ProjectEvent, ProjectEvents},
    models::{CreateTaskRequest, Task, UpdateTaskRequest},
    repositories::{discord_tasks, tasks},
    services::membership::require_member,
};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct Tasks {
    db: PgPool,
    events: ProjectEvents,
}

impl Tasks {
    pub fn new(db: PgPool, events: ProjectEvents) -> Self {
        Self { db, events }
    }

    pub async fn check_member(&self, user: Uuid, project: Uuid) -> AppResult<()> {
        require_member(&self.db, project, user).await?;
        Ok(())
    }

    pub async fn create(
        &self,
        user: Uuid,
        project: Uuid,
        body: CreateTaskRequest,
    ) -> AppResult<Task> {
        self.check_member(user, project).await?;
        let task = tasks::create(&self.db, project, body).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskCreated { task: task.clone() });
        Ok(task)
    }

    pub async fn get(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<Task> {
        self.check_member(user, project).await?;
        tasks::fetch_task(&self.db, project, id).await
    }

    pub async fn update(
        &self,
        user: Uuid,
        project: Uuid,
        id: Uuid,
        body: UpdateTaskRequest,
    ) -> AppResult<Task> {
        self.check_member(user, project).await?;
        let task = tasks::update(&self.db, project, id, body).await?;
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
        self.check_member(user, project).await?;
        let task = tasks::move_to_column(&self.db, project, id, column, position).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskMoved { task: task.clone() });
        Ok(task)
    }

    pub async fn delete(&self, user: Uuid, project: Uuid, id: Uuid) -> AppResult<()> {
        self.check_member(user, project).await?;
        tasks::delete(&self.db, project, id).await?;
        self.events
            .broadcast(project, ProjectEvent::TaskDeleted { task_id: id });
        Ok(())
    }

    pub(crate) async fn projects(
        &self,
        user_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(Uuid, String)>> {
        discord_tasks::projects(&self.db, user_id, query).await
    }

    pub(crate) async fn columns(
        &self,
        project_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(Uuid, String)>> {
        discord_tasks::columns(&self.db, project_id, query).await
    }

    pub(crate) async fn tasks(
        &self,
        project_id: Uuid,
        query: String,
    ) -> AppResult<Vec<(i32, String)>> {
        discord_tasks::tasks(&self.db, project_id, query).await
    }

    pub(crate) async fn linked_user(&self, discord_id: &str) -> AppResult<Uuid> {
        discord_tasks::linked_user(&self.db, discord_id).await
    }

    pub(crate) async fn active_sprint(&self, project_id: Uuid) -> AppResult<Option<Uuid>> {
        discord_tasks::active_sprint(&self.db, project_id).await
    }

    pub(crate) async fn task_id(&self, project_id: Uuid, number: i32) -> AppResult<Uuid> {
        discord_tasks::task_id(&self.db, project_id, number).await
    }

    pub(crate) async fn columns_named(
        &self,
        project_id: Uuid,
        name: &str,
    ) -> AppResult<Vec<(Uuid, bool)>> {
        discord_tasks::columns_named(&self.db, project_id, name).await
    }
}
