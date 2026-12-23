use uuid::Uuid;

use crate::http::{
    error::{AppError, AppResult},
    models::{CreateTaskRequest, UpdateTaskRequest},
    services::tasks::{strip_task_prefix, Tasks},
};

use super::command::{Command, Subcommand};

pub(super) async fn execute(
    tasks: &Tasks,
    discord_id: &str,
    command: Command,
) -> AppResult<String> {
    let user_id = tasks.linked_user(discord_id).await?;
    let command = command.task_subcommand()?;
    let project_id = Uuid::parse_str(command.required_text("project")?)
        .map_err(|_| AppError::BadRequest("Choose a project from the suggestions.".into()))?;
    tasks.check_member(user_id, project_id).await?;

    match command.name.as_str() {
        "create" => {
            let sprint_id: Uuid = tasks.active_sprint(project_id).await?.ok_or_else(|| {
                AppError::BadRequest("Start a sprint on the project board first.".into())
            })?;
            let body = CreateTaskRequest {
                title: command.required_text("title")?.to_owned(),
                description: command.text("description").map(str::to_owned),
                column_id: column_id(tasks, project_id, command.required_text("column")?).await?,
                priority: None,
                story_points: None,
                hidden_fields: None,
                feature_ids: None,
                assignee_id: None,
                sprint_id: Some(sprint_id),
            };
            let task = tasks.create(user_id, project_id, body).await?;
            Ok(format!("Created TASK-{}.", task.task_number))
        }
        "edit" => {
            let title = command
                .text("title")
                .map(|_| command.required_text("title").map(str::to_owned))
                .transpose()?;
            let description = command.text("description").map(str::to_owned);
            if title.is_none() && description.is_none() {
                return Err(AppError::BadRequest(
                    "Enter a title or description to edit.".into(),
                ));
            }
            let task_id = task_id(tasks, project_id, command).await?;
            let body = UpdateTaskRequest {
                title,
                description,
                priority: None,
                story_points: None,
                hidden_fields: None,
                spec: None,
                column_id: None,
                feature_ids: None,
                assignee_id: None,
                sprint_id: None,
            };
            let task = tasks.update(user_id, project_id, task_id, body).await?;
            Ok(format!("Updated TASK-{}.", task.task_number))
        }
        "move" => {
            let task_id = task_id(tasks, project_id, command).await?;
            let column_id = column_id(tasks, project_id, command.required_text("column")?).await?;
            let task = tasks
                .move_to_column(user_id, project_id, task_id, column_id, None)
                .await?;
            Ok(format!("Moved TASK-{}.", task.task_number))
        }
        _ => Err(AppError::BadRequest("Unknown task command.".into())),
    }
}

async fn task_id(tasks: &Tasks, project_id: Uuid, command: &Subcommand) -> AppResult<Uuid> {
    let number = command
        .text("task")
        .and_then(|number| strip_task_prefix(number.trim()).parse::<i32>().ok())
        .filter(|number| *number > 0)
        .ok_or_else(|| AppError::BadRequest("Enter a valid task number.".into()))?;
    tasks.task_id(project_id, number).await
}

async fn column_id(tasks: &Tasks, project_id: Uuid, name: &str) -> AppResult<Uuid> {
    let matches = tasks.columns_named(project_id, name).await?;
    match matches.as_slice() {
        [(id, _)] | [(id, true), (_, false)] => Ok(*id),
        [] => Err(AppError::BadRequest(
            "No column matches that name or ID.".into(),
        )),
        _ => Err(AppError::BadRequest(
            "Multiple columns match that name. Enter the column ID from the project API instead."
                .into(),
        )),
    }
}
