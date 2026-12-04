use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
CREATE TABLE IF NOT EXISTS project_repos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('github', 'local')),
    github_repo TEXT,
    github_token TEXT,
    local_path TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_project_repos_project ON project_repos(project_id, created_at);

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_name = 'projects' AND column_name = 'github_repo'
    ) THEN
        INSERT INTO project_repos (project_id, name, kind, github_repo, github_token)
        SELECT
            id,
            github_repo,
            'github',
            github_repo,
            NULLIF(btrim(COALESCE(github_token, '')), '')
        FROM projects
        WHERE github_repo IS NOT NULL AND btrim(github_repo) <> ''
          AND NOT EXISTS (
              SELECT 1 FROM project_repos r
              WHERE r.project_id = projects.id
                AND r.kind = 'github'
                AND r.github_repo = projects.github_repo
          );
    END IF;

    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_name = 'projects' AND column_name = 'local_git_path'
    ) THEN
        INSERT INTO project_repos (project_id, name, kind, local_path)
        SELECT
            id,
            COALESCE(NULLIF(split_part(local_git_path, '/', -1), ''), 'local'),
            'local',
            local_git_path
        FROM projects
        WHERE local_git_path IS NOT NULL AND btrim(local_git_path) <> ''
          AND NOT EXISTS (
              SELECT 1 FROM project_repos r
              WHERE r.project_id = projects.id
                AND r.kind = 'local'
                AND r.local_path = projects.local_git_path
          );
    END IF;
END $$;

ALTER TABLE commits ADD COLUMN IF NOT EXISTS repo_id UUID REFERENCES project_repos(id) ON DELETE CASCADE;

UPDATE commits c
SET repo_id = (
    SELECT r.id
    FROM project_repos r
    WHERE r.project_id = c.project_id
      AND (
          (c.source = 'github' AND r.kind = 'github')
          OR (c.source = 'local' AND r.kind = 'local')
      )
    ORDER BY r.created_at
    LIMIT 1
)
WHERE c.repo_id IS NULL;

DELETE FROM commits WHERE repo_id IS NULL;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_name = 'commits' AND column_name = 'repo_id'
          AND is_nullable = 'YES'
    ) THEN
        ALTER TABLE commits ALTER COLUMN repo_id SET NOT NULL;
    END IF;
END $$;

ALTER TABLE commits DROP CONSTRAINT IF EXISTS commits_project_id_sha_key;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'commits_repo_id_sha_key'
    ) THEN
        ALTER TABLE commits ADD CONSTRAINT commits_repo_id_sha_key UNIQUE (repo_id, sha);
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_commits_repo ON commits(repo_id, committed_at DESC);

ALTER TABLE projects DROP COLUMN IF EXISTS github_repo;
ALTER TABLE projects DROP COLUMN IF EXISTS github_token;
ALTER TABLE projects DROP COLUMN IF EXISTS local_git_path;
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "005_project_repos"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
