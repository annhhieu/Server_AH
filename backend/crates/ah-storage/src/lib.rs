use std::path::Path;

use ah_domain::{
    Alert, AuthContext, CreateDashboardRequest, CreateDeviceProfileRequest, CreateDeviceRequest,
    CreateDeviceResponse, CreateFirmwareRequest, CreateRuleRequest, Dashboard, Device,
    DeviceAttribute, DeviceOta, DeviceProfile, DeviceShadow, DeviceStatus, EventKind, Firmware,
    NormalizedEvent, Role, Rule, TelemetryBatch, TelemetryPoint, TelemetryReading, Tenant,
    UpdateDashboardRequest, User,
};
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqlitePoolOptions, Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct Store {
    pool: SqlitePool,
}

/// Hot → warm → cold ladder (Influx/Prometheus/Timescale style).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoragePolicy {
    /// Keep raw samples this many hours (hot).
    pub raw_retention_hours: i64,
    /// Keep 1-minute averages this many days (warm).
    pub agg_1m_retention_days: i64,
    /// Keep 1h/1d averages this many days (cold, max ~2y).
    pub cold_retention_days: i64,
    /// Soft disk budget for the data volume (GB).
    pub budget_gb: u64,
}

impl Default for StoragePolicy {
    fn default() -> Self {
        Self {
            raw_retention_hours: 48,
            agg_1m_retention_days: 90,
            cold_retention_days: 730,
            budget_gb: 300,
        }
    }
}

