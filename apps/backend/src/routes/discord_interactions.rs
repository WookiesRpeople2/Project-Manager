use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{CreateTaskRequest, UpdateTaskRequest},
    state::AppState,
};

use super::tasks;

#[derive(Deserialize)]
struct Interaction {
    #[serde(rename = "type")]
    kind: u8,
    token: Option<String>,
    member: Option<Member>,
    data: Option<Command>,
}

#[derive(Deserialize)]
struct Member {
    user: DiscordUser,
}

#[derive(Deserialize)]
struct DiscordUser {
    id: String,
}

#[derive(Deserialize)]
struct Command {
    name: String,
    #[serde(default)]
    options: Vec<Subcommand>,
}

impl Command {
    fn task_subcommand(&self) -> AppResult<&Subcommand> {
        match (self.name.as_str(), self.options.as_slice()) {
            ("task", [subcommand]) if subcommand.kind == 1 => Ok(subcommand),
            _ => Err(AppError::BadRequest("Unknown task command.".into())),
        }
    }
}

#[derive(Deserialize)]
struct Subcommand {
    name: String,
    #[serde(rename = "type")]
    kind: u8,
    #[serde(default)]
    options: Vec<CommandOption>,
}

#[derive(Deserialize)]
struct CommandOption {
    name: String,
    value: Value,
    #[serde(default)]
    focused: bool,
}

impl Subcommand {
    fn option(&self, name: &str) -> Option<&Value> {
        self.options
            .iter()
            .find(|option| option.name == name)
            .map(|option| &option.value)
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.option(name).and_then(Value::as_str)
    }

    fn required_text(&self, name: &str) -> AppResult<&str> {
        self.text(name)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| AppError::BadRequest(format!("Enter a {name}.")))
    }
}

pub fn task_commands() -> [Value; 1] {
    let project = json!({"type":3,"name":"project","description":"Choose a project","required":true,"autocomplete":true});
    let column = json!({"type":3,"name":"column","description":"Choose a board column","required":true,"autocomplete":true});
    let task = json!({"type":3,"name":"task","description":"Choose a task by title or number","required":true,"autocomplete":true});
    let title = json!({"type":3,"name":"title","description":"Task title","max_length":256});
    let description = json!({"type":3,"name":"description","description":"Task description"});
    let mut create_title = title.clone();
    create_title["required"] = json!(true);
    [json!({
        "type": 1,
        "name": "task",
        "description": "Manage board tasks",
        "contexts": [0],
        "integration_types": [0],
        "options": [
            {"type": 1, "name": "create", "description": "Create a board task",
                "options": [project, column, create_title, description]},
            {"type": 1, "name": "edit", "description": "Edit a board task title or description",
                "options": [project, task, title, description]},
            {"type": 1, "name": "move", "description": "Move a board task to the end of a column",
                "options": [project, task, column]},
        ],
    })]
}

fn verify(key: &[u8], headers: &HeaderMap, body: &[u8], now: i64) -> Option<()> {
    let timestamp = headers.get("x-signature-timestamp")?.to_str().ok()?;
    if now.abs_diff(timestamp.parse().ok()?) > 300 {
        return None;
    }
    let signature = hex::decode(headers.get("x-signature-ed25519")?.as_bytes()).ok()?;
    let message = [timestamp.as_bytes(), body].concat();
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&message, &signature)
        .ok()
}

