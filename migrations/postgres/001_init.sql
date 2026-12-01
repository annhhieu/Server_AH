-- Optional Postgres/Timescale schema for a later migration from SQLite.
-- Phase-1 runtime uses migrations/001_init.sql (SQLite).

CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    token_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    last_seen TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS device_shadows (
    device_id TEXT PRIMARY KEY NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    reported JSONB NOT NULL DEFAULT '{}'::jsonb,
    desired JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE IF NOT EXISTS telemetry_events (
    event_id UUID PRIMARY KEY NOT NULL,
    device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE IF NOT EXISTS telemetry_readings (
    id BIGSERIAL PRIMARY KEY,
    event_id UUID NOT NULL REFERENCES telemetry_events(event_id) ON DELETE CASCADE,
    device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    ts TIMESTAMPTZ NOT NULL,
    key TEXT NOT NULL,
    value DOUBLE PRECISION NOT NULL,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE INDEX IF NOT EXISTS idx_readings_device_ts ON telemetry_readings(device_id, ts DESC);
CREATE INDEX IF NOT EXISTS idx_readings_device_key_ts ON telemetry_readings(device_id, key, ts DESC);

-- When using TimescaleDB:
-- SELECT create_hypertable('telemetry_readings', 'ts', if_not_exists => TRUE);
