use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

#[derive(Deserialize)]
pub(super) struct Command {
    name: String,
    #[serde(default)]
    options: Vec<Subcommand>,
}

impl Command {
    pub(super) fn immediate_reply(&self) -> Option<Value> {
        (self.name == "help").then(|| {
            json!({
                "type": 4,
                "data": {
                    "flags": 64,
                    "content": help_message(),
                    "allowed_mentions": {"parse": []},
                }
            })
        })
    }

    pub(super) fn task_subcommand(&self) -> AppResult<&Subcommand> {
        match (self.name.as_str(), self.options.as_slice()) {
            ("task", [subcommand]) if subcommand.kind == 1 => Ok(subcommand),
            _ => Err(AppError::BadRequest("Unknown task command.".into())),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Subcommand {
    pub(super) name: String,
    #[serde(rename = "type")]
    kind: u8,
    #[serde(default)]
    pub(super) options: Vec<CommandOption>,
}

#[derive(Deserialize)]
pub(super) struct CommandOption {
    pub(super) name: String,
    pub(super) value: Value,
    #[serde(default)]
    pub(super) focused: bool,
}

impl Subcommand {
    fn option(&self, name: &str) -> Option<&Value> {
        self.options
            .iter()
            .find(|option| option.name == name)
            .map(|option| &option.value)
    }

    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.option(name).and_then(Value::as_str)
    }

    pub(super) fn required_text(&self, name: &str) -> AppResult<&str> {
        self.text(name)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| AppError::BadRequest(format!("Enter a {name}.")))
    }
}

pub(super) fn commands() -> Vec<Value> {
    let project = json!({"type":3,"name":"project","description":"Choose a project","required":true,"autocomplete":true});
    let column = json!({"type":3,"name":"column","description":"Choose a board column","required":true,"autocomplete":true});
    let task = json!({"type":3,"name":"task","description":"Choose a task by title or number","required":true,"autocomplete":true});
    let title = json!({"type":3,"name":"title","description":"Task title","max_length":256});
    let description = json!({"type":3,"name":"description","description":"Task description"});
    let mut create_title = title.clone();
    create_title["required"] = json!(true);
    vec![
        json!({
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
        }),
        json!({
            "type": 1,
            "name": "help",
            "description": "List Project Manager Discord commands",
            "contexts": [0],
            "integration_types": [0],
        }),
    ]
}

fn help_message() -> String {
    let mut lines = Vec::new();
    for command in commands() {
        let name = command["name"].as_str().unwrap_or_default();
        let Some(options) = command["options"].as_array() else {
            continue;
        };
        for option in options.iter().filter(|option| option["type"] == 1) {
            lines.push(format!(
                "/{name} {} — {}",
                option["name"].as_str().unwrap_or_default(),
                option["description"].as_str().unwrap_or_default()
            ));
        }
    }
    lines.push("Connect your Discord account in Project Manager before using /task.".into());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_replies_with_every_registered_task_action() {
        let commands = commands();
        assert!(commands.iter().any(|command| command["name"] == "help"));
        let command: Command = serde_json::from_value(json!({"name": "help"})).unwrap();
        let reply = command.immediate_reply().expect("help replies immediately");
        assert_eq!(reply["type"], 4);
        assert_eq!(reply["data"]["flags"], 64);
        let content = reply["data"]["content"].as_str().unwrap();
        let task = commands
            .iter()
            .find(|command| command["name"] == "task")
            .unwrap();
        for option in task["options"].as_array().unwrap() {
            let line = format!(
                "/task {} — {}",
                option["name"].as_str().unwrap(),
                option["description"].as_str().unwrap()
            );
            assert!(content.contains(&line), "{content}");
        }
        assert!(content.contains("Connect your Discord account in Project Manager"));
    }
}