pub async fn interact(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, StatusCode> {
    let bot = state.discord.clone().ok_or(StatusCode::NOT_FOUND)?;
    let key = bot.interactions_key().ok_or(StatusCode::NOT_FOUND)?;
    verify(key, &headers, &body, Utc::now().timestamp()).ok_or(StatusCode::UNAUTHORIZED)?;
    let interaction: Interaction =
        serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    match interaction.kind {
        1 => Ok(Json(json!({"type": 1}))),
        2 => {
            let member = interaction.member.ok_or(StatusCode::BAD_REQUEST)?;
            let command = interaction.data.ok_or(StatusCode::BAD_REQUEST)?;
            let token = interaction.token.ok_or(StatusCode::BAD_REQUEST)?;
            tokio::spawn(async move {
                let content = match execute(&state, &member.user.id, command).await {
                    Ok(content) => content,
                    Err(AppError::NotFound | AppError::Forbidden) => "Project or task unavailable. Check the project ID, your membership, and the task number.".into(),
                    Err(AppError::Unauthorized) => "Connect your Discord account in Project Manager first.".into(),
                    Err(AppError::BadRequest(message)) => message,
                    Err(error) => {
                        tracing::error!("Discord task command failed: {error}");
                        "The task command failed. Check the board before retrying.".into()
                    }
                };
                if let Err(error) = bot.complete_task_command(&token, &content).await {
                    tracing::warn!("{error}");
                }
            });
            Ok(Json(json!({"type": 5, "data": {"flags": 64}})))
        }
        4 => {
            let member = interaction.member.ok_or(StatusCode::BAD_REQUEST)?;
            let command = interaction.data.ok_or(StatusCode::BAD_REQUEST)?;
            let choices = match tokio::time::timeout(
                std::time::Duration::from_secs(2),
                task_choices(&state, &member.user.id, &command),
            )
            .await
            {
                Ok(Ok(choices)) => choices,
                Ok(Err(error @ (AppError::Sqlx(_) | AppError::Internal(_)))) => {
                    tracing::warn!("Discord task autocomplete failed: {error}");
                    Vec::new()
                }
                _ => Vec::new(),
            };
            Ok(Json(json!({"type": 8, "data": {"choices": choices}})))
        }
        _ => Err(StatusCode::BAD_REQUEST),
    }
}

fn choice(name: &str, value: impl serde::Serialize) -> Value {
    json!({"name": name.chars().take(100).collect::<String>(), "value": value})
}

async fn task_choices(
    state: &AppState,
    discord_id: &str,
    command: &Command,
) -> AppResult<Vec<Value>> {
    let command = command.task_subcommand()?;
    let Some(focused) = command.options.iter().find(|option| option.focused) else {
        return Ok(Vec::new());
    };
    let user_id = linked_user(state, discord_id).await?;
    let query = match &focused.value {
        Value::String(value) => value.trim().to_owned(),
        _ => return Ok(Vec::new()),
    };
    if focused.name == "project" {
        let projects: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT p.id, p.name FROM projects p
             JOIN project_members m ON m.project_id = p.id
             WHERE m.user_id = $1 AND strpos(lower(p.name), lower($2)) > 0
             ORDER BY lower(p.name), p.id LIMIT 25",
        )
        .bind(user_id)
        .bind(query)
        .fetch_all(&state.db)
        .await?;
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
    crate::auth::require_member(state, project_id, user_id).await?;
    match focused.name.as_str() {
        "column" => {
            let columns: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT id, name FROM board_columns
                 WHERE project_id = $1 AND strpos(lower(name), lower($2)) > 0
                 ORDER BY position, id LIMIT 25",
            )
            .bind(project_id)
            .bind(query)
            .fetch_all(&state.db)
            .await?;
            Ok(columns
                .into_iter()
                .map(|(id, name)| choice(&name, id))
                .collect())
        }
        "task" => {
            let tasks: Vec<(i32, String)> = sqlx::query_as(
                "SELECT task_number, title FROM tasks
                 WHERE project_id = $1 AND task_number > 0 AND
                    (strpos(lower(title), lower($2)) > 0 OR starts_with(task_number::text, ltrim($2, '#')))
                 ORDER BY task_number DESC LIMIT 25",
            )
            .bind(project_id)
            .bind(query)
            .fetch_all(&state.db)
            .await?;
            Ok(tasks
                .into_iter()
                .map(|(number, title)| choice(&format!("#{number} {title}"), number.to_string()))
                .collect())
        }
        _ => Ok(Vec::new()),
    }
}

async fn linked_user(state: &AppState, discord_id: &str) -> AppResult<Uuid> {
    sqlx::query_scalar("SELECT id FROM users WHERE discord_id = $1")
        .bind(discord_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)
}

