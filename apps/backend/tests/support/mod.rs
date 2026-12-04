#![allow(dead_code)]

pub use common::testing::*;

use std::sync::Arc;

use common::{
    repositories::{
        features::FeatureRepository, projects::ProjectRepository, sprints::SprintRepository,
        tasks::PgTaskRepository,
    },
    services::{
        features::Features, notifications::settings::AlertSettings, oauth::OAuth,
        projects::Projects, sprints::Sprints, tasks::Tasks,
    },
};
use project_manager::http::{
    repositories::alert_settings::PgAlertSettingsRepository, state::AppState,
};

pub const JWT_SECRET: &str = "test";

pub fn offline_state(oauth: OAuth) -> AppState {
    let db = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    AppState {
        tasks: Tasks::new(PgTaskRepository::new(db.clone()), Default::default()),
        events: Default::default(),
        projects: Projects::new(ProjectRepository::new(db.clone()), Default::default()),
        features: Features::new(FeatureRepository::new(db.clone()), Default::default()),
        sprints: Sprints::new(SprintRepository::new(db.clone()), Default::default()),
        alert_settings: AlertSettings::new(PgAlertSettingsRepository::new(db.clone())),
        oauth,
        db,
        jwt_secret: JWT_SECRET.into(),
        frontend_origin: ORIGIN.into(),
        github_client_id: None,
        github_client_secret: None,
        github_callback_url: String::new(),
        github_token: None,
        email: None,
        discord: None,
        discord_client_secret: None,
        discord_callback_url: String::new(),
        integrations_secrets: None,
        oauth_states: Arc::default(),
        store: common::testing::offline_store(),
    }
}
