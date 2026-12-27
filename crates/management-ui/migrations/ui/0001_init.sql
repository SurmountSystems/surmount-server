-- ui schema for management-ui (Heartwood 7.3 T7).
-- Applied by T2's migration runner and by PgPool::apply_ui_schema.
CREATE SCHEMA IF NOT EXISTS ui;

CREATE TABLE IF NOT EXISTS ui.accounts (
  mailbox text PRIMARY KEY,
  mailbox_normalized text NOT NULL,
  npub_hex text,
  role text NOT NULL,
  aliases jsonb NOT NULL DEFAULT '[]'::jsonb,
  password_set boolean NOT NULL DEFAULT false
);

CREATE TABLE IF NOT EXISTS ui.bans (
  ip text PRIMARY KEY,
  reason text NOT NULL,
  at_unix bigint NOT NULL
);

CREATE TABLE IF NOT EXISTS ui.whitelist_last_used (
  cidr cidr PRIMARY KEY,
  last_used_unix bigint NOT NULL
);

CREATE TABLE IF NOT EXISTS ui.sessions (
  session_id text PRIMARY KEY,
  subject text NOT NULL,
  issuer_key_id text NOT NULL,
  created_unix bigint NOT NULL,
  expires_unix bigint NOT NULL,
  revoked boolean NOT NULL DEFAULT false
);

CREATE TABLE IF NOT EXISTS ui.auth_replays (
  event_id text PRIMARY KEY,
  expires_unix bigint NOT NULL
);

CREATE TABLE IF NOT EXISTS ui.rate_limits (
  scope text NOT NULL,
  key_digest text NOT NULL,
  window_start_unix bigint NOT NULL,
  count integer NOT NULL,
  PRIMARY KEY (scope, key_digest)
);

CREATE TABLE IF NOT EXISTS ui.nwc_connections (
  mailbox text PRIMARY KEY,
  envelope bytea NOT NULL,
  record_version bigint NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS ui.nwc_envelopes (
  id bigserial PRIMARY KEY,
  envelope bytea NOT NULL
);

INSERT INTO ui.nwc_envelopes (envelope)
SELECT c.envelope
FROM ui.nwc_connections c
WHERE NOT EXISTS (
  SELECT 1 FROM ui.nwc_envelopes e WHERE e.envelope = c.envelope
);
