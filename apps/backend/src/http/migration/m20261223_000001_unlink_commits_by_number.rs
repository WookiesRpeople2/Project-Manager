// Syncing used to read `#12` as a task, so pull request numbers linked unrelated commits.
sql_migration!(
    "m20261223_000001_unlink_commits_by_number",
    r#"
DELETE FROM task_commits
USING tasks, commits
WHERE tasks.id = task_commits.task_id
  AND commits.id = task_commits.commit_id
  AND commits.message !~* ('TASK-0*' || tasks.task_number || '(?!\d)');
"#
);
