use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::http::{
    error::{AppError, AppResult},
    vocabulary::RepoKind,
};

#[derive(Debug, Deserialize)]
pub struct GhCommit {
    pub sha: String,
    pub html_url: String,
    pub commit: GhCommitDetail,
}

#[derive(Debug, Deserialize)]
pub struct GhCommitDetail {
    pub message: String,
    pub author: Option<GhAuthor>,
}

#[derive(Debug, Deserialize)]
pub struct GhAuthor {
    pub name: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NormalizedCommit {
    pub sha: String,
    pub message: String,
    pub author: String,
    pub committed_at: Option<DateTime<Utc>>,
    pub html_url: Option<String>,
    pub source: RepoKind,
}

pub async fn fetch_commits(repo: &str, token: Option<&str>) -> AppResult<Vec<NormalizedCommit>> {
    let url = format!("https://api.github.com/repos/{repo}/commits?per_page=50");
    let client = reqwest::Client::new();
    let mut req = client
        .get(&url)
        .header("User-Agent", "project-manager")
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        if !t.is_empty() {
            req = req.bearer_auth(t);
        }
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("GitHub API {status}: {body}")));
    }
    let commits: Vec<GhCommit> = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    Ok(commits
        .into_iter()
        .map(|c| {
            let author = c
                .commit
                .author
                .as_ref()
                .and_then(|a| a.name.clone())
                .unwrap_or_default();
            let committed_at = c
                .commit
                .author
                .as_ref()
                .and_then(|a| a.date.as_ref())
                .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
                .map(|d| d.with_timezone(&Utc));
            NormalizedCommit {
                sha: c.sha,
                message: c.commit.message,
                author,
                committed_at,
                html_url: Some(c.html_url),
                source: RepoKind::Github,
            }
        })
        .collect())
}
