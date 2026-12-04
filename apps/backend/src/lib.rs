//! The server, a modular monolith. Each top-level module owns one surface and all
//! of its logic: `http` (the REST API and the core domain: models, services,
//! entities and migrations), and the integrations `discord`, `github` and `mcp`,
//! which build on the core. `app` composes their routers into one server. See
//! "Top-level modules" in the README.

pub mod app;
pub mod discord;
pub mod email;
pub mod github;
pub mod http;
pub mod mcp;
