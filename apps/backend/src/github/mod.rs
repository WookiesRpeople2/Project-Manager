//! GitHub and local git: the REST client, local history, account linking, project
//! repositories and commit sync. The HTTP routes call into these.

pub mod account;
pub mod client;
pub mod commits;
pub mod local_git;
pub mod repos;