impl StoragePolicy {
    pub fn from_env() -> Self {
        let mut p = Self::default();
        if let Ok(v) = std::env::var("TELEMETRY_RAW_RETENTION_HOURS") {
            if let Ok(n) = v.parse::<i64>() {
                p.raw_retention_hours = n;
            }
        }
        if let Ok(v) = std::env::var("TELEMETRY_1M_RETENTION_DAYS") {
            if let Ok(n) = v.parse::<i64>() {
                p.agg_1m_retention_days = n;
            }
        }
        if let Ok(v) = std::env::var("TELEMETRY_COLD_RETENTION_DAYS") {
            if let Ok(n) = v.parse::<i64>() {
                p.cold_retention_days = n.min(730);
            }
        }
        if let Ok(v) = std::env::var("STORAGE_BUDGET_GB") {
            if let Ok(n) = v.parse::<u64>() {
                p.budget_gb = n;
            }
        }
        p
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CompactionReport {
    pub rolled_1m: u64,
    pub rolled_1h: u64,
    pub rolled_1d: u64,
    pub purged_raw: u64,
    pub purged_1m: u64,
    pub purged_1h: u64,
    pub purged_1d: u64,
    pub resolution_hint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StorageStats {
    pub policy: StoragePolicy,
    pub raw_rows: i64,
    pub agg_1m_rows: i64,
    pub agg_1h_rows: i64,
    pub agg_1d_rows: i64,
    pub db_bytes: u64,
    pub data_root: String,
    pub budget_bytes: u64,
    pub budget_ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyResult {
    Applied,
    Duplicate,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        if let Some(path) = database_url.strip_prefix("sqlite:") {
            let path = path.trim_start_matches("//");
            if !path.is_empty() && path != ":memory:" {
                if let Some(parent) = Path::new(path).parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)
                            .with_context(|| format!("create db dir {}", parent.display()))?;
                    }
                }
            }
        }

        let url = if database_url.starts_with("sqlite:") && !database_url.contains('?') {
            format!("{database_url}?mode=rwc")
        } else {
            database_url.to_string()
        };

        let pool = SqlitePoolOptions::new()
            // API + ingest share one NTFS file — keep pools tiny to cut SQLITE_BUSY.
            .max_connections(2)
            .acquire_timeout(std::time::Duration::from_secs(30))
            .after_connect(|conn, _meta| {
                Box::pin(async move {
                    // Must run on EVERY pooled connection (pool-level PRAGMA only hits one).
                    sqlx::query("PRAGMA foreign_keys = ON;")
                        .execute(&mut *conn)
                        .await?;
                    sqlx::query("PRAGMA busy_timeout = 60000;")
                        .execute(&mut *conn)
                        .await?;
                    sqlx::query("PRAGMA synchronous = NORMAL;")
                        .execute(&mut *conn)
                        .await?;
                    sqlx::query("PRAGMA wal_autocheckpoint = 1000;")
                        .execute(&mut *conn)
                        .await?;
                    sqlx::query("PRAGMA temp_store = MEMORY;")
                        .execute(&mut *conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .context("connect sqlite")?;

        // journal_mode is persistent / process-wide — set once.
        sqlx::query("PRAGMA journal_mode = WAL;")
            .execute(&pool)
            .await?;

        Ok(Self { pool })
    }

    pub async fn migrate(&self, migrations_sql: &str) -> Result<()> {
        for stmt in split_sql(migrations_sql) {
            sqlx::query(&stmt).execute(&self.pool).await.with_context(|| {
                format!("migration statement failed: {}", &stmt[..stmt.len().min(80)])
            })?;
        }
        self.ensure_schema_patches().await?;
        Ok(())
    }

    async fn ensure_schema_patches(&self) -> Result<()> {
        let cols = sqlx::query("PRAGMA table_info(devices)")
            .fetch_all(&self.pool)
            .await?;
        let has = |name: &str| {
            cols.iter().any(|r| {
                r.try_get::<String, _>("name")
                    .map(|n| n == name)
                    .unwrap_or(false)
            })
        };
        if !has("tenant_id") {
            sqlx::query("ALTER TABLE devices ADD COLUMN tenant_id TEXT")
                .execute(&self.pool)
                .await?;
        }
        if !has("profile_id") {
            sqlx::query("ALTER TABLE devices ADD COLUMN profile_id TEXT")
                .execute(&self.pool)
                .await?;
        }
        if !has("labels") {
            sqlx::query("ALTER TABLE devices ADD COLUMN labels TEXT NOT NULL DEFAULT '{}'")
                .execute(&self.pool)
                .await?;
        }
        let rule_cols = sqlx::query("PRAGMA table_info(rules)")
            .fetch_all(&self.pool)
            .await?;
        let has_rule = |name: &str| {
            rule_cols.iter().any(|r| {
                r.try_get::<String, _>("name")
                    .map(|n| n == name)
                    .unwrap_or(false)
            })
        };
        if !has_rule("device_id") {
            sqlx::query("ALTER TABLE rules ADD COLUMN device_id TEXT")
                .execute(&self.pool)
                .await?;
        }
        let alert_cols = sqlx::query("PRAGMA table_info(alerts)")
            .fetch_all(&self.pool)
            .await?;
        let has_alert = |name: &str| {
            alert_cols.iter().any(|r| {
                r.try_get::<String, _>("name")
                    .map(|n| n == name)
                    .unwrap_or(false)
            })
        };
        if !has_alert("severity") {
            sqlx::query("ALTER TABLE alerts ADD COLUMN severity TEXT")
                .execute(&self.pool)
                .await?;
        }
        // Ensure TB-parity tables exist even if migration file was applied partially.
        sqlx::query(
            r#"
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
            )
            "#,
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS device_attributes (
                device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
                scope TEXT NOT NULL CHECK (scope IN ('client', 'shared', 'server')),
                key TEXT NOT NULL,
                value_json TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (device_id, scope, key)
            )
            "#,
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS audit_log (
                id TEXT PRIMARY KEY NOT NULL,
                tenant_id TEXT,
                actor TEXT NOT NULL,
                action TEXT NOT NULL,
                target TEXT,
                detail TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_profiles_tenant ON device_profiles(tenant_id)")
            .execute(&self.pool)
            .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_attrs_device ON device_attributes(device_id, scope)")
            .execute(&self.pool)
            .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_log(created_at DESC)")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Seed default tenant/admin/api-key if empty.
    pub async fn bootstrap_defaults(
        &self,
        admin_email: &str,
        admin_password: &str,
        bootstrap_api_key: &str,
    ) -> Result<(Tenant, String)> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tenants")
            .fetch_one(&self.pool)
            .await?;
        if count > 0 {
            let tenant = self
                .list_tenants()
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("tenants missing"))?;
            sqlx::query("UPDATE devices SET tenant_id = ? WHERE tenant_id IS NULL OR tenant_id = ''")
                .bind(&tenant.id)
                .execute(&self.pool)
                .await?;
            self.ensure_ota_rows(&tenant.id).await?;
            self.ensure_sample_dashboards(&tenant.id).await?;
            self.sync_admin_credentials(admin_email, admin_password)
                .await?;
            return Ok((tenant, bootstrap_api_key.to_string()));
        }

        let now = Utc::now();
        let tenant_id = format!("ten_{}", Uuid::new_v4().simple());
        let user_id = format!("usr_{}", Uuid::new_v4().simple());
        let key_id = format!("key_{}", Uuid::new_v4().simple());

        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO tenants (id, name, created_at) VALUES (?, ?, ?)")
            .bind(&tenant_id)
            .bind("Default Tenant")
            .bind(now.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, display_name, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&user_id)
        .bind(admin_email)
        .bind(hash_password(admin_password))
        .bind("Admin")
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO memberships (user_id, tenant_id, role) VALUES (?, ?, 'owner')")
            .bind(&user_id)
            .bind(&tenant_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO api_keys (id, user_id, tenant_id, name, key_hash, role, created_at, revoked_at) VALUES (?, ?, ?, ?, ?, 'owner', ?, NULL)",
        )
        .bind(&key_id)
        .bind(&user_id)
        .bind(&tenant_id)
        .bind("bootstrap")
        .bind(hash_token(bootstrap_api_key))
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE devices SET tenant_id = ? WHERE tenant_id IS NULL OR tenant_id = ''")
            .bind(&tenant_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.ensure_ota_rows(&tenant_id).await?;
        self.ensure_sample_dashboards(&tenant_id).await?;

        Ok((
            Tenant {
                id: tenant_id,
                name: "Default Tenant".into(),
                created_at: now,
            },
            bootstrap_api_key.to_string(),
        ))
    }

    /// Keep the single bootstrap admin account aligned with configured email/password.
    pub async fn sync_admin_credentials(&self, admin_email: &str, admin_password: &str) -> Result<()> {
        let owners = sqlx::query(
            r#"
            SELECT u.id, u.email
            FROM users u
            JOIN memberships m ON m.user_id = u.id
            WHERE m.role = 'owner'
            ORDER BY u.created_at ASC
            LIMIT 1
            "#,
        )
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = owners {
            let id: String = row.try_get("id")?;
            sqlx::query(
                "UPDATE users SET email = ?, password_hash = ?, display_name = 'Admin' WHERE id = ?",
            )
            .bind(admin_email)
            .bind(hash_password(admin_password))
            .bind(&id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    async fn ensure_ota_rows(&self, tenant_id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO device_ota (device_id, tenant_id, target_version, reported_version, status, updated_at)
            SELECT id, ?, NULL, NULL, 'idle', ? FROM devices WHERE tenant_id = ?
            "#,
        )
        .bind(tenant_id)
        .bind(now)
        .bind(tenant_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn authenticate_api_key(&self, raw_key: &str) -> Result<Option<AuthContext>> {
        // legacy admin key path handled by caller; here DB keys only
        let row = sqlx::query(
            r#"
            SELECT k.user_id, k.tenant_id, k.role, u.email
            FROM api_keys k
            JOIN users u ON u.id = k.user_id
            WHERE k.key_hash = ? AND k.revoked_at IS NULL
            "#,
        )
        .bind(hash_token(raw_key))
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(AuthContext {
            user_id: row.try_get("user_id")?,
            tenant_id: row.try_get("tenant_id")?,
            role: Role::parse(row.try_get::<String, _>("role")?.as_str())
                .ok_or_else(|| anyhow!("bad role"))?,
            email: row.try_get("email")?,
        }))
    }

    /// Invalidate every console/API login key. Called on process boot so a
    /// restart forces all browsers/clients to authenticate again.
    /// Device MQTT credentials (`devices.token_hash`) are left intact.
    pub async fn revoke_all_api_keys(&self) -> Result<u64> {
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "UPDATE api_keys SET revoked_at = ? WHERE revoked_at IS NULL",
        )
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        tenant_id: Option<&str>,
    ) -> Result<Option<AuthContext>> {
        let row = if let Some(tid) = tenant_id.filter(|s| !s.is_empty()) {
            sqlx::query(
                r#"
                SELECT u.id, u.email, u.password_hash, m.role, m.tenant_id
                FROM users u
                JOIN memberships m ON m.user_id = u.id
                WHERE lower(u.email) = lower(?) AND m.tenant_id = ?
                LIMIT 1
                "#,
            )
            .bind(email)
            .bind(tid)
            .fetch_optional(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"
                SELECT u.id, u.email, u.password_hash, m.role, m.tenant_id
                FROM users u
                JOIN memberships m ON m.user_id = u.id
                WHERE lower(u.email) = lower(?)
                ORDER BY CASE m.role
                  WHEN 'owner' THEN 4 WHEN 'admin' THEN 3 WHEN 'operator' THEN 2 ELSE 1 END DESC
                LIMIT 1
                "#,
            )
            .bind(email)
            .fetch_optional(&self.pool)
            .await?
        };
        let Some(row) = row else {
            // Burn similar CPU as a real argon2 verify to reduce user-enumeration timing leaks.
            let _ = verify_password(
                password,
                "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
            );
            return Ok(None);
        };
        let hash: String = row.try_get("password_hash")?;
        let user_id: String = row.try_get("id")?;
        if !verify_password(password, &hash) {
            return Ok(None);
        }
        // Transparent upgrade: legacy peppered SHA-256 → argon2id
        if !hash.starts_with("$argon2") {
            let upgraded = hash_password(password);
            let _ = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
                .bind(&upgraded)
                .bind(&user_id)
                .execute(&self.pool)
                .await;
        }
        Ok(Some(AuthContext {
            user_id,
            tenant_id: row.try_get("tenant_id")?,
            role: Role::parse(row.try_get::<String, _>("role")?.as_str())
                .ok_or_else(|| anyhow!("bad role"))?,
            email: row.try_get("email")?,
        }))
    }

    pub async fn list_tenants(&self) -> Result<Vec<Tenant>> {
        let rows = sqlx::query("SELECT id, name, created_at FROM tenants ORDER BY created_at")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .map(|r| {
                Ok(Tenant {
                    id: r.try_get("id")?,
                    name: r.try_get("name")?,
                    created_at: parse_ts(r.try_get("created_at")?)?,
                })
            })
            .collect()
    }

    pub async fn create_tenant(&self, name: &str, owner_user_id: &str) -> Result<Tenant> {
        let id = format!("ten_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO tenants (id, name, created_at) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(now.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO memberships (user_id, tenant_id, role) VALUES (?, ?, 'owner')")
            .bind(owner_user_id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Tenant {
            id,
            name: name.to_string(),
            created_at: now,
        })
    }

    pub async fn create_user(
        &self,
        email: &str,
        password: &str,
        display_name: &str,
        tenant_id: &str,
        role: Role,
    ) -> Result<User> {
        let id = format!("usr_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, display_name, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(email)
        .bind(hash_password(password))
        .bind(display_name)
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO memberships (user_id, tenant_id, role) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(tenant_id)
            .bind(role.as_str())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(User {
            id,
            email: email.to_string(),
            display_name: display_name.to_string(),
            created_at: now,
        })
    }

    pub async fn create_api_key(
        &self,
        user_id: &str,
        tenant_id: &str,
        name: &str,
        role: Role,
    ) -> Result<(String, String)> {
        let id = format!("key_{}", Uuid::new_v4().simple());
        let raw = generate_token();
        let now = Utc::now();
        // Login path — retry through NTFS lock storms from live MQTT ingest.
        with_busy_retry("create_api_key", || {
            let id = id.clone();
            let user_id = user_id.to_string();
            let tenant_id = tenant_id.to_string();
            let name = name.to_string();
            let hash = hash_token(&raw);
            let role = role.as_str().to_string();
            let ts = now.to_rfc3339();
            let pool = self.pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO api_keys (id, user_id, tenant_id, name, key_hash, role, created_at, revoked_at) VALUES (?, ?, ?, ?, ?, ?, ?, NULL)",
                )
                .bind(&id)
                .bind(&user_id)
                .bind(&tenant_id)
                .bind(&name)
                .bind(&hash)
                .bind(&role)
                .bind(&ts)
                .execute(&pool)
                .await?;
                Ok(())
            }
        })
        .await?;
        Ok((id, raw))
    }

    pub async fn create_device(
        &self,
        tenant_id: &str,
        req: CreateDeviceRequest,
    ) -> Result<CreateDeviceResponse> {
        let id = req
            .id
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("dev_{}", Uuid::new_v4().simple()));
        let token = generate_token();
        let token_hash = hash_token(&token);
        let now = Utc::now();

        let labels = req.labels.clone().unwrap_or_else(|| json!({}));
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            r#"
            INSERT INTO devices (id, tenant_id, name, status, token_hash, profile_id, labels, created_at, last_seen)
            VALUES (?, ?, ?, 'active', ?, ?, ?, ?, NULL)
            "#,
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&token_hash)
        .bind(&req.profile_id)
        .bind(labels.to_string())
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await
        .context("insert device")?;

        sqlx::query(
            r#"
            INSERT INTO device_shadows (device_id, reported, desired, updated_at)
            VALUES (?, '{}', '{}', ?)
            "#,
        )
        .bind(&id)
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO device_ota (device_id, tenant_id, target_version, reported_version, status, updated_at) VALUES (?, ?, NULL, NULL, 'idle', ?)",
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(CreateDeviceResponse {
            device: Device {
                id,
                tenant_id: tenant_id.to_string(),
                name: req.name,
                status: DeviceStatus::Active,
                profile_id: req.profile_id,
                labels,
                created_at: now,
                last_seen: None,
            },
            device_token: token,
        })
    }

    pub async fn list_devices(&self, tenant_id: &str) -> Result<Vec<Device>> {
        let rows = sqlx::query(
            r#"
            SELECT id, tenant_id, name, status, profile_id, labels, created_at, last_seen
            FROM devices WHERE tenant_id = ?
            ORDER BY created_at DESC
            "#,
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_device).collect()
    }

    pub async fn get_device(&self, tenant_id: &str, id: &str) -> Result<Option<Device>> {
        let row = sqlx::query(
            r#"
            SELECT id, tenant_id, name, status, profile_id, labels, created_at, last_seen
            FROM devices WHERE id = ? AND tenant_id = ?
            "#,
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_device).transpose()
    }

    pub async fn get_device_any(&self, id: &str) -> Result<Option<Device>> {
        let row = sqlx::query(
            r#"
            SELECT id, tenant_id, name, status, profile_id, labels, created_at, last_seen
            FROM devices WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_device).transpose()
    }

    /// MQTT/HTTP device auth: username = device_id, password = device_token (shown once at create).
    pub async fn authenticate_device(&self, device_id: &str, raw_token: &str) -> Result<bool> {
        if device_id.is_empty() || raw_token.is_empty() {
            return Ok(false);
        }
        let row = sqlx::query("SELECT token_hash, status FROM devices WHERE id = ?")
            .bind(device_id)
            .fetch_optional(&self.pool)
            .await?;
        let Some(row) = row else {
            let _ = constant_time_eq(&hash_token(raw_token), &hash_token("dummy-miss"));
            return Ok(false);
        };
        let status: String = row.try_get("status")?;
        if status != "active" {
            return Ok(false);
        }
        let hash: String = row.try_get("token_hash")?;
        Ok(constant_time_eq(&hash, &hash_token(raw_token)))
    }

    pub async fn set_device_status(
        &self,
        tenant_id: &str,
        device_id: &str,
        status: DeviceStatus,
    ) -> Result<Device> {
        let r = sqlx::query("UPDATE devices SET status = ? WHERE id = ? AND tenant_id = ?")
            .bind(status.as_str())
            .bind(device_id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("device not found"));
        }
        self.get_device(tenant_id, device_id)
            .await?
            .ok_or_else(|| anyhow!("device missing"))
    }

    pub async fn delete_device(&self, tenant_id: &str, device_id: &str) -> Result<()> {
        // Explicit cascade for tables that may lack ON DELETE CASCADE on older schemas.
        sqlx::query("DELETE FROM device_attributes WHERE device_id = ?")
            .bind(device_id)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM device_shadows WHERE device_id = ?")
            .bind(device_id)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM device_ota WHERE device_id = ?")
            .bind(device_id)
            .execute(&self.pool)
            .await?;
        let r = sqlx::query("DELETE FROM devices WHERE id = ? AND tenant_id = ?")
            .bind(device_id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("device not found"));
        }
        Ok(())
    }

    pub async fn rotate_device_token(
        &self,
        tenant_id: &str,
        device_id: &str,
    ) -> Result<String> {
        self.get_device(tenant_id, device_id)
            .await?
            .ok_or_else(|| anyhow!("device not found"))?;
        let token = generate_token();
        sqlx::query("UPDATE devices SET token_hash = ? WHERE id = ? AND tenant_id = ?")
            .bind(hash_token(&token))
            .bind(device_id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        Ok(token)
    }

    // ---- Device profiles (ThingsBoard-style) ----

    pub async fn create_device_profile(
        &self,
        tenant_id: &str,
        req: CreateDeviceProfileRequest,
    ) -> Result<DeviceProfile> {
        let id = format!("prf_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let default_keys = req.default_keys.unwrap_or_else(|| json!([]));
        let config = req.config.unwrap_or_else(|| json!({}));
        sqlx::query(
            r#"
            INSERT INTO device_profiles (id, tenant_id, name, description, transport, default_keys, config, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.description)
        .bind(&req.transport)
        .bind(default_keys.to_string())
        .bind(config.to_string())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(DeviceProfile {
            id,
            tenant_id: tenant_id.to_string(),
            name: req.name,
            description: req.description,
            transport: req.transport,
            default_keys,
            config,
            created_at: now,
        })
    }

    pub async fn list_device_profiles(&self, tenant_id: &str) -> Result<Vec<DeviceProfile>> {
        let rows = sqlx::query(
            "SELECT id, tenant_id, name, description, transport, default_keys, config, created_at FROM device_profiles WHERE tenant_id = ? ORDER BY name",
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_profile).collect()
    }

    pub async fn get_device_profile(
        &self,
        tenant_id: &str,
        id: &str,
    ) -> Result<Option<DeviceProfile>> {
        let row = sqlx::query(
            "SELECT id, tenant_id, name, description, transport, default_keys, config, created_at FROM device_profiles WHERE id = ? AND tenant_id = ?",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_profile).transpose()
    }

    pub async fn delete_device_profile(&self, tenant_id: &str, id: &str) -> Result<()> {
        sqlx::query("UPDATE devices SET profile_id = NULL WHERE profile_id = ? AND tenant_id = ?")
            .bind(id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        let r = sqlx::query("DELETE FROM device_profiles WHERE id = ? AND tenant_id = ?")
            .bind(id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("profile not found"));
        }
        Ok(())
    }

    // ---- Device attributes (client / shared / server) ----

    pub async fn upsert_device_attributes(
        &self,
        device_id: &str,
        scope: &str,
        attrs: &Value,
    ) -> Result<Vec<DeviceAttribute>> {
        match scope {
            "client" | "shared" | "server" => {}
            _ => return Err(anyhow!("scope must be client|shared|server")),
        }
        let obj = attrs
            .as_object()
            .ok_or_else(|| anyhow!("attributes must be a JSON object"))?;
        let now = Utc::now();
        let mut out = Vec::new();
        for (key, value) in obj {
            sqlx::query(
                r#"
                INSERT INTO device_attributes (device_id, scope, key, value_json, updated_at)
                VALUES (?, ?, ?, ?, ?)
                ON CONFLICT(device_id, scope, key) DO UPDATE SET
                  value_json = excluded.value_json,
                  updated_at = excluded.updated_at
                "#,
            )
            .bind(device_id)
            .bind(scope)
            .bind(key)
            .bind(value.to_string())
            .bind(now.to_rfc3339())
            .execute(&self.pool)
            .await?;
            out.push(DeviceAttribute {
                device_id: device_id.to_string(),
                scope: scope.to_string(),
                key: key.clone(),
                value: value.clone(),
                updated_at: now,
            });
        }
        Ok(out)
    }

    pub async fn list_device_attributes(
        &self,
        device_id: &str,
        scope: Option<&str>,
    ) -> Result<Vec<DeviceAttribute>> {
        let rows = if let Some(scope) = scope {
            sqlx::query(
                "SELECT device_id, scope, key, value_json, updated_at FROM device_attributes WHERE device_id = ? AND scope = ? ORDER BY key",
            )
            .bind(device_id)
            .bind(scope)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                "SELECT device_id, scope, key, value_json, updated_at FROM device_attributes WHERE device_id = ? ORDER BY scope, key",
            )
            .bind(device_id)
            .fetch_all(&self.pool)
            .await?
        };
        rows.into_iter()
            .map(|r| {
                Ok(DeviceAttribute {
                    device_id: r.try_get("device_id")?,
                    scope: r.try_get("scope")?,
                    key: r.try_get("key")?,
                    value: parse_json(r.try_get::<String, _>("value_json")?)?,
                    updated_at: parse_ts(r.try_get("updated_at")?)?,
                })
            })
            .collect()
    }

    pub async fn delete_device_attribute(
        &self,
        device_id: &str,
        scope: &str,
        key: &str,
    ) -> Result<()> {
        sqlx::query(
            "DELETE FROM device_attributes WHERE device_id = ? AND scope = ? AND key = ?",
        )
        .bind(device_id)
        .bind(scope)
        .bind(key)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn audit(
        &self,
        tenant_id: Option<&str>,
        actor: &str,
        action: &str,
        target: Option<&str>,
        detail: Value,
    ) -> Result<()> {
        let id = format!("aud_{}", Uuid::new_v4().simple());
        sqlx::query(
            "INSERT INTO audit_log (id, tenant_id, actor, action, target, detail, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(detail.to_string())
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_audit(
        &self,
        tenant_id: &str,
        limit: i64,
    ) -> Result<Vec<Value>> {
        let rows = sqlx::query(
            "SELECT id, tenant_id, actor, action, target, detail, created_at FROM audit_log WHERE tenant_id = ? OR tenant_id IS NULL ORDER BY created_at DESC LIMIT ?",
        )
        .bind(tenant_id)
        .bind(limit.clamp(1, 500))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(json!({
                    "id": r.try_get::<String, _>("id")?,
                    "tenant_id": r.try_get::<Option<String>, _>("tenant_id")?,
                    "actor": r.try_get::<String, _>("actor")?,
                    "action": r.try_get::<String, _>("action")?,
                    "target": r.try_get::<Option<String>, _>("target")?,
                    "detail": parse_json(r.try_get::<String, _>("detail")?)?,
                    "created_at": r.try_get::<String, _>("created_at")?,
                }))
            })
            .collect()
    }

    pub async fn get_shadow(&self, device_id: &str) -> Result<Option<DeviceShadow>> {
        let row = sqlx::query(
            "SELECT device_id, reported, desired, updated_at FROM device_shadows WHERE device_id = ?",
        )
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(DeviceShadow {
            device_id: row.try_get("device_id")?,
            reported: parse_json(row.try_get::<String, _>("reported")?)?,
            desired: parse_json(row.try_get::<String, _>("desired")?)?,
            updated_at: parse_ts(row.try_get("updated_at")?)?,
        }))
    }

    pub async fn set_desired(&self, device_id: &str, desired: Value) -> Result<DeviceShadow> {
        let now = Utc::now();
        let result = sqlx::query(
            "UPDATE device_shadows SET desired = ?, updated_at = ? WHERE device_id = ?",
        )
        .bind(desired.to_string())
        .bind(now.to_rfc3339())
        .bind(device_id)
        .execute(&self.pool)
        .await?;
        if result.rows_affected() == 0 {
            return Err(anyhow!("device not found"));
        }
        self.get_shadow(device_id)
            .await?
            .ok_or_else(|| anyhow!("shadow missing"))
    }

    pub async fn apply_event(&self, event: &NormalizedEvent) -> Result<ApplyResult> {
        match event.kind {
            EventKind::Telemetry => self.apply_telemetry(event).await,
            EventKind::ShadowReported => self.apply_shadow_reported(event).await,
        }
    }

    async fn apply_telemetry(&self, event: &NormalizedEvent) -> Result<ApplyResult> {
        let batch: TelemetryBatch =
            serde_json::from_value(event.payload.clone()).context("telemetry payload")?;
        let event_id = if batch.event_id.is_nil() {
            event.event_id
        } else {
            batch.event_id
        };
        let ts = batch.ts.unwrap_or(event.ts);
        let mut tx = self.pool.begin().await?;
        let insert = sqlx::query(
            "INSERT OR IGNORE INTO telemetry_events (event_id, device_id, created_at) VALUES (?, ?, ?)",
        )
        .bind(event_id.to_string())
        .bind(&event.device_id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
        if insert.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok(ApplyResult::Duplicate);
        }
        for point in &batch.readings {
            validate_point(point)?;
            sqlx::query(
                "INSERT INTO telemetry_readings (event_id, device_id, ts, key, value, metadata) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(event_id.to_string())
            .bind(&event.device_id)
            .bind(ts.to_rfc3339())
            .bind(&point.key)
            .bind(point.value)
            .bind(point.metadata.to_string())
            .execute(&mut *tx)
            .await?;
        }
        let mut map = serde_json::Map::new();
        for point in &batch.readings {
            map.insert(point.key.clone(), json!(point.value));
        }
        merge_reported_tx(&mut tx, &event.device_id, &Value::Object(map)).await?;
        touch_last_seen(&mut tx, &event.device_id, ts).await?;
        tx.commit().await?;
        Ok(ApplyResult::Applied)
    }

    async fn apply_shadow_reported(&self, event: &NormalizedEvent) -> Result<ApplyResult> {
        let reported = event
            .payload
            .get("reported")
            .cloned()
            .unwrap_or_else(|| event.payload.clone());
        if !reported.is_object() {
            return Err(anyhow!("reported shadow must be a JSON object"));
        }
        let mut tx = self.pool.begin().await?;
        let insert = sqlx::query(
            "INSERT OR IGNORE INTO telemetry_events (event_id, device_id, created_at) VALUES (?, ?, ?)",
        )
        .bind(event.event_id.to_string())
        .bind(&event.device_id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
        if insert.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok(ApplyResult::Duplicate);
        }
        merge_reported_tx(&mut tx, &event.device_id, &reported).await?;
        touch_last_seen(&mut tx, &event.device_id, event.ts).await?;

        // OTA reported version from shadow.reported.firmware
        if let Some(fw) = reported.get("firmware").and_then(|v| v.as_str()) {
            sqlx::query(
                "UPDATE device_ota SET reported_version = ?, status = CASE WHEN target_version IS NOT NULL AND target_version = ? THEN 'applied' ELSE status END, updated_at = ? WHERE device_id = ?",
            )
            .bind(fw)
            .bind(fw)
            .bind(Utc::now().to_rfc3339())
            .bind(&event.device_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(ApplyResult::Applied)
    }

    pub async fn list_readings(
        &self,
        device_id: &str,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        limit: i64,
    ) -> Result<Vec<TelemetryReading>> {
        let limit = limit.clamp(1, 500);
        let rows = sqlx::query(
            r#"
            SELECT event_id, device_id, ts, key, value, metadata
            FROM telemetry_readings
            WHERE device_id = ?
              AND (? IS NULL OR ts >= ?)
              AND (? IS NULL OR ts <= ?)
            ORDER BY ts DESC LIMIT ?
            "#,
        )
        .bind(device_id)
        .bind(from.map(|t| t.to_rfc3339()))
        .bind(from.map(|t| t.to_rfc3339()))
        .bind(to.map(|t| t.to_rfc3339()))
        .bind(to.map(|t| t.to_rfc3339()))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_reading).collect()
    }

    pub async fn latest_readings(&self, device_id: &str) -> Result<Vec<TelemetryReading>> {
        let rows = sqlx::query(
            r#"
            SELECT r.event_id, r.device_id, r.ts, r.key, r.value, r.metadata
            FROM telemetry_readings r
            INNER JOIN (
                SELECT key, MAX(ts) AS max_ts FROM telemetry_readings
                WHERE device_id = ? GROUP BY key
            ) latest ON r.key = latest.key AND r.ts = latest.max_ts
            WHERE r.device_id = ?
            ORDER BY r.key
            "#,
        )
        .bind(device_id)
        .bind(device_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_reading).collect()
    }

    /// Pick resolution so charts stay readable across hours → 2 years.
    pub fn pick_resolution(
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        requested: Option<&str>,
    ) -> &'static str {
        if let Some(r) = requested {
            match r {
                "raw" | "1m" | "1h" | "1d" | "auto" => {}
                _ => return "raw",
            }
            if r != "auto" {
                return match r {
                    "1m" => "1m",
                    "1h" => "1h",
                    "1d" => "1d",
                    _ => "raw",
                };
            }
        }
        let end = to.unwrap_or_else(Utc::now);
        let start = from.unwrap_or(end - ChronoDuration::hours(6));
        let span = end - start;
        if span <= ChronoDuration::hours(6) {
            "raw"
        } else if span <= ChronoDuration::days(14) {
            "1m"
        } else if span <= ChronoDuration::days(180) {
            "1h"
        } else {
            "1d"
        }
    }

    pub async fn list_readings_resolved(
        &self,
        device_id: &str,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        limit: i64,
        resolution: Option<&str>,
    ) -> Result<(Vec<TelemetryReading>, &'static str)> {
        let res = Self::pick_resolution(from, to, resolution);
        let limit = limit.clamp(1, 2000);
        if res == "raw" {
            return Ok((self.list_readings(device_id, from, to, limit.min(500)).await?, "raw"));
        }
        let table = match res {
            "1m" => "telemetry_agg_1m",
            "1h" => "telemetry_agg_1h",
            _ => "telemetry_agg_1d",
        };
        // table name is from fixed set only
        let sql = format!(
            r#"
            SELECT device_id, key, bucket_ts AS ts, avg_value AS value,
                   min_value, max_value, sample_count
            FROM {table}
            WHERE device_id = ?
              AND (? IS NULL OR bucket_ts >= ?)
              AND (? IS NULL OR bucket_ts <= ?)
            ORDER BY bucket_ts DESC
            LIMIT ?
            "#
        );
        let rows = sqlx::query(&sql)
            .bind(device_id)
            .bind(from.map(|t| t.to_rfc3339()))
            .bind(from.map(|t| t.to_rfc3339()))
            .bind(to.map(|t| t.to_rfc3339()))
            .bind(to.map(|t| t.to_rfc3339()))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        let out = rows
            .into_iter()
            .map(|row| row_to_agg_reading(row, res))
            .collect::<Result<Vec<_>>>()?;
        Ok((out, res))
    }

    pub async fn run_compaction(&self, policy: &StoragePolicy) -> Result<CompactionReport> {
        let now = Utc::now();
        let closed_1m = (now - ChronoDuration::minutes(2)).to_rfc3339();
        let closed_1h = (now - ChronoDuration::hours(1)).to_rfc3339();
        let closed_1d = (now - ChronoDuration::hours(2)).to_rfc3339();

        let (wm_1m, wm_1h, wm_1d) = self.compaction_watermarks().await?;

        let rolled_1m = self
            .rollup_raw_to_1m(&wm_1m, &closed_1m)
            .await
            .unwrap_or(0);
        let rolled_1h = self
            .rollup_table(
                "telemetry_agg_1m",
                "telemetry_agg_1h",
                "hour",
                &wm_1h,
                &closed_1h,
            )
            .await
            .unwrap_or(0);
        let rolled_1d = self
            .rollup_table(
                "telemetry_agg_1h",
                "telemetry_agg_1d",
                "day",
                &wm_1d,
                &closed_1d,
            )
            .await
            .unwrap_or(0);

        // Emergency tighten if approaching the 300GB (or configured) budget.
        let mut raw_hours = policy.raw_retention_hours;
        let mut m_days = policy.agg_1m_retention_days;
        let mut cold_days = policy.cold_retention_days;
        // data_root unknown here — size checked by caller; use DB page count as proxy
        let page_count: i64 = sqlx::query_scalar("PRAGMA page_count")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(0);
        let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(4096);
        let db_bytes = (page_count.saturating_mul(page_size)).max(0) as u64;
        let budget = policy.budget_gb.saturating_mul(1024 * 1024 * 1024);
        if budget > 0 && db_bytes > budget.saturating_mul(85) / 100 {
            raw_hours = raw_hours.min(12);
            m_days = m_days.min(30);
        }
        if budget > 0 && db_bytes > budget.saturating_mul(95) / 100 {
            raw_hours = 6;
            m_days = 14;
            cold_days = cold_days.min(365);
        }

        let raw_cut = (now - ChronoDuration::hours(raw_hours)).to_rfc3339();
        let m_cut = (now - ChronoDuration::days(m_days)).to_rfc3339();
        let cold_cut = (now - ChronoDuration::days(cold_days)).to_rfc3339();

        // Chunked deletes — full-table DELETEs on NTFS held WRITE locks for 5–16s+.
        let mut purged_raw = 0u64;
        for _ in 0..8 {
            let n = sqlx::query(
                "DELETE FROM telemetry_readings WHERE rowid IN (SELECT rowid FROM telemetry_readings WHERE ts < ? LIMIT 5000)",
            )
            .bind(&raw_cut)
            .execute(&self.pool)
            .await?
            .rows_affected();
            purged_raw += n;
            if n < 5000 {
                break;
            }
        }
        // Lightweight orphan prune (bounded)
        sqlx::query(
            r#"
            DELETE FROM telemetry_events
            WHERE rowid IN (
              SELECT e.rowid FROM telemetry_events e
              WHERE NOT EXISTS (
                SELECT 1 FROM telemetry_readings r WHERE r.event_id = e.event_id
              )
              LIMIT 2000
            )
            "#,
        )
        .execute(&self.pool)
        .await
        .ok();

        let purged_1m = sqlx::query(
            "DELETE FROM telemetry_agg_1m WHERE rowid IN (SELECT rowid FROM telemetry_agg_1m WHERE bucket_ts < ? LIMIT 5000)",
        )
        .bind(&m_cut)
        .execute(&self.pool)
        .await?
        .rows_affected();
        let purged_1h = sqlx::query(
            "DELETE FROM telemetry_agg_1h WHERE rowid IN (SELECT rowid FROM telemetry_agg_1h WHERE bucket_ts < ? LIMIT 5000)",
        )
        .bind(&cold_cut)
        .execute(&self.pool)
        .await?
        .rows_affected();
        let purged_1d = sqlx::query(
            "DELETE FROM telemetry_agg_1d WHERE rowid IN (SELECT rowid FROM telemetry_agg_1d WHERE bucket_ts < ? LIMIT 5000)",
        )
        .bind(&cold_cut)
        .execute(&self.pool)
        .await?
        .rows_affected();

        sqlx::query(
            r#"
            UPDATE storage_compaction_state
            SET last_1m_ts = ?, last_1h_ts = ?, last_1d_ts = ?, last_purge_ts = ?, updated_at = ?
            WHERE id = 1
            "#,
        )
        .bind(&closed_1m)
        .bind(&closed_1h)
        .bind(&closed_1d)
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await
        .ok();

        // reclaim freelist occasionally
        if purged_raw + purged_1m > 10_000 {
            sqlx::query("PRAGMA incremental_vacuum(256);")
                .execute(&self.pool)
                .await
                .ok();
        }
        // Flush WAL so disk usage stays near the real DB size (NTFS-friendly).
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE);")
            .execute(&self.pool)
            .await;

        Ok(CompactionReport {
            rolled_1m,
            rolled_1h,
            rolled_1d,
            purged_raw,
            purged_1m,
            purged_1h,
            purged_1d,
            resolution_hint: "raw≤6h · 1m≤14d · 1h≤180d · 1d≤2y".into(),
        })
    }

    async fn compaction_watermarks(&self) -> Result<(String, String, String)> {
        let epoch = "1970-01-01T00:00:00.000Z".to_string();
        let row = sqlx::query(
            "SELECT last_1m_ts, last_1h_ts, last_1d_ts FROM storage_compaction_state WHERE id = 1",
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok((epoch.clone(), epoch.clone(), epoch));
        };
        let m: Option<String> = row.try_get("last_1m_ts")?;
        let h: Option<String> = row.try_get("last_1h_ts")?;
        let d: Option<String> = row.try_get("last_1d_ts")?;
        Ok((
            m.unwrap_or_else(|| epoch.clone()),
            h.unwrap_or_else(|| epoch.clone()),
            d.unwrap_or(epoch),
        ))
    }

    async fn rollup_raw_to_1m(&self, after: &str, before: &str) -> Result<u64> {
        let res = sqlx::query(
            r#"
            INSERT INTO telemetry_agg_1m (device_id, key, bucket_ts, avg_value, min_value, max_value, sample_count)
            SELECT device_id, key,
                   substr(ts, 1, 16) || ':00.000Z' AS bucket_ts,
                   avg(value), min(value), max(value), count(*)
            FROM telemetry_readings
            WHERE ts >= ? AND ts < ?
            GROUP BY device_id, key, substr(ts, 1, 16)
            ON CONFLICT(device_id, key, bucket_ts) DO UPDATE SET
              avg_value = (telemetry_agg_1m.avg_value * telemetry_agg_1m.sample_count
                           + excluded.avg_value * excluded.sample_count)
                          / (telemetry_agg_1m.sample_count + excluded.sample_count),
              min_value = CASE WHEN excluded.min_value < telemetry_agg_1m.min_value
                               THEN excluded.min_value ELSE telemetry_agg_1m.min_value END,
              max_value = CASE WHEN excluded.max_value > telemetry_agg_1m.max_value
                               THEN excluded.max_value ELSE telemetry_agg_1m.max_value END,
              sample_count = telemetry_agg_1m.sample_count + excluded.sample_count
            "#,
        )
        .bind(after)
        .bind(before)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    async fn rollup_table(
        &self,
        from_table: &str,
        to_table: &str,
        grain: &str,
        after: &str,
        before: &str,
    ) -> Result<u64> {
        let bucket_expr = match grain {
            "hour" => "substr(bucket_ts, 1, 13) || ':00:00.000Z'",
            _ => "substr(bucket_ts, 1, 10) || 'T00:00:00.000Z'",
        };
        let group_expr = match grain {
            "hour" => "substr(bucket_ts, 1, 13)",
            _ => "substr(bucket_ts, 1, 10)",
        };
        // from/to tables are fixed callers only
        let sql = format!(
            r#"
            INSERT INTO {to_table} (device_id, key, bucket_ts, avg_value, min_value, max_value, sample_count)
            SELECT device_id, key,
                   {bucket_expr} AS bucket_ts,
                   sum(avg_value * sample_count) / sum(sample_count),
                   min(min_value), max(max_value), sum(sample_count)
            FROM {from_table}
            WHERE bucket_ts >= ? AND bucket_ts < ?
            GROUP BY device_id, key, {group_expr}
            ON CONFLICT(device_id, key, bucket_ts) DO UPDATE SET
              avg_value = excluded.avg_value,
              min_value = CASE WHEN excluded.min_value < {to_table}.min_value
                               THEN excluded.min_value ELSE {to_table}.min_value END,
              max_value = CASE WHEN excluded.max_value > {to_table}.max_value
                               THEN excluded.max_value ELSE {to_table}.max_value END,
              sample_count = excluded.sample_count
            "#
        );
        let res = sqlx::query(&sql)
            .bind(after)
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    pub async fn storage_stats(&self, policy: &StoragePolicy, data_root: &Path) -> Result<StorageStats> {
        let raw_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM telemetry_readings")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(0);
        let agg_1m_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM telemetry_agg_1m")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(0);
        let agg_1h_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM telemetry_agg_1h")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(0);
        let agg_1d_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM telemetry_agg_1d")
            .fetch_one(&self.pool)
            .await
            .unwrap_or(0);

        let db_bytes = dir_size_bytes(data_root);
        let budget_bytes = policy.budget_gb.saturating_mul(1024 * 1024 * 1024);
        Ok(StorageStats {
            policy: policy.clone(),
            raw_rows,
            agg_1m_rows,
            agg_1h_rows,
            agg_1d_rows,
            db_bytes,
            data_root: data_root.display().to_string(),
            budget_bytes,
            budget_ok: db_bytes < budget_bytes,
        })
    }

    // ---- Rules / alerts ----

    pub async fn create_rule(&self, tenant_id: &str, req: CreateRuleRequest) -> Result<Rule> {
        match req.operator.as_str() {
            "gt" | "gte" | "lt" | "lte" | "eq" => {}
            _ => return Err(anyhow!("invalid operator")),
        }
        let id = format!("rul_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        sqlx::query(
            r#"
            INSERT INTO rules (id, tenant_id, name, enabled, metric, operator, threshold, severity, webhook_url, device_id, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(if req.enabled { 1 } else { 0 })
        .bind(&req.metric)
        .bind(&req.operator)
        .bind(req.threshold)
        .bind(&req.severity)
        .bind(&req.webhook_url)
        .bind(&req.device_id)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Rule {
            id,
            tenant_id: tenant_id.to_string(),
            name: req.name,
            enabled: req.enabled,
            metric: req.metric,
            operator: req.operator,
            threshold: req.threshold,
            severity: req.severity,
            webhook_url: req.webhook_url,
            device_id: req.device_id,
            created_at: now,
        })
    }

    pub async fn list_rules(&self, tenant_id: &str) -> Result<Vec<Rule>> {
        let rows = sqlx::query(
            "SELECT id, tenant_id, name, enabled, metric, operator, threshold, severity, webhook_url, device_id, created_at FROM rules WHERE tenant_id = ? ORDER BY created_at DESC",
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_rule).collect()
    }

    pub async fn list_enabled_rules_for_device(&self, device_id: &str) -> Result<Vec<Rule>> {
        let rows = sqlx::query(
            r#"
            SELECT r.id, r.tenant_id, r.name, r.enabled, r.metric, r.operator, r.threshold, r.severity, r.webhook_url, r.device_id, r.created_at
            FROM rules r
            JOIN devices d ON d.tenant_id = r.tenant_id
            WHERE d.id = ? AND r.enabled = 1
              AND (r.device_id IS NULL OR r.device_id = '' OR r.device_id = ?)
            "#,
        )
        .bind(device_id)
        .bind(device_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_rule).collect()
    }

    pub async fn clear_open_alerts(
        &self,
        tenant_id: &str,
        rule_id: &str,
        device_id: &str,
    ) -> Result<u64> {
        let now = Utc::now().to_rfc3339();
        let r = sqlx::query(
            r#"
            UPDATE alerts
            SET status = 'resolved', updated_at = ?, message = message || ' (auto-cleared)'
            WHERE tenant_id = ? AND rule_id = ? AND device_id = ? AND status = 'open'
            "#,
        )
        .bind(now)
        .bind(tenant_id)
        .bind(rule_id)
        .bind(device_id)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected())
    }

    pub async fn set_rule_enabled(&self, tenant_id: &str, rule_id: &str, enabled: bool) -> Result<()> {
        let r = sqlx::query("UPDATE rules SET enabled = ? WHERE id = ? AND tenant_id = ?")
            .bind(if enabled { 1 } else { 0 })
            .bind(rule_id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("rule not found"));
        }
        Ok(())
    }

    pub async fn delete_rule(&self, tenant_id: &str, rule_id: &str) -> Result<()> {
        let r = sqlx::query("DELETE FROM rules WHERE id = ? AND tenant_id = ?")
            .bind(rule_id)
            .bind(tenant_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("rule not found"));
        }
        Ok(())
    }

    pub async fn raise_alert(
        &self,
        tenant_id: &str,
        rule_id: &str,
        device_id: &str,
        message: &str,
        value: f64,
    ) -> Result<Alert> {
        // de-dupe open alerts for same rule+device
        let existing = sqlx::query(
            "SELECT id FROM alerts WHERE rule_id = ? AND device_id = ? AND status = 'open' LIMIT 1",
        )
        .bind(rule_id)
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(row) = existing {
            let id: String = row.try_get("id")?;
            return self
                .get_alert(tenant_id, &id)
                .await?
                .ok_or_else(|| anyhow!("alert missing"));
        }
        let id = format!("alt_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let severity: Option<String> = sqlx::query_scalar("SELECT severity FROM rules WHERE id = ?")
            .bind(rule_id)
            .fetch_optional(&self.pool)
            .await?
            .flatten();
        sqlx::query(
            r#"
            INSERT INTO alerts (id, tenant_id, rule_id, device_id, status, message, value, severity, created_at, updated_at)
            VALUES (?, ?, ?, ?, 'open', ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(rule_id)
        .bind(device_id)
        .bind(message)
        .bind(value)
        .bind(&severity)
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Alert {
            id,
            tenant_id: tenant_id.to_string(),
            rule_id: rule_id.to_string(),
            device_id: device_id.to_string(),
            status: "open".into(),
            message: message.to_string(),
            value: Some(value),
            severity,
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn list_alerts(&self, tenant_id: &str, status: Option<&str>) -> Result<Vec<Alert>> {
        let rows = if let Some(status) = status {
            sqlx::query(
                "SELECT id, tenant_id, rule_id, device_id, status, message, value, severity, created_at, updated_at FROM alerts WHERE tenant_id = ? AND status = ? ORDER BY created_at DESC",
            )
            .bind(tenant_id)
            .bind(status)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                "SELECT id, tenant_id, rule_id, device_id, status, message, value, severity, created_at, updated_at FROM alerts WHERE tenant_id = ? ORDER BY created_at DESC",
            )
            .bind(tenant_id)
            .fetch_all(&self.pool)
            .await?
        };
        rows.into_iter().map(row_to_alert).collect()
    }

    pub async fn get_alert(&self, tenant_id: &str, id: &str) -> Result<Option<Alert>> {
        let row = sqlx::query(
            "SELECT id, tenant_id, rule_id, device_id, status, message, value, severity, created_at, updated_at FROM alerts WHERE id = ? AND tenant_id = ?",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_alert).transpose()
    }

    pub async fn update_alert_status(
        &self,
        tenant_id: &str,
        id: &str,
        status: &str,
    ) -> Result<Alert> {
        match status {
            "acked" | "resolved" | "open" => {}
            _ => return Err(anyhow!("invalid alert status")),
        }
        let now = Utc::now();
        let r = sqlx::query(
            "UPDATE alerts SET status = ?, updated_at = ? WHERE id = ? AND tenant_id = ?",
        )
        .bind(status)
        .bind(now.to_rfc3339())
        .bind(id)
        .bind(tenant_id)
        .execute(&self.pool)
        .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("alert not found"));
        }
        self.get_alert(tenant_id, id)
            .await?
            .ok_or_else(|| anyhow!("alert missing"))
    }

    pub fn rule_matches(op: &str, value: f64, threshold: f64) -> bool {
        match op {
            "gt" => value > threshold,
            "gte" => value >= threshold,
            "lt" => value < threshold,
            "lte" => value <= threshold,
            "eq" => (value - threshold).abs() < f64::EPSILON,
            _ => false,
        }
    }

    // ---- OTA ----

    pub async fn create_firmware(
        &self,
        tenant_id: &str,
        req: CreateFirmwareRequest,
    ) -> Result<Firmware> {
        let id = format!("fw_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO firmware (id, tenant_id, version, url, checksum, notes, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(&req.version)
        .bind(&req.url)
        .bind(&req.checksum)
        .bind(&req.notes)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Firmware {
            id,
            tenant_id: tenant_id.to_string(),
            version: req.version,
            url: req.url,
            checksum: req.checksum,
            notes: req.notes,
            created_at: now,
        })
    }

    pub async fn list_firmware(&self, tenant_id: &str) -> Result<Vec<Firmware>> {
        let rows = sqlx::query(
            "SELECT id, tenant_id, version, url, checksum, notes, created_at FROM firmware WHERE tenant_id = ? ORDER BY created_at DESC",
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(Firmware {
                    id: r.try_get("id")?,
                    tenant_id: r.try_get("tenant_id")?,
                    version: r.try_get("version")?,
                    url: r.try_get("url")?,
                    checksum: r.try_get("checksum")?,
                    notes: r.try_get("notes")?,
                    created_at: parse_ts(r.try_get("created_at")?)?,
                })
            })
            .collect()
    }

    pub async fn get_firmware_by_version(
        &self,
        tenant_id: &str,
        version: &str,
    ) -> Result<Option<Firmware>> {
        let row = sqlx::query(
            "SELECT id, tenant_id, version, url, checksum, notes, created_at FROM firmware WHERE tenant_id = ? AND version = ?",
        )
        .bind(tenant_id)
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(Firmware {
                id: r.try_get("id")?,
                tenant_id: r.try_get("tenant_id")?,
                version: r.try_get("version")?,
                url: r.try_get("url")?,
                checksum: r.try_get("checksum")?,
                notes: r.try_get("notes")?,
                created_at: parse_ts(r.try_get("created_at")?)?,
            })
        })
        .transpose()
    }

    pub async fn set_device_ota_target(
        &self,
        tenant_id: &str,
        device_id: &str,
        version: &str,
    ) -> Result<DeviceOta> {
        let now = Utc::now();
        let r = sqlx::query(
            r#"
            INSERT INTO device_ota (device_id, tenant_id, target_version, reported_version, status, updated_at)
            VALUES (?, ?, ?, NULL, 'pending', ?)
            ON CONFLICT(device_id) DO UPDATE SET
              target_version = excluded.target_version,
              status = 'pending',
              updated_at = excluded.updated_at
            "#,
        )
        .bind(device_id)
        .bind(tenant_id)
        .bind(version)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        if r.rows_affected() == 0 {
            return Err(anyhow!("ota update failed"));
        }
        self.get_device_ota(device_id)
            .await?
            .ok_or_else(|| anyhow!("ota missing"))
    }

    pub async fn get_device_ota(&self, device_id: &str) -> Result<Option<DeviceOta>> {
        let row = sqlx::query(
            "SELECT device_id, tenant_id, target_version, reported_version, status, updated_at FROM device_ota WHERE device_id = ?",
        )
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(DeviceOta {
                device_id: r.try_get("device_id")?,
                tenant_id: r.try_get("tenant_id")?,
                target_version: r.try_get("target_version")?,
                reported_version: r.try_get("reported_version")?,
                status: r.try_get("status")?,
                updated_at: parse_ts(r.try_get("updated_at")?)?,
            })
        })
        .transpose()
    }

    /// Seed ThingsBoard-like sample dashboards once per tenant.
    pub async fn ensure_sample_dashboards(&self, tenant_id: &str) -> Result<usize> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM dashboards WHERE tenant_id = ?",
        )
        .bind(tenant_id)
        .fetch_one(&self.pool)
        .await?;
        if count > 0 {
            return Ok(0);
        }
        let mut created = 0usize;
        for (key, title, description, configuration) in sample_dashboard_templates() {
            self.insert_dashboard(
                tenant_id,
                title,
                Some(description.to_string()),
                Some(key.to_string()),
                configuration,
            )
            .await?;
            created += 1;
        }
        Ok(created)
    }

