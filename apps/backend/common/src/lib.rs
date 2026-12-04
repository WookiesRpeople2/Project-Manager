//! The domain every entry point shares: models and vocabulary, services (policy),
//! repositories (SQL) and platform clients. Entry points live in the
//! `project_manager` crate and depend on this one, never the other way round.

pub mod error;
pub mod events;
pub mod macros;
pub mod models;
pub mod platform;
pub mod repositories;
pub mod services;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod vocabulary;
