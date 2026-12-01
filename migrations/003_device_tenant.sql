-- SQLite: add tenant_id to devices if missing (safe re-run via app bootstrap)
-- Actual ALTER is applied in Store::ensure_schema_patches
SELECT 1;