async fn execute(state: &AppState, discord_id: &str, command: Command) -> AppResult<String> {
    let user_id = linked_user(state, discord_id).await?;
    let command = command.task_subcommand()?;
    let project_id = Uuid::parse_str(command.required_text("project")?)
        .map_err(|_| AppError::BadRequest("Choose a project from the suggestions.".into()))?;
    crate::auth::require_member(state, project_id, user_id).await?;

    let (verb, task) = match command.name.as_str() {
        "create" => {
            let sprint_id: Uuid = sqlx::query_scalar(
                "SELECT id FROM sprints WHERE project_id = $1 AND status = 'active'",
            )
            .bind(project_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Start a sprint on the project board first.".into())
            })?;
            let body = CreateTaskRequest {
                title: command.required_text("title")?.to_owned(),
                description: command.text("description").map(str::to_owned),
                column_id: column_id(state, project_id, command.required_text("column")?).await?,
                priority: None,
                feature_ids: None,
                assignee_id: None,
                sprint_id: Some(sprint_id),
            };
            (
                "Created",
                tasks::create(state, user_id, project_id, body).await?,
            )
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
            let task_id = task_id(state, project_id, command).await?;
            let body = UpdateTaskRequest {
                title,
                description,
                priority: None,
                spec: None,
                column_id: None,
                feature_ids: None,
                assignee_id: None,
                sprint_id: None,
            };
            (
                "Updated",
                tasks::update(state, user_id, project_id, task_id, body).await?,
            )
        }
        "move" => {
            let task_id = task_id(state, project_id, command).await?;
            let column_id = column_id(state, project_id, command.required_text("column")?).await?;
            (
                "Moved",
                tasks::move_to_column(state, user_id, project_id, task_id, column_id, None).await?,
            )
        }
        _ => return Err(AppError::BadRequest("Unknown task command.".into())),
    };
    Ok(format!("{verb} task #{}.", task.task_number))
}

async fn task_id(state: &AppState, project_id: Uuid, command: &Subcommand) -> AppResult<Uuid> {
    let number = command
        .text("task")
        .and_then(|number| number.trim().trim_start_matches('#').parse::<i32>().ok())
        .filter(|number| *number > 0)
        .ok_or_else(|| AppError::BadRequest("Enter a valid task number.".into()))?;
    sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1 AND task_number = $2")
        .bind(project_id)
        .bind(number)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)
}

async fn column_id(state: &AppState, project_id: Uuid, name: &str) -> AppResult<Uuid> {
    let matches = sqlx::query_as(
        "SELECT id, name = $2 AS exact FROM board_columns
         WHERE project_id = $1 AND CASE WHEN $3::uuid IS NULL THEN lower(name) = lower($2) ELSE id = $3 END
         ORDER BY exact DESC LIMIT 2",
    )
    .bind(project_id)
    .bind(name)
    .bind(Uuid::parse_str(name).ok())
    .fetch_all(&state.db)
    .await?;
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

#[cfg(test)]
mod tests {
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };

    use super::*;

    #[test]
    fn task_move_reads_the_nested_discord_options() {
        let interaction: Interaction = serde_json::from_value(json!({
            "type": 2,
            "data": {
                "name": "task",
                "options": [{
                    "type": 1,
                    "name": "move",
                    "options": [
                        {"type": 3, "name": "project", "value": "project-id"},
                        {"type": 3, "name": "task", "value": "42"},
                        {"type": 3, "name": "column", "value": "Done"},
                    ],
                }],
            },
        }))
        .unwrap();
        let command = interaction.data.unwrap();
        let subcommand = command.task_subcommand().unwrap();
        assert_eq!(subcommand.name, "move");
        assert_eq!(subcommand.required_text("project").unwrap(), "project-id");
        assert_eq!(subcommand.text("task"), Some("42"));
        assert_eq!(subcommand.required_text("column").unwrap(), "Done");
    }

    #[test]
    fn discord_signature_covers_the_timestamp_and_raw_body() {
        let generated = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let signer = Ed25519KeyPair::from_pkcs8(generated.as_ref()).unwrap();
        let key = signer.public_key().as_ref();
        let body = br#"{"type":1}"#;
        let mut headers = HeaderMap::new();
        headers.insert("x-signature-timestamp", "1234".parse().unwrap());
        headers.insert(
            "x-signature-ed25519",
            hex::encode(signer.sign(&[b"1234", body.as_slice()].concat()).as_ref())
                .parse()
                .unwrap(),
        );
        assert!(verify(key, &headers, body, 1234).is_some());
        assert!(verify(key, &headers, br#"{"type":2}"#, 1234).is_none());
        assert!(verify(key, &headers, body, 1535).is_none());
        headers.insert("x-signature-timestamp", "1235".parse().unwrap());
        assert!(verify(key, &headers, body, 1235).is_none());
    }
}
