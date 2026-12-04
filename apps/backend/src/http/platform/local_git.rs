use std::path::Path;

use chrono::{TimeZone, Utc};

use common::{
    error::{AppError, AppResult},
    vocabulary::RepoKind,
};

use crate::http::platform::github::NormalizedCommit;

pub async fn fetch_local_commits(path: &str) -> AppResult<Vec<NormalizedCommit>> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(AppError::BadRequest(format!(
            "local git path does not exist: {path}"
        )));
    }
    let output = tokio::process::Command::new("git")
        .args([
            "-C",
            path,
            "log",
            "-n",
            "50",
            "--pretty=format:%H%x00%an%x00%aI%x00%s%x00%b%x1e",
        ])
        .output()
        .await
        .map_err(|e| AppError::BadRequest(format!("git failed: {e}")))?;
    if !output.status.success() {
        return Err(AppError::BadRequest(format!(
            "git log error: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut commits = Vec::new();
    for record in text.split('\x1e') {
        let record = record.trim();
        if record.is_empty() {
            continue;
        }
        let parts: Vec<&str> = record.split('\x00').collect();
        if parts.len() < 4 {
            continue;
        }
        let sha = parts[0].to_string();
        let author = parts[1].to_string();
        let committed_at = chrono::DateTime::parse_from_rfc3339(parts[2])
            .ok()
            .map(|d| d.with_timezone(&Utc))
            .or_else(|| {
                // fallback unix
                parts[2]
                    .parse::<i64>()
                    .ok()
                    .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
            });
        let subject = parts[3];
        let body = parts.get(4).copied().unwrap_or("").trim();
        let message = if body.is_empty() {
            subject.to_string()
        } else {
            format!("{subject}\n\n{body}")
        };
        commits.push(NormalizedCommit {
            sha,
            message,
            author,
            committed_at,
            html_url: None,
            source: RepoKind::Local,
        });
    }
    Ok(commits)
}

pub fn extract_task_numbers(message: &str) -> Vec<i32> {
    let re = regex::Regex::new(r"(?i)(?:TASK-|#)(\d+)").unwrap();
    re.captures_iter(message)
        .filter_map(|c| c.get(1)?.as_str().parse().ok())
        .collect()
}
