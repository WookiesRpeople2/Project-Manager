mod autocomplete;
mod command;
mod tasks;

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

use crate::{error::AppError, platform::discord::DiscordBot, services::tasks::Tasks};

use self::{
    autocomplete::task_choices,
    command::{commands, Command},
    tasks::execute,
};

#[derive(Clone)]
struct DiscordState {
    tasks: Tasks,
    discord: Option<DiscordBot>,
}

pub fn router(tasks: Tasks, discord: Option<DiscordBot>) -> axum::Router {
    axum::Router::new()
        .route("/api/discord/interactions", axum::routing::post(interact))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .with_state(DiscordState { tasks, discord })
}

pub fn register_commands(bot: Option<&DiscordBot>) {
    if let Some(bot) = bot.filter(|bot| bot.interactions_key().is_some()).cloned() {
        tokio::spawn(async move {
            if let Err(error) = bot.register_task_commands(&commands()).await {
                tracing::warn!("{error}");
            }
        });
    }
}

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

async fn interact(
    State(state): State<DiscordState>,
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
            let command = interaction.data.ok_or(StatusCode::BAD_REQUEST)?;
            if let Some(reply) = command.immediate_reply() {
                return Ok(Json(reply));
            }
            let member = interaction.member.ok_or(StatusCode::BAD_REQUEST)?;
            let token = interaction.token.ok_or(StatusCode::BAD_REQUEST)?;
            tokio::spawn(async move {
                let content = match execute(&state.tasks, &member.user.id, command).await {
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
                task_choices(&state.tasks, &member.user.id, &command),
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

    #[tokio::test]
    async fn help_lists_task_actions_without_a_linked_account() {
        let generated = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let signer = Ed25519KeyPair::from_pkcs8(generated.as_ref()).unwrap();
        let key: [u8; 32] = signer.public_key().as_ref().try_into().unwrap();
        let body = serde_json::to_vec(&json!({
            "type": 2,
            "data": {"name": "help"}
        }))
        .unwrap();
        let now = Utc::now().timestamp().to_string();
        let mut headers = HeaderMap::new();
        headers.insert("x-signature-timestamp", now.parse().unwrap());
        headers.insert(
            "x-signature-ed25519",
            hex::encode(
                signer
                    .sign(&[now.as_bytes(), body.as_slice()].concat())
                    .as_ref(),
            )
            .parse()
            .unwrap(),
        );
        let response = interact(
            State(DiscordState {
                tasks: Tasks::new(
                    sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap(),
                    crate::events::ProjectEvents::default(),
                ),
                discord: Some(crate::platform::discord::DiscordBot::with_interactions_key(
                    key,
                )),
            }),
            headers,
            body.into(),
        )
        .await
        .unwrap();
        let content = response.0["data"]["content"].as_str().unwrap();
        assert_eq!(response.0["type"], 4);
        assert_eq!(response.0["data"]["flags"], 64);
        assert!(commands().iter().any(|command| command["name"] == "help"));
        assert!(content.contains("/task create — Create a board task"));
        assert!(content.contains("/task edit — Edit a board task title or description"));
        assert!(content.contains("/task move — Move a board task to the end of a column"));
        assert!(content.contains("Connect your Discord account in Project Manager"));
        let task = commands()
            .into_iter()
            .find(|command| command["name"] == "task")
            .unwrap();
        for option in task["options"].as_array().unwrap() {
            let name = option["name"].as_str().unwrap();
            assert!(content.contains(&format!("/task {name}")), "{content}");
        }
    }
}
