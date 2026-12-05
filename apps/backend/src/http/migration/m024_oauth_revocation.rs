sql_migration!(
    "024_oauth_revocation",
    r#"
ALTER TABLE oauth_clients ADD COLUMN IF NOT EXISTS authorized_at TIMESTAMPTZ;

UPDATE oauth_clients c
SET authorized_at = c.created_at
WHERE authorized_at IS NULL
  AND EXISTS (SELECT 1 FROM oauth_grants g WHERE g.client_id = c.id);

ALTER TABLE oauth_authorization_codes
    ADD COLUMN IF NOT EXISTS used_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS grant_id UUID,
    ADD COLUMN IF NOT EXISTS revoked_at TIMESTAMPTZ;

ALTER TABLE oauth_grants ADD COLUMN IF NOT EXISTS refreshed_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS oauth_grants_refresh_expires_idx ON oauth_grants (refresh_expires_at);
CREATE INDEX IF NOT EXISTS oauth_codes_expires_idx ON oauth_authorization_codes (expires_at);
"#
);
