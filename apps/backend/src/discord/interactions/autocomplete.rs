use serde_json::{json, Value};
use uuid::Uuid;

use crate::http::{error::AppResult, services::tasks::Tasks};

use super::command::Command;

fn choice(name: &str, value: impl serde::Serialize) -> Value {
    json!({"name": name.chars().take(100).collect::<String>(), "value": value})
}

pub(super) async fn task_choices(
    tasks: &Tasks,
    discord_id: &str,
    command: &Command,
) -> AppResult<Vec<Value>> {
    let command = command.task_subcommand()?;
    let Some(focused) = command.options.iter().find(|option| option.focused) else {
        return Ok(Vec::new());
    };
    let user_id = tasks.linked_user(discord_id).await?;
    let query = match &focused.value {
        Value::String(value) => value.trim().to_owned(),
        _ => return Ok(Vec::new()),
    };
    if focused.name == "project" {
        let projects: Vec<(Uuid, String)> = tasks.projects(user_id, query).await?;
        return Ok(projects
            .into_iter()
            .map(|(id, name)| choice(&name, id))
            .collect());
    }

    let Some(project_id) = command
        .text("project")
        .and_then(|value| Uuid::parse_str(value).ok())
    else {
        return Ok(Vec::new());
    };
    tasks.check_member(user_id, project_id).await?;
    match focused.name.as_str() {
        "column" => {
            let columns: Vec<(Uuid, String)> = tasks.columns(project_id, query).await?;
            Ok(columns
                .into_iter()
                .map(|(id, name)| choice(&name, id))
                .collect())
        }
        "task" => {
            let tasks: Vec<(i32, String)> = tasks.tasks(project_id, query).await?;
            Ok(tasks
                .into_iter()
                .map(|(number, title)| {
                    choice(&format!("TASK-{number} {title}"), number.to_string())
                })
                .collect())
        }
        _ => Ok(Vec::new()),
    }
}
