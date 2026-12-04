//! Outbound email: the Resend client, the templates, account verification, and
//! the sprint reminders and stalled-task alerts with the worker that sends them.

pub mod alerts;
pub mod client;
mod templates;
pub mod verification;