    pub async fn list_dashboards(&self, tenant_id: &str) -> Result<Vec<Dashboard>> {
        let rows = sqlx::query(
            r#"
            SELECT id, tenant_id, title, description, template_key, configuration, created_at, updated_at
            FROM dashboards WHERE tenant_id = ? ORDER BY title
            "#,
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(row_to_dashboard).collect()
    }

    pub async fn get_dashboard(&self, tenant_id: &str, id: &str) -> Result<Option<Dashboard>> {
        let row = sqlx::query(
            r#"
            SELECT id, tenant_id, title, description, template_key, configuration, created_at, updated_at
            FROM dashboards WHERE tenant_id = ? AND id = ?
            "#,
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_dashboard).transpose()
    }

    pub async fn create_dashboard(
        &self,
        tenant_id: &str,
        req: CreateDashboardRequest,
    ) -> Result<Dashboard> {
        let title = req.title.trim();
        if title.is_empty() {
            return Err(anyhow!("title required"));
        }
        let configuration = if let Some(cfg) = req.configuration {
            cfg
        } else if let Some(key) = req.template_key.as_deref() {
            sample_dashboard_templates()
                .into_iter()
                .find(|(k, _, _, _)| *k == key)
                .map(|(_, _, _, cfg)| cfg)
                .unwrap_or_else(empty_dashboard_configuration)
        } else {
            empty_dashboard_configuration()
        };
        self.insert_dashboard(
            tenant_id,
            title,
            req.description,
            req.template_key,
            configuration,
        )
        .await
    }

    pub async fn update_dashboard(
        &self,
        tenant_id: &str,
        id: &str,
        req: UpdateDashboardRequest,
    ) -> Result<Dashboard> {
        let existing = self
            .get_dashboard(tenant_id, id)
            .await?
            .ok_or_else(|| anyhow!("dashboard not found"))?;
        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.title);
        let description = req.description.or(existing.description);
        let configuration = req.configuration.unwrap_or(existing.configuration);
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            UPDATE dashboards
            SET title = ?, description = ?, configuration = ?, updated_at = ?
            WHERE tenant_id = ? AND id = ?
            "#,
        )
        .bind(title)
        .bind(&description)
        .bind(configuration.to_string())
        .bind(&now)
        .bind(tenant_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        self.get_dashboard(tenant_id, id)
            .await?
            .ok_or_else(|| anyhow!("dashboard missing after update"))
    }

