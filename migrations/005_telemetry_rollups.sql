-- Hot/warm/cold telemetry retention ladder (Prometheus / Influx / Timescale style).
-- Raw samples stay short-lived. Averages keep a continuous 2-year timeline.

CREATE TABLE IF NOT EXISTS telemetry_agg_1m (
    device_id TEXT NOT NULL,
    key TEXT NOT NULL,
    bucket_ts TEXT NOT NULL,
    avg_value REAL NOT NULL,
    min_value REAL NOT NULL,
    max_value REAL NOT NULL,
    sample_count INTEGER NOT NULL,
    PRIMARY KEY (device_id, key, bucket_ts)
);
CREATE INDEX IF NOT EXISTS idx_agg1m_device_ts ON telemetry_agg_1m(device_id, bucket_ts DESC);

CREATE TABLE IF NOT EXISTS telemetry_agg_1h (
    device_id TEXT NOT NULL,
    key TEXT NOT NULL,
    bucket_ts TEXT NOT NULL,
    avg_value REAL NOT NULL,
    min_value REAL NOT NULL,
    max_value REAL NOT NULL,
    sample_count INTEGER NOT NULL,
    PRIMARY KEY (device_id, key, bucket_ts)
);
CREATE INDEX IF NOT EXISTS idx_agg1h_device_ts ON telemetry_agg_1h(device_id, bucket_ts DESC);

CREATE TABLE IF NOT EXISTS telemetry_agg_1d (
    device_id TEXT NOT NULL,
    key TEXT NOT NULL,
    bucket_ts TEXT NOT NULL,
    avg_value REAL NOT NULL,
    min_value REAL NOT NULL,
    max_value REAL NOT NULL,
    sample_count INTEGER NOT NULL,
    PRIMARY KEY (device_id, key, bucket_ts)
);
CREATE INDEX IF NOT EXISTS idx_agg1d_device_ts ON telemetry_agg_1d(device_id, bucket_ts DESC);

CREATE TABLE IF NOT EXISTS storage_compaction_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    last_1m_ts TEXT,
    last_1h_ts TEXT,
    last_1d_ts TEXT,
    last_purge_ts TEXT,
    updated_at TEXT NOT NULL
);

INSERT OR IGNORE INTO storage_compaction_state (id, updated_at)
VALUES (1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
