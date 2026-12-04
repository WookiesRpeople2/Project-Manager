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

pub(super) fn task_commands() -> [Value; 1] {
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
