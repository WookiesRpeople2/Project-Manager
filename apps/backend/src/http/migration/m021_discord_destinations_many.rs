sql_migration!(
    "021_discord_destinations_many",
    r#"
CREATE TABLE project_discord_destinations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('channel', 'dm')),
    guild_id TEXT,
    channel_id TEXT,
    user_id TEXT,
    label TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX project_discord_destinations_project_id_idx
    ON project_discord_destinations (project_id);

INSERT INTO project_discord_destinations (
    project_id, kind, guild_id, channel_id, user_id, label
)
SELECT
    project_id,
    discord_target_kind,
    discord_guild_id,
    discord_channel_id,
    discord_user_id,
    discord_label
FROM project_integrations
WHERE discord_target_kind IS NOT NULL;

ALTER TABLE project_integrations
    DROP CONSTRAINT IF EXISTS project_integrations_discord_target_kind_check;

ALTER TABLE project_integrations
    DROP COLUMN IF EXISTS discord_target_kind,
    DROP COLUMN IF EXISTS discord_guild_id,
    DROP COLUMN IF EXISTS discord_channel_id,
    DROP COLUMN IF EXISTS discord_user_id,
    DROP COLUMN IF EXISTS discord_label;
"#
);
