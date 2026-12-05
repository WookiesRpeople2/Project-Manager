sql_migration!(
    "010_github_oauth",
    r#"
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS github_id BIGINT,
    ADD COLUMN IF NOT EXISTS github_login TEXT,
    ADD COLUMN IF NOT EXISTS github_access_token TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS users_github_id_uidx
    ON users (github_id)
    WHERE github_id IS NOT NULL;
"#
);
