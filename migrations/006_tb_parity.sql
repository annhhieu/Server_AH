-- ThingsBoard-oriented parity: profiles, attributes, scoped rules, audit, alarm severity

CREATE TABLE IF NOT EXISTS device_profiles (
    id TEXT PRIMARY KEY NOT NULL,
    tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    transport TEXT NOT NULL DEFAULT 'mqtt',
    default_keys TEXT NOT NULL DEFAULT '[]',
    config TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    UNIQUE (tenant_id, name)
);

CREATE TABLE IF NOT EXISTS device_attributes (
    device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    scope TEXT NOT NULL CHECK (scope IN ('client', 'shared', 'server')),
    key TEXT NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (device_id, scope, key)
);

CREATE TABLE IF NOT EXISTS audit_log (
    id TEXT PRIMARY KEY NOT NULL,
    tenant_id TEXT,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT,
    detail TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_profiles_tenant ON device_profiles(tenant_id);
CREATE INDEX IF NOT EXISTS idx_attrs_device ON device_attributes(device_id, scope);
CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_log(created_at DESC);
