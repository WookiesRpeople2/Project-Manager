//! The server's entry points over the `common` domain crate: `http` (the REST API,
//! OAuth and MCP) and `discord` (slash commands and alert delivery). `app` composes
//! them into one router.

pub mod app;
pub mod discord;
pub mod http;
