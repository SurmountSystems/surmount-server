-- Heartwood T2 / Arti L2-2D HA schema. Expand/contract: additive only.
-- No private key columns. Host private keys never move.

SET synchronous_commit = local;

CREATE SCHEMA IF NOT EXISTS ha;

CREATE TABLE IF NOT EXISTS ha.cluster_epoch (
    id integer PRIMARY KEY CHECK (id = 1),
    epoch bigint NOT NULL
);

INSERT INTO ha.cluster_epoch (id, epoch) VALUES (1, 1)
ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS ha.schema_migrations (
    id text PRIMARY KEY,
    checksum text NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS ha.fence (
    id integer PRIMARY KEY CHECK (id = 1),
    epoch bigint NOT NULL,
    writer text NOT NULL,
    slot text NOT NULL,
    lease_id text NOT NULL,
    installed_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO ha.fence (id, epoch, writer, slot, lease_id)
VALUES (1, 1, 'surmount-1', 'blue', 'bootstrap')
ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS ha.transitions (
    id bigserial PRIMARY KEY,
    from_phase text NOT NULL,
    to_phase text NOT NULL,
    epoch bigint NOT NULL,
    writer text NOT NULL,
    slot text NOT NULL,
    lease_id text NOT NULL,
    detail text NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS ha.probe_samples (
    id bigserial PRIMARY KEY,
    observer text NOT NULL,
    node text NOT NULL,
    service text NOT NULL,
    path text NOT NULL,
    observed_at bigint NOT NULL,
    ok boolean NOT NULL,
    latency_ms integer NOT NULL,
    epoch bigint,
    slot text,
    detail text
);

CREATE TABLE IF NOT EXISTS ha.status (
    id integer PRIMARY KEY CHECK (id = 1),
    generated_at bigint NOT NULL,
    active_node text NOT NULL,
    epoch bigint NOT NULL,
    phase text NOT NULL,
    services jsonb NOT NULL DEFAULT '[]'::jsonb
);

INSERT INTO ha.status (id, generated_at, active_node, epoch, phase)
VALUES (1, 0, 'surmount-1', 1, 'stable_primary')
ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS ha.dest_kv (
    k text PRIMARY KEY,
    v text NOT NULL
);

CREATE OR REPLACE FUNCTION ha.require_epoch(caller_epoch bigint)
RETURNS void
LANGUAGE plpgsql
AS $fn$
DECLARE
    current_epoch bigint;
BEGIN
    SELECT epoch INTO current_epoch FROM ha.cluster_epoch WHERE id = 1 FOR SHARE;
    IF current_epoch IS DISTINCT FROM caller_epoch THEN
        RAISE EXCEPTION 'stale epoch: writer=% cluster=%', caller_epoch, current_epoch
            USING ERRCODE = '22023';
    END IF;
END;
$fn$;

CREATE OR REPLACE FUNCTION ha.require_writer(caller_node text, caller_epoch bigint)
RETURNS void
LANGUAGE plpgsql
AS $fn$
DECLARE
    fence_writer text;
    fence_epoch bigint;
BEGIN
    PERFORM ha.require_epoch(caller_epoch);
    SELECT writer, epoch INTO fence_writer, fence_epoch FROM ha.fence WHERE id = 1 FOR SHARE;
    IF fence_writer IS DISTINCT FROM caller_node OR fence_epoch IS DISTINCT FROM caller_epoch THEN
        RAISE EXCEPTION 'fenced: node=% writer=% epoch=% fence_epoch=%',
            caller_node, fence_writer, caller_epoch, fence_epoch
            USING ERRCODE = '42501';
    END IF;
END;
$fn$;
