ALTER TABLE users ALTER COLUMN password_hash DROP NOT NULL;

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS magic_link_token_hash TEXT,
    ADD COLUMN IF NOT EXISTS magic_link_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS magic_link_sent_at TIMESTAMPTZ;

CREATE UNIQUE INDEX IF NOT EXISTS users_magic_link_token_idx ON users (magic_link_token_hash);