    pub async fn delete_dashboard(&self, tenant_id: &str, id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM dashboards WHERE tenant_id = ? AND id = ?")
            .bind(tenant_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    async fn insert_dashboard(
        &self,
        tenant_id: &str,
        title: &str,
        description: Option<String>,
        template_key: Option<String>,
        configuration: Value,
    ) -> Result<Dashboard> {
        let id = format!("dbd_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let now_s = now.to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO dashboards
              (id, tenant_id, title, description, template_key, configuration, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(tenant_id)
        .bind(title)
        .bind(&description)
        .bind(&template_key)
        .bind(configuration.to_string())
        .bind(&now_s)
        .bind(&now_s)
        .execute(&self.pool)
        .await?;
        Ok(Dashboard {
            id,
            tenant_id: tenant_id.to_string(),
            title: title.to_string(),
            description,
            template_key,
            configuration,
            created_at: now,
            updated_at: now,
        })
    }
}

fn empty_dashboard_configuration() -> Value {
    json!({
        "columns": 24,
        "margin": 8,
        "backgroundColor": "#f5f7fa",
        "widgets": []
    })
}

/// Built-in layouts mirroring common ThingsBoard starter boards.
fn sample_dashboard_templates() -> Vec<(&'static str, &'static str, &'static str, Value)> {
    vec![
        (
            "tenant_overview",
            "Tenant Overview",
            "ThingsBoard-style home board: KPI cards, device list, alarm desk",
            json!({
                "columns": 24,
                "margin": 8,
                "backgroundColor": "#f5f7fa",
                "widgets": [
                    {
                        "id": "w_kpi_devices",
                        "type": "entity_count",
                        "title": "Devices",
                        "icon": "devices_other",
                        "col": 0, "row": 0, "sizeX": 6, "sizeY": 3,
                        "config": { "entity": "devices", "tone": "default" }
                    },
                    {
                        "id": "w_kpi_online",
                        "type": "entity_count",
                        "title": "Seen recently",
                        "icon": "sensors",
                        "col": 6, "row": 0, "sizeX": 6, "sizeY": 3,
                        "config": { "entity": "devices_seen", "tone": "ok" }
                    },
                    {
                        "id": "w_kpi_alarms",
                        "type": "entity_count",
                        "title": "Open alarms",
                        "icon": "notifications_active",
                        "col": 12, "row": 0, "sizeX": 6, "sizeY": 3,
                        "config": { "entity": "alarms_open", "tone": "danger" }
                    },
                    {
                        "id": "w_kpi_rules",
                        "type": "entity_count",
                        "title": "Active rules",
                        "icon": "account_tree",
                        "col": 18, "row": 0, "sizeX": 6, "sizeY": 3,
                        "config": { "entity": "rules_active", "tone": "default" }
                    },
                    {
                        "id": "w_devices",
                        "type": "device_table",
                        "title": "Devices",
                        "icon": "table_rows",
                        "col": 0, "row": 3, "sizeX": 12, "sizeY": 8,
                        "config": { "limit": 8 }
                    },
                    {
                        "id": "w_alarms",
                        "type": "alarm_table",
                        "title": "Latest alarms",
                        "icon": "notification_important",
                        "col": 12, "row": 3, "sizeX": 12, "sizeY": 8,
                        "config": { "status": "open", "limit": 8 }
                    }
                ]
            }),
        ),
        (
            "device_monitoring",
            "Device Monitoring",
            "Telemetry-focused board (binds to first device when deviceId empty)",
            json!({
                "columns": 24,
                "margin": 8,
                "backgroundColor": "#f5f7fa",
                "widgets": [
                    {
                        "id": "w_md",
                        "type": "markdown",
                        "title": "How this board works",
                        "col": 0, "row": 0, "sizeX": 24, "sizeY": 2,
                        "config": {
                            "text": "Mirrors ThingsBoard Device telemetry dashboards. Latest KPI cards + timeseries chart. Set config.deviceId on widgets to pin a device."
                        }
                    },
                    {
                        "id": "w_temp",
                        "type": "value_card",
                        "title": "Temperature",
                        "icon": "thermostat",
                        "col": 0, "row": 2, "sizeX": 6, "sizeY": 4,
                        "config": { "deviceId": null, "key": "temp", "unit": "°C", "decimals": 1 }
                    },
                    {
                        "id": "w_hum",
                        "type": "value_card",
                        "title": "Humidity",
                        "icon": "water_drop",
                        "col": 6, "row": 2, "sizeX": 6, "sizeY": 4,
                        "config": { "deviceId": null, "key": "humidity", "unit": "%", "decimals": 0 }
                    },
                    {
                        "id": "w_attrs",
                        "type": "attributes_card",
                        "title": "Server attributes",
                        "icon": "tune",
                        "col": 12, "row": 2, "sizeX": 12, "sizeY": 4,
                        "config": { "deviceId": null, "scope": "server" }
                    },
                    {
                        "id": "w_latest",
                        "type": "latest_telemetry",
                        "title": "Latest telemetry",
                        "icon": "speed",
                        "col": 0, "row": 6, "sizeX": 8, "sizeY": 6,
                        "config": { "deviceId": null }
                    },
                    {
                        "id": "w_chart",
                        "type": "timeseries",
                        "title": "Telemetry history",
                        "icon": "show_chart",
                        "col": 8, "row": 6, "sizeX": 16, "sizeY": 8,
                        "config": { "deviceId": null, "limit": 100 }
                    },
                    {
                        "id": "w_shadow",
                        "type": "shadow_card",
                        "title": "Reported shadow",
                        "icon": "cloud",
                        "col": 0, "row": 12, "sizeX": 8, "sizeY": 4,
                        "config": { "deviceId": null }
                    }
                ]
            }),
        ),
        (
            "alarm_desk",
            "Alarm Desk",
            "Operations desk: open alarms + severity KPIs (ThingsBoard Alarm widgets)",
            json!({
                "columns": 24,
                "margin": 8,
                "backgroundColor": "#f5f7fa",
                "widgets": [
                    {
                        "id": "w_open",
                        "type": "entity_count",
                        "title": "Active",
                        "icon": "warning",
                        "col": 0, "row": 0, "sizeX": 8, "sizeY": 3,
                        "config": { "entity": "alarms_open", "tone": "danger" }
                    },
                    {
                        "id": "w_acked",
                        "type": "entity_count",
                        "title": "Acknowledged",
                        "icon": "done_all",
                        "col": 8, "row": 0, "sizeX": 8, "sizeY": 3,
                        "config": { "entity": "alarms_acked", "tone": "warn" }
                    },
                    {
                        "id": "w_all",
                        "type": "entity_count",
                        "title": "All alarms",
                        "icon": "list_alt",
                        "col": 16, "row": 0, "sizeX": 8, "sizeY": 3,
                        "config": { "entity": "alarms_all", "tone": "default" }
                    },
                    {
                        "id": "w_alarm_table",
                        "type": "alarm_table",
                        "title": "Alarm details",
                        "icon": "notifications_active",
                        "col": 0, "row": 3, "sizeX": 24, "sizeY": 10,
                        "config": { "status": "", "limit": 50 }
                    }
                ]
            }),
        ),
    ]
}

fn row_to_dashboard(row: sqlx::sqlite::SqliteRow) -> Result<Dashboard> {
    let cfg: String = row.try_get("configuration")?;
    Ok(Dashboard {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        template_key: row.try_get("template_key")?,
        configuration: serde_json::from_str(&cfg).unwrap_or_else(|_| empty_dashboard_configuration()),
        created_at: parse_ts(row.try_get("created_at")?)?,
        updated_at: parse_ts(row.try_get("updated_at")?)?,
    })
}

fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("ah_{}", hex::encode(bytes))
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn hash_password(password: &str) -> String {
    use argon2::password_hash::{PasswordHasher, SaltString};
    use argon2::Argon2;
    let salt = SaltString::generate(&mut rand::thread_rng());
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("argon2 hash")
        .to_string()
}

fn verify_password(password: &str, stored: &str) -> bool {
    if stored.starts_with("$argon2") {
        use argon2::password_hash::{PasswordHash, PasswordVerifier};
        use argon2::Argon2;
        let Ok(parsed) = PasswordHash::new(stored) else {
            return false;
        };
        return Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
    }
    // Legacy peppered SHA-256 (pre-0.2.0)
    let legacy = hash_token(&format!("ah$v1$server_ah${password}"));
    constant_time_eq(stored, &legacy)
}

async fn with_busy_retry<F, Fut, T>(label: &str, mut make: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut attempt = 0u32;
    loop {
        match make().await {
            Ok(v) => return Ok(v),
            Err(err) => {
                let msg = err.to_string();
                let busy = msg.contains("database is locked")
                    || msg.contains("SQLITE_BUSY")
                    || msg.contains("code: 5)");
                if busy && attempt < 8 {
                    attempt += 1;
                    let delay_ms = 80u64 * u64::from(attempt).pow(2);
                    tracing::warn!(%label, attempt, delay_ms, "sqlite busy — retry");
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    continue;
                }
                return Err(err);
            }
        }
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    use subtle::ConstantTimeEq;
    let aa = a.as_bytes();
    let bb = b.as_bytes();
    if aa.len() != bb.len() {
        // still compare against self to keep rough timing
        let _ = aa.ct_eq(aa);
        return false;
    }
    bool::from(aa.ct_eq(bb))
}

fn validate_point(point: &TelemetryPoint) -> Result<()> {
    if point.key.is_empty() || point.key.len() > 128 {
        return Err(anyhow!("invalid metric key"));
    }
    if !point.value.is_finite() {
        return Err(anyhow!("metric value must be finite"));
    }
    Ok(())
}

async fn merge_reported_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    device_id: &str,
    patch: &Value,
) -> Result<()> {
    let row = sqlx::query("SELECT reported FROM device_shadows WHERE device_id = ?")
        .bind(device_id)
        .fetch_optional(&mut **tx)
        .await?;
    let Some(row) = row else {
        return Err(anyhow!("device not found"));
    };
    let current = parse_json(row.try_get::<String, _>("reported")?)?;
    let merged = shallow_merge(&current, patch);
    sqlx::query("UPDATE device_shadows SET reported = ?, updated_at = ? WHERE device_id = ?")
        .bind(merged.to_string())
        .bind(Utc::now().to_rfc3339())
        .bind(device_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn touch_last_seen(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    device_id: &str,
    ts: DateTime<Utc>,
) -> Result<()> {
    sqlx::query("UPDATE devices SET last_seen = ? WHERE id = ?")
        .bind(ts.to_rfc3339())
        .bind(device_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn shallow_merge(base: &Value, patch: &Value) -> Value {
    match (base, patch) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                out.insert(k.clone(), v.clone());
            }
            Value::Object(out)
        }
        _ => patch.clone(),
    }
}

fn row_to_profile(row: sqlx::sqlite::SqliteRow) -> Result<DeviceProfile> {
    Ok(DeviceProfile {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        transport: row.try_get("transport")?,
        default_keys: parse_json(row.try_get::<String, _>("default_keys")?)?,
        config: parse_json(row.try_get::<String, _>("config")?)?,
        created_at: parse_ts(row.try_get("created_at")?)?,
    })
}

fn row_to_device(row: sqlx::sqlite::SqliteRow) -> Result<Device> {
    let status_s: String = row.try_get("status")?;
    let status = DeviceStatus::parse(&status_s).ok_or_else(|| anyhow!("bad status"))?;
    let last_seen: Option<String> = row.try_get("last_seen")?;
    let tenant_id: Option<String> = row.try_get("tenant_id").ok();
    let profile_id: Option<String> = row.try_get("profile_id").ok().flatten();
    let labels_s: Option<String> = row.try_get("labels").ok();
    Ok(Device {
        id: row.try_get("id")?,
        tenant_id: tenant_id.unwrap_or_default(),
        name: row.try_get("name")?,
        status,
        profile_id,
        labels: labels_s
            .map(parse_json)
            .transpose()?
            .unwrap_or_else(|| json!({})),
        created_at: parse_ts(row.try_get("created_at")?)?,
        last_seen: last_seen.map(parse_ts).transpose()?,
    })
}

fn row_to_reading(row: sqlx::sqlite::SqliteRow) -> Result<TelemetryReading> {
    Ok(TelemetryReading {
        device_id: row.try_get("device_id")?,
        event_id: Uuid::parse_str(&row.try_get::<String, _>("event_id")?)?,
        ts: parse_ts(row.try_get("ts")?)?,
        key: row.try_get("key")?,
        value: row.try_get("value")?,
        metadata: parse_json(row.try_get::<String, _>("metadata")?)?,
    })
}

fn row_to_agg_reading(row: sqlx::sqlite::SqliteRow, resolution: &str) -> Result<TelemetryReading> {
    let device_id: String = row.try_get("device_id")?;
    let key: String = row.try_get("key")?;
    let ts: String = row.try_get("ts")?;
    let min_value: f64 = row.try_get("min_value")?;
    let max_value: f64 = row.try_get("max_value")?;
    let sample_count: i64 = row.try_get("sample_count")?;
    Ok(TelemetryReading {
        device_id,
        event_id: Uuid::nil(),
        ts: parse_ts(ts)?,
        key,
        value: row.try_get("value")?,
        metadata: json!({
            "resolution": resolution,
            "min": min_value,
            "max": max_value,
            "samples": sample_count,
            "unit": "avg"
        }),
    })
}

fn dir_size_bytes(path: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let mut total = 0u64;
        let Ok(rd) = std::fs::read_dir(p) else {
            return 0;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                total = total.saturating_add(walk(&path));
            } else if let Ok(meta) = e.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    walk(path)
}

fn row_to_rule(row: sqlx::sqlite::SqliteRow) -> Result<Rule> {
    let enabled: i64 = row.try_get("enabled")?;
    let device_id: Option<String> = row.try_get("device_id").ok().flatten();
    Ok(Rule {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        name: row.try_get("name")?,
        enabled: enabled != 0,
        metric: row.try_get("metric")?,
        operator: row.try_get("operator")?,
        threshold: row.try_get("threshold")?,
        severity: row.try_get("severity")?,
        webhook_url: row.try_get("webhook_url")?,
        device_id,
        created_at: parse_ts(row.try_get("created_at")?)?,
    })
}

fn row_to_alert(row: sqlx::sqlite::SqliteRow) -> Result<Alert> {
    Ok(Alert {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        rule_id: row.try_get("rule_id")?,
        device_id: row.try_get("device_id")?,
        status: row.try_get("status")?,
        message: row.try_get("message")?,
        value: row.try_get("value")?,
        severity: row.try_get("severity").ok().flatten(),
        created_at: parse_ts(row.try_get("created_at")?)?,
        updated_at: parse_ts(row.try_get("updated_at")?)?,
    })
}

fn parse_ts(s: String) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(&s)
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|_| s.parse::<DateTime<Utc>>())
        .context("parse timestamp")
}

fn parse_json(s: String) -> Result<Value> {
    Ok(serde_json::from_str(&s).unwrap_or(Value::Object(Default::default())))
}

fn split_sql(sql: &str) -> Vec<String> {
    sql.split(';')
        .map(|chunk| {
            chunk
                .lines()
                .filter(|l| !l.trim().starts_with("--"))
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn load_migrations(path: &Path) -> Result<String> {
    let mut files: Vec<_> = std::fs::read_dir(path)
        .with_context(|| format!("read migrations {}", path.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map(|x| x == "sql").unwrap_or(false))
        .map(|e| e.path())
        .collect();
    files.sort();
    let mut out = String::new();
    for f in files {
        // skip postgres/ subdir files — only top-level .sql
        if f.parent() != Some(path) {
            continue;
        }
        out.push_str(&std::fs::read_to_string(&f)?);
        out.push('\n');
    }
    Ok(out)
}
