//! Outbound email: the Resend client, the templates, account verification,
//! sign-in links, and
//! the sprint reminders and stalled-task alerts with the worker that sends them.

pub mod alerts;
pub mod client;
pub mod magic_links;
mod templates;
pub mod verification;
