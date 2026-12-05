sql_migration!(
    "020_discord_bot_targets",
    r#"
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS discord_id TEXT,
    ADD COLUMN IF NOT EXISTS discord_username TEXT,
    ADD COLUMN IF NOT EXISTS discord_access_token TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS users_discord_id_uidx
    ON users (discord_id)
    WHERE discord_id IS NOT NULL;

ALTER TABLE project_integrations
    ADD COLUMN IF NOT EXISTS discord_target_kind TEXT,
    ADD COLUMN IF NOT EXISTS discord_guild_id TEXT,
    ADD COLUMN IF NOT EXISTS discord_channel_id TEXT,
    ADD COLUMN IF NOT EXISTS discord_user_id TEXT,
    ADD COLUMN IF NOT EXISTS discord_label TEXT;

ALTER TABLE project_integrations DROP COLUMN IF EXISTS discord_webhook_url;

ALTER TABLE project_integrations
    DROP CONSTRAINT IF EXISTS project_integrations_discord_target_kind_check;

ALTER TABLE project_integrations
    ADD CONSTRAINT project_integrations_discord_target_kind_check
    CHECK (
        discord_target_kind IS NULL
        OR discord_target_kind IN ('channel', 'dm')
    );
"#
);
