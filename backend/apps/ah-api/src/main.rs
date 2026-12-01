use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ah_domain::{
    commands_topic, ota_topic, shadow_desired_topic, AuthContext, CommandRequest,
    CreateDashboardRequest, CreateDeviceProfileRequest, CreateDeviceRequest, CreateFirmwareRequest,
    CreateRuleRequest, DeviceStatus, EventKind, NormalizedEvent, Role, TelemetryBatch,
    UpdateDashboardRequest,
};
use ah_storage::{load_migrations, StoragePolicy, Store};
use anyhow::{Context, Result};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use rumqttc::{AsyncClient, MqttOptions, QoS};
use serde::Deserialize;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{info, warn};

#[derive(Clone)]
struct AppState {
    store: Store,
    /// Rotates every process start — clients compare this to force logout.
    boot_id: String,
    server_security_key: String,
    mqtt: Arc<Mutex<AsyncClient>>,
    login_guard: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    storage_policy: StoragePolicy,
    data_root: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ah_api=info,tower_http=info".into()),
        )
        .init();

    let root_hint = std::env::var("SERVER_AH_ROOT").ok();
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite:../data/server_ah.db".into());
    let migrations_dir = PathBuf::from(
        std::env::var("MIGRATIONS_DIR").unwrap_or_else(|_| "../../migrations".into()),
    );
    let bootstrap_key =
        std::env::var("ADMIN_API_KEY").unwrap_or_else(|_| "ah_admin_dev_change_me".into());
    let admin_email = std::env::var("ADMIN_EMAIL").unwrap_or_else(|_| "admin".into());
    let admin_password =
        std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "stm21f103C8T6".into());
    let data_root = std::env::var("DATA_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            root_hint
                .as_ref()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(".."))
                .join("data")
        });
    let data_dir = data_root.clone();
    let storage_policy = StoragePolicy::from_env();
    let server_security_key = load_or_create_security_key(
        &std::env::var("SERVER_SECURITY_KEY").ok(),
        &data_dir.join("server_security_key.txt"),
    )?;
    let mqtt_host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mqtt_port: u16 = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1883);
    // Default bind loopback only — expose publicly via ah-gateway TLS.
    let listen = std::env::var("API_LISTEN").unwrap_or_else(|_| "127.0.0.1:8090".into());
    let boot_id = uuid::Uuid::new_v4().simple().to_string();

    let store = Store::connect(&database_url).await?;
    let sql = load_migrations(&migrations_dir)?;
    store.migrate(&sql).await?;
    let (tenant, _) = store
        .bootstrap_defaults(&admin_email, &admin_password, &bootstrap_key)
        .await?;
    let revoked = store.revoke_all_api_keys().await?;
    info!(tenant_id = %tenant.id, admin = %admin_email, "bootstrap ready");
    info!(revoked, boot_id = %boot_id, "revoked all API sessions — clients must log in again");
    info!("user provisioning requires X-Server-Security-Key header");

    let mut opts = MqttOptions::new("ah-api", &mqtt_host, mqtt_port);
    opts.set_keep_alive(Duration::from_secs(30));
    let (client, mut eventloop) = AsyncClient::new(opts, 64);
    tokio::spawn(async move {
        loop {
            match eventloop.poll().await {
                Ok(_) => {}
                Err(err) => {
                    warn!(?err, "api mqtt eventloop error");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    });

    let state = AppState {
        store: store.clone(),
        boot_id,
        server_security_key,
        mqtt: Arc::new(Mutex::new(client)),
        login_guard: Arc::new(Mutex::new(HashMap::new())),
        storage_policy: storage_policy.clone(),
        data_root: data_root.clone(),
    };

    // Hot→warm→cold compaction (deferred so boot login isn't blocked by NTFS locks).
    {
        let store = store.clone();
        let policy = storage_policy.clone();
        let data_root = data_root.clone();
        tokio::spawn(async move {
            let delay_secs: u64 = std::env::var("COMPACTION_DELAY_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(180);
            let every_secs: u64 = std::env::var("COMPACTION_INTERVAL_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(900);
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            let mut ticker = tokio::time::interval(Duration::from_secs(every_secs));
            loop {
                ticker.tick().await;
                if std::env::var("COMPACTION_DISABLED").ok().as_deref() == Some("1") {
                    continue;
                }
                match store.run_compaction(&policy).await {
                    Ok(rep) => {
                        info!(
                            rolled_1m = rep.rolled_1m,
                            rolled_1h = rep.rolled_1h,
                            rolled_1d = rep.rolled_1d,
                            purged_raw = rep.purged_raw,
                            "telemetry compaction ok"
                        );
                        if let Ok(stats) = store.storage_stats(&policy, &data_root).await {
                            if !stats.budget_ok {
                                warn!(
                                    db_bytes = stats.db_bytes,
                                    budget_bytes = stats.budget_bytes,
                                    "storage budget exceeded — check retention / HDD free space"
                                );
                            }
                        }
                    }
                    Err(err) => warn!(?err, "telemetry compaction failed"),
                }
            }
        });
    }

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/auth/boot", get(auth_boot))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/session", get(auth_session))
        .route("/api/v1/system/connectivity", get(connectivity))
        .route("/api/v1/system/storage", get(storage_status))
        .route("/api/v1/tenants", get(list_tenants).post(create_tenant))
        .route("/api/v1/users", post(create_user))
        .route("/api/v1/api-keys", post(create_api_key))
        .route("/api/v1/devices", get(list_devices).post(create_device))
        .route(
            "/api/v1/devices/{id}",
            get(get_device).delete(delete_device),
        )
        .route("/api/v1/devices/{id}/status", post(set_device_status))
        .route("/api/v1/devices/{id}/token", post(rotate_device_token))
        .route("/api/v1/devices/{id}/shadow", get(get_shadow).put(set_desired))
        .route("/api/v1/devices/{id}/telemetry", get(list_telemetry))
        .route("/api/v1/devices/{id}/telemetry/latest", get(latest_telemetry))
        .route("/api/v1/devices/{id}/commands", post(send_command))
        .route("/api/v1/devices/{id}/ota", get(get_ota).post(set_ota))
        .route(
            "/api/v1/devices/{id}/attributes",
            get(list_device_attributes).post(upsert_device_attributes),
        )
        .route(
            "/api/v1/devices/{id}/attributes/{scope}/{key}",
            axum::routing::delete(delete_device_attribute),
        )
        .route(
            "/api/v1/device-profiles",
            get(list_device_profiles).post(create_device_profile),
        )
        .route(
            "/api/v1/device-profiles/{id}",
            get(get_device_profile).delete(delete_device_profile),
        )
        .route("/api/v1/rules", get(list_rules).post(create_rule))
        .route("/api/v1/rules/{id}/enable", post(enable_rule))
        .route("/api/v1/rules/{id}/disable", post(disable_rule))
        .route("/api/v1/rules/{id}", axum::routing::delete(delete_rule))
        .route("/api/v1/alerts", get(list_alerts))
        .route("/api/v1/alerts/{id}/ack", post(ack_alert))
        .route("/api/v1/alerts/{id}/resolve", post(resolve_alert))
        .route("/api/v1/firmware", get(list_firmware).post(create_firmware))
        .route(
            "/api/v1/dashboards",
            get(list_dashboards).post(create_dashboard),
        )
        .route(
            "/api/v1/dashboards/{id}",
            get(get_dashboard)
                .put(update_dashboard)
                .delete(delete_dashboard),
        )
        .route("/api/v1/dashboard-templates", get(list_dashboard_templates))
        .route("/api/v1/audit", get(list_audit))
        // ThingsBoard-style HTTP transport (device token auth, no user session)
        .route(
            "/api/v1/http/{device_id}/telemetry",
            post(http_device_telemetry),
        )
        .route(
            "/api/v1/http/{device_id}/attributes",
            post(http_device_attributes).get(http_device_get_attributes),
        )
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("bind {listen}"))?;
    info!(%listen, "ah-api listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "service": "ah-api",
        "version": env!("CARGO_PKG_VERSION"),
        "boot_id": state.boot_id,
    }))
}

/// Public: console polls this and forces logout when boot_id changes (server restart).
async fn auth_boot(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({ "boot_id": state.boot_id }))
}

/// How remote IoT devices should reach MQTT (LAN / Tailscale / public override).
async fn connectivity(
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let _ = auth(&headers, &state, Role::Viewer).await?;
    let lan = std::env::var("MQTT_PUBLIC_HOST")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(detect_lan_ipv4);
    let tailscale = detect_tailscale_ipv4();
    let tcp_port: u16 = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1883);
    let tls_port: u16 = std::env::var("MQTT_TLS_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8883);

    let mut endpoints = Vec::new();
    if let Some(ip) = &lan {
        endpoints.push(json!({
            "name": "LAN / public host",
            "host": ip,
            "tcp": format!("mqtt://{ip}:{tcp_port}"),
            "tls": format!("mqtts://{ip}:{tls_port}"),
            "recommended_for": "same Wi-Fi or port-forwarded WAN",
        }));
    }
    if let Some(ip) = &tailscale {
        endpoints.push(json!({
            "name": "Tailscale",
            "host": ip,
            "tcp": format!("mqtt://{ip}:{tcp_port}"),
            "tls": format!("mqtts://{ip}:{tls_port}"),
            "recommended_for": "devices on other networks (no router port-forward)",
        }));
    }

    Ok(Json(json!({
        "ok": true,
        "auth": {
            "username": "device_id",
            "password": "device_token",
            "note": "Create device in console; token is shown once"
        },
        "topics": {
            "telemetry_pub": "ah/v1/{device_id}/telemetry",
            "reported_pub": "ah/v1/{device_id}/shadow/reported",
            "desired_sub": "ah/v1/{device_id}/shadow/desired",
            "commands_sub": "ah/v1/{device_id}/commands",
            "ota_sub": "ah/v1/{device_id}/ota"
        },
        "ports": { "tcp": tcp_port, "tls": tls_port },
        "lan_ip": lan,
        "tailscale_ip": tailscale,
        "endpoints": endpoints,
        "docs": "docs/remote-devices.md"
    })))
}

fn detect_lan_ipv4() -> Option<String> {
    let out = std::process::Command::new("ip")
        .args(["-4", "route", "get", "1.1.1.1"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.split_whitespace();
    while let Some(p) = parts.next() {
        if p == "src" {
            return parts.next().map(|s| s.to_string());
        }
    }
    None
}

fn detect_tailscale_ipv4() -> Option<String> {
    let out = std::process::Command::new("tailscale")
        .args(["ip", "-4"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let ip = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if ip.is_empty() {
        None
    } else {
        Some(ip)
    }
}

async fn auth_session(
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(json!({
        "ok": true,
        "boot_id": state.boot_id,
        "user_id": ctx.user_id,
        "tenant_id": ctx.tenant_id,
        "role": ctx.role,
        "email": ctx.email,
    })))
}

async fn auth(
    headers: &HeaderMap,
    state: &AppState,
    required: Role,
) -> Result<AuthContext, (StatusCode, String)> {
    let raw = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .or_else(|| headers.get("x-admin-key").and_then(|v| v.to_str().ok()))
        .unwrap_or("");

    if raw.is_empty() {
        return Err((StatusCode::UNAUTHORIZED, "missing credentials".into()));
    }

    // No immortal legacy ADMIN_API_KEY bypass — sessions must come from login
    // (revoked on every process restart).
    let ctx = state
        .store
        .authenticate_api_key(raw)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::UNAUTHORIZED, "invalid api key".into()))?;
    if !ctx.role.allows(required) {
        return Err((StatusCode::FORBIDDEN, "insufficient role".into()));
    }
    Ok(ctx)
}

#[derive(Deserialize)]
struct LoginReq {
    /// Username or email (bootstrap admin is `admin`)
    email: String,
    password: String,
    #[serde(default)]
    tenant_id: Option<String>,
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let identity = req.email.trim().to_lowercase();
    if identity.is_empty() || req.password.is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "credentials required".into()));
    }
    check_login_rate(&state, &identity).await?;

    let ctx = state
        .store
        .login(
            &identity,
            &req.password,
            req.tenant_id.as_deref(),
        )
        .await
        .map_err(internal)?;

    if ctx.is_none() {
        register_login_failure(&state, &identity).await;
        return Err((StatusCode::UNAUTHORIZED, "invalid username or password".into()));
    }
    clear_login_failures(&state, &identity).await;
    let ctx = ctx.unwrap();

    // Session key insert can hit SQLITE_BUSY under live fleet ingest on NTFS — retry.
    let mut key = None;
    let mut last_err = None;
    for attempt in 0..5 {
        match state
            .store
            .create_api_key(&ctx.user_id, &ctx.tenant_id, "session", ctx.role)
            .await
        {
            Ok((_id, k)) => {
                key = Some(k);
                break;
            }
            Err(err) => {
                let msg = err.to_string();
                last_err = Some(err);
                if msg.contains("database is locked") || msg.contains("SQLITE_BUSY") {
                    tokio::time::sleep(Duration::from_millis(250 * (attempt + 1) as u64)).await;
                    continue;
                }
                return Err(internal(last_err.take().unwrap()));
            }
        }
    }
    let key = key.ok_or_else(|| {
        internal(last_err.unwrap_or_else(|| anyhow::anyhow!("create session key failed")))
    })?;
    Ok(Json(json!({
        "user_id": ctx.user_id,
        "tenant_id": ctx.tenant_id,
        "role": ctx.role,
        "email": ctx.email,
        "api_key": key,
        "boot_id": state.boot_id,
    })))
}

async fn list_tenants(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let _ = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(state.store.list_tenants().await.map_err(internal)?))
}

#[derive(Deserialize)]
struct CreateTenantReq {
    name: String,
}

async fn create_tenant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateTenantReq>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Owner).await?;
    if ctx.user_id == "legacy-admin" {
        return Err((
            StatusCode::BAD_REQUEST,
            "create a real user/api-key session before creating tenants".into(),
        ));
    }
    let t = state
        .store
        .create_tenant(&req.name, &ctx.user_id)
        .await
        .map_err(internal)?;
    Ok((StatusCode::CREATED, Json(t)))
}

#[derive(Deserialize)]
struct CreateUserReq {
    email: String,
    password: String,
    display_name: String,
    #[serde(default = "default_role_operator")]
    role: String,
}

fn default_role_operator() -> String {
    "operator".into()
}

async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateUserReq>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    // OWASP: privileged provisioning requires server security key (not session alone).
    require_server_security_key(&headers, &state)?;
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let role = Role::parse(&req.role).ok_or((StatusCode::UNPROCESSABLE_ENTITY, "bad role".into()))?;
    if role > ctx.role || role == Role::Owner {
        return Err((StatusCode::FORBIDDEN, "cannot grant that role".into()));
    }
    if req.password.len() < 10 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "password must be at least 10 characters".into(),
        ));
    }
    let email = req.email.trim().to_lowercase();
    if email.is_empty() || email == "admin" {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "invalid email/username".into()));
    }
    let u = state
        .store
        .create_user(
            &email,
            &req.password,
            &req.display_name,
            &ctx.tenant_id,
            role,
        )
        .await
        .map_err(internal)?;
    Ok((StatusCode::CREATED, Json(u)))
}

#[derive(Deserialize)]
struct CreateKeyReq {
    name: String,
    #[serde(default = "default_role_operator")]
    role: String,
}

async fn create_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateKeyReq>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let role = Role::parse(&req.role).ok_or((StatusCode::UNPROCESSABLE_ENTITY, "bad role".into()))?;
    if role > ctx.role {
        return Err((StatusCode::FORBIDDEN, "cannot grant higher role".into()));
    }
    let user_id = if ctx.user_id == "legacy-admin" {
        // attach to first real user if any — otherwise reject
        return Err((
            StatusCode::BAD_REQUEST,
            "login first to mint keys for a real user".into(),
        ));
    } else {
        ctx.user_id.clone()
    };
    let (id, key) = state
        .store
        .create_api_key(&user_id, &ctx.tenant_id, &req.name, role)
        .await
        .map_err(internal)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "api_key": key, "role": role }))))
}

async fn create_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateDeviceRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    if req.name.trim().is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "name required".into()));
    }
    let resp = state
        .store
        .create_device(&ctx.tenant_id, req)
        .await
        .map_err(internal)?;
    Ok((StatusCode::CREATED, Json(resp)))
}

async fn list_devices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(
        state
            .store
            .list_devices(&ctx.tenant_id)
            .await
            .map_err(internal)?,
    ))
}

async fn get_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    match state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
    {
        Some(d) => Ok(Json(d)),
        None => Err((StatusCode::NOT_FOUND, "device not found".into())),
    }
}

#[derive(Deserialize)]
struct StatusBody {
    status: String,
}

async fn delete_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .delete_device(&ctx.tenant_id, &id)
        .await
        .map_err(map_not_found)?;
    let _ = state
        .store
        .audit(
            Some(&ctx.tenant_id),
            &ctx.email,
            "device.delete",
            Some(&id),
            json!({}),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_device_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<StatusBody>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    let status = DeviceStatus::parse(&body.status)
        .ok_or((StatusCode::UNPROCESSABLE_ENTITY, "status must be active|disabled".into()))?;
    let device = state
        .store
        .set_device_status(&ctx.tenant_id, &id, status)
        .await
        .map_err(map_not_found)?;
    let _ = state
        .store
        .audit(
            Some(&ctx.tenant_id),
            &ctx.email,
            "device.status",
            Some(&id),
            json!({ "status": status.as_str() }),
        )
        .await;
    Ok(Json(device))
}

async fn rotate_device_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let token = state
        .store
        .rotate_device_token(&ctx.tenant_id, &id)
        .await
        .map_err(map_not_found)?;
    let _ = state
        .store
        .audit(
            Some(&ctx.tenant_id),
            &ctx.email,
            "device.token_rotate",
            Some(&id),
            json!({}),
        )
        .await;
    Ok(Json(json!({ "device_id": id, "device_token": token })))
}

async fn list_device_profiles(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(
        state
            .store
            .list_device_profiles(&ctx.tenant_id)
            .await
            .map_err(internal)?,
    ))
}

async fn create_device_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateDeviceProfileRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    if req.name.trim().is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "name required".into()));
    }
    let profile = state
        .store
        .create_device_profile(&ctx.tenant_id, req)
        .await
        .map_err(internal)?;
    let _ = state
        .store
        .audit(
            Some(&ctx.tenant_id),
            &ctx.email,
            "profile.create",
            Some(&profile.id),
            json!({ "name": profile.name }),
        )
        .await;
    Ok((StatusCode::CREATED, Json(profile)))
}

async fn get_device_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    match state
        .store
        .get_device_profile(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
    {
        Some(p) => Ok(Json(p)),
        None => Err((StatusCode::NOT_FOUND, "profile not found".into())),
    }
}

async fn delete_device_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .delete_device_profile(&ctx.tenant_id, &id)
        .await
        .map_err(map_not_found)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AttrQuery {
    scope: Option<String>,
}

async fn list_device_attributes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<AttrQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    Ok(Json(
        state
            .store
            .list_device_attributes(&id, q.scope.as_deref())
            .await
            .map_err(internal)?,
    ))
}

#[derive(Deserialize)]
struct UpsertAttrsBody {
    scope: String,
    attributes: Value,
}

async fn upsert_device_attributes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<UpsertAttrsBody>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    let attrs = state
        .store
        .upsert_device_attributes(&id, &body.scope, &body.attributes)
        .await
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    Ok(Json(attrs))
}

async fn delete_device_attribute(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, scope, key)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    state
        .store
        .delete_device_attribute(&id, &scope, &key)
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_audit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LimitQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let limit = q.limit.unwrap_or(100);
    Ok(Json(
        state
            .store
            .list_audit(&ctx.tenant_id, limit)
            .await
            .map_err(internal)?,
    ))
}

/// Extract device credentials: Bearer token, or Basic device_id:token, or X-Device-Token.
async fn device_token_from_headers(
    headers: &HeaderMap,
    device_id: &str,
) -> Result<String, (StatusCode, String)> {
    if let Some(v) = headers
        .get("x-device-token")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
    {
        return Ok(v.to_string());
    }
    if let Some(authz) = headers.get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok())
    {
        if let Some(token) = authz.strip_prefix("Bearer ") {
            return Ok(token.trim().to_string());
        }
    }
    let _ = device_id;
    Err((
        StatusCode::UNAUTHORIZED,
        "provide X-Device-Token or Authorization: Bearer <device_token>".into(),
    ))
}

async fn auth_device(
    state: &AppState,
    headers: &HeaderMap,
    device_id: &str,
) -> Result<(), (StatusCode, String)> {
    let token = device_token_from_headers(headers, device_id).await?;
    let ok = state
        .store
        .authenticate_device(device_id, &token)
        .await
        .map_err(internal)?;
    if !ok {
        return Err((StatusCode::UNAUTHORIZED, "invalid device credentials".into()));
    }
    Ok(())
}

async fn http_device_telemetry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    auth_device(&state, &headers, &device_id).await?;
    let batch = normalize_http_telemetry(body)?;
    let event = NormalizedEvent {
        event_id: batch.event_id,
        device_id: device_id.clone(),
        kind: EventKind::Telemetry,
        ts: batch.ts.unwrap_or_else(Utc::now),
        payload: serde_json::to_value(&batch).map_err(internal)?,
    };
    state.store.apply_event(&event).await.map_err(internal)?;
    Ok((StatusCode::OK, Json(json!({ "ok": true, "device_id": device_id }))))
}

async fn http_device_attributes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    auth_device(&state, &headers, &device_id).await?;
    // Body can be { "shared": {...} } / { "client": {...} } or flat object → client scope
    let pairs: Vec<(String, Value)> = if let Some(obj) = body.as_object() {
        let mut out = Vec::new();
        for scope in ["client", "shared", "server"] {
            if let Some(v) = obj.get(scope) {
                out.push((scope.to_string(), v.clone()));
            }
        }
        if out.is_empty() {
            out.push(("client".into(), body));
        }
        out
    } else {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "body must be object".into()));
    };
    let mut all = Vec::new();
    for (scope, attrs) in pairs {
        let rows = state
            .store
            .upsert_device_attributes(&device_id, &scope, &attrs)
            .await
            .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
        all.extend(rows);
    }
    Ok(Json(json!({ "ok": true, "attributes": all })))
}

async fn http_device_get_attributes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
    Query(q): Query<AttrQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    auth_device(&state, &headers, &device_id).await?;
    let rows = state
        .store
        .list_device_attributes(&device_id, q.scope.as_deref())
        .await
        .map_err(internal)?;
    let mut client = json!({});
    let mut shared = json!({});
    let mut server = json!({});
    for a in rows {
        let bucket = match a.scope.as_str() {
            "shared" => &mut shared,
            "server" => &mut server,
            _ => &mut client,
        };
        if let Some(obj) = bucket.as_object_mut() {
            obj.insert(a.key, a.value);
        }
    }
    Ok(Json(json!({ "client": client, "shared": shared, "server": server })))
}

fn normalize_http_telemetry(body: Value) -> Result<TelemetryBatch, (StatusCode, String)> {
    // Accept ThingsBoard-like { "temp": 21.5 } or full TelemetryBatch
    if body.get("readings").is_some() {
        return serde_json::from_value(body)
            .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()));
    }
    let obj = body
        .as_object()
        .ok_or((StatusCode::UNPROCESSABLE_ENTITY, "telemetry must be object".into()))?;
    let mut readings = Vec::new();
    for (key, v) in obj {
        if key == "ts" || key == "event_id" {
            continue;
        }
        let value = if let Some(n) = v.as_f64() {
            n
        } else if let Some(n) = v.as_i64() {
            n as f64
        } else if let Some(s) = v.as_str() {
            s.parse::<f64>()
                .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, format!("bad value for {key}")))?
        } else {
            continue;
        };
        readings.push(ah_domain::TelemetryPoint {
            key: key.clone(),
            value,
            metadata: json!({}),
        });
    }
    if readings.is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "no numeric readings".into()));
    }
    Ok(TelemetryBatch {
        event_id: uuid::Uuid::new_v4(),
        ts: None,
        readings,
    })
}

async fn get_shadow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    match state.store.get_shadow(&id).await.map_err(internal)? {
        Some(s) => Ok(Json(s)),
        None => Err((StatusCode::NOT_FOUND, "shadow not found".into())),
    }
}

#[derive(Deserialize)]
struct DesiredBody {
    desired: Value,
}

async fn set_desired(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<DesiredBody>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    if !body.desired.is_object() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "desired must be object".into(),
        ));
    }
    let shadow = state
        .store
        .set_desired(&id, body.desired.clone())
        .await
        .map_err(internal)?;
    publish_json(&state, &shadow_desired_topic(&id), &shadow.desired).await?;
    Ok(Json(shadow))
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct TelemetryQuery {
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    limit: Option<i64>,
    /// raw | 1m | 1h | 1d | auto (default auto)
    resolution: Option<String>,
}

async fn list_telemetry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<TelemetryQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    let (rows, resolution) = state
        .store
        .list_readings_resolved(
            &id,
            q.from,
            q.to,
            q.limit.unwrap_or(200),
            q.resolution.as_deref(),
        )
        .await
        .map_err(internal)?;
    Ok(Json(json!({
        "resolution": resolution,
        "points": rows,
        // backward-compatible flat array alias for older clients
        "data": rows,
    })))
}

async fn storage_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let _ctx = auth(&headers, &state, Role::Viewer).await?;
    let stats = state
        .store
        .storage_stats(&state.storage_policy, &state.data_root)
        .await
        .map_err(internal)?;
    Ok(Json(stats))
}

async fn latest_telemetry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    Ok(Json(
        state.store.latest_readings(&id).await.map_err(internal)?,
    ))
}

async fn send_command(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(cmd): Json<CommandRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    if cmd.command.trim().is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "command required".into()));
    }
    let payload = json!({
        "id": uuid::Uuid::new_v4(),
        "command": cmd.command,
        "params": cmd.params,
        "ts": Utc::now(),
    });
    publish_json(&state, &commands_topic(&id), &payload).await?;
    Ok(Json(payload))
}

async fn create_rule(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateRuleRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let rule = state
        .store
        .create_rule(&ctx.tenant_id, req)
        .await
        .map_err(internal)?;
    Ok((StatusCode::CREATED, Json(rule)))
}

async fn list_rules(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(
        state.store.list_rules(&ctx.tenant_id).await.map_err(internal)?,
    ))
}

async fn enable_rule(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .set_rule_enabled(&ctx.tenant_id, &id, true)
        .await
        .map_err(map_not_found)?;
    Ok(Json(json!({"ok": true, "enabled": true})))
}

async fn disable_rule(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .set_rule_enabled(&ctx.tenant_id, &id, false)
        .await
        .map_err(map_not_found)?;
    Ok(Json(json!({"ok": true, "enabled": false})))
}

async fn delete_rule(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .delete_rule(&ctx.tenant_id, &id)
        .await
        .map_err(map_not_found)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AlertQuery {
    status: Option<String>,
}

async fn list_alerts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AlertQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(
        state
            .store
            .list_alerts(&ctx.tenant_id, q.status.as_deref())
            .await
            .map_err(internal)?,
    ))
}

async fn ack_alert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    Ok(Json(
        state
            .store
            .update_alert_status(&ctx.tenant_id, &id, "acked")
            .await
            .map_err(map_not_found)?,
    ))
}

async fn resolve_alert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Operator).await?;
    Ok(Json(
        state
            .store
            .update_alert_status(&ctx.tenant_id, &id, "resolved")
            .await
            .map_err(map_not_found)?,
    ))
}

async fn list_dashboards(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    let _ = state
        .store
        .ensure_sample_dashboards(&ctx.tenant_id)
        .await
        .map_err(internal)?;
    Ok(Json(
        state
            .store
            .list_dashboards(&ctx.tenant_id)
            .await
            .map_err(internal)?,
    ))
}

async fn get_dashboard(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    let dash = state
        .store
        .get_dashboard(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "dashboard not found".into()))?;
    Ok(Json(dash))
}

async fn create_dashboard(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateDashboardRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .store
                .create_dashboard(&ctx.tenant_id, req)
                .await
                .map_err(internal)?,
        ),
    ))
}

async fn update_dashboard(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<UpdateDashboardRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    Ok(Json(
        state
            .store
            .update_dashboard(&ctx.tenant_id, &id, req)
            .await
            .map_err(map_not_found)?,
    ))
}

async fn delete_dashboard(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    let ok = state
        .store
        .delete_dashboard(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?;
    if !ok {
        return Err((StatusCode::NOT_FOUND, "dashboard not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_dashboard_templates() -> impl IntoResponse {
    Json(json!([
        {
            "key": "tenant_overview",
            "title": "Tenant Overview",
            "description": "KPI cards + devices + alarms (ThingsBoard home-style)"
        },
        {
            "key": "device_monitoring",
            "title": "Device Monitoring",
            "description": "Latest telemetry + timeseries + shadow"
        },
        {
            "key": "alarm_desk",
            "title": "Alarm Desk",
            "description": "Operations alarm board"
        },
        {
            "key": "blank",
            "title": "Blank canvas",
            "description": "Empty 24-column grid"
        }
    ]))
}

async fn create_firmware(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateFirmwareRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    if req.version.trim().is_empty() || req.url.trim().is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "version/url required".into()));
    }
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .store
                .create_firmware(&ctx.tenant_id, req)
                .await
                .map_err(internal)?,
        ),
    ))
}

async fn list_firmware(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    Ok(Json(
        state
            .store
            .list_firmware(&ctx.tenant_id)
            .await
            .map_err(internal)?,
    ))
}

#[derive(Deserialize)]
struct SetOtaReq {
    version: String,
}

async fn set_ota(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<SetOtaReq>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Admin).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    let fw = state
        .store
        .get_firmware_by_version(&ctx.tenant_id, &req.version)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "firmware version not found".into()))?;
    let ota = state
        .store
        .set_device_ota_target(&ctx.tenant_id, &id, &req.version)
        .await
        .map_err(internal)?;
    let payload = json!({
        "version": fw.version,
        "url": fw.url,
        "checksum": fw.checksum,
        "ts": Utc::now(),
    });
    publish_json(&state, &ota_topic(&id), &payload).await?;
    Ok(Json(json!({"ota": ota, "command": payload})))
}

async fn get_ota(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let ctx = auth(&headers, &state, Role::Viewer).await?;
    state
        .store
        .get_device(&ctx.tenant_id, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "device not found".into()))?;
    match state.store.get_device_ota(&id).await.map_err(internal)? {
        Some(o) => Ok(Json(o)),
        None => Err((StatusCode::NOT_FOUND, "ota state not found".into())),
    }
}

async fn publish_json(
    state: &AppState,
    topic: &str,
    value: &Value,
) -> Result<(), (StatusCode, String)> {
    let bytes = serde_json::to_vec(value).map_err(internal)?;
    let client = state.mqtt.lock().await;
    client
        .publish(topic, QoS::AtLeastOnce, false, bytes)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("mqtt publish failed: {e}")))?;
    Ok(())
}

fn internal(err: impl std::fmt::Display) -> (StatusCode, String) {
    warn!(error = %err, "internal error");
    (StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
}

fn map_not_found(err: anyhow::Error) -> (StatusCode, String) {
    let msg = err.to_string();
    if msg.contains("not found") {
        (StatusCode::NOT_FOUND, msg)
    } else {
        internal(err)
    }
}

fn secure_key_eq(a: &str, b: &str) -> bool {
    let aa = a.as_bytes();
    let bb = b.as_bytes();
    if aa.len() != bb.len() {
        let _ = aa.ct_eq(aa);
        return false;
    }
    bool::from(aa.ct_eq(bb))
}

fn require_server_security_key(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<(), (StatusCode, String)> {
    let provided = headers
        .get("x-server-security-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if provided.is_empty() || !secure_key_eq(provided, &state.server_security_key) {
        return Err((
            StatusCode::FORBIDDEN,
            "missing or invalid X-Server-Security-Key".into(),
        ));
    }
    Ok(())
}

fn load_or_create_security_key(env_key: &Option<String>, path: &std::path::Path) -> Result<String> {
    if let Some(k) = env_key {
        if !k.trim().is_empty() {
            return Ok(k.trim().to_string());
        }
    }
    if path.exists() {
        let k = std::fs::read_to_string(path)?.trim().to_string();
        if !k.is_empty() {
            return Ok(k);
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut bytes = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    let key = format!("ssk_{}", hex::encode(bytes));
    std::fs::write(path, format!("{key}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(path, perms)?;
    }
    info!(path = %path.display(), "generated SERVER_SECURITY_KEY");
    Ok(key)
}

async fn check_login_rate(state: &AppState, identity: &str) -> Result<(), (StatusCode, String)> {
    let mut guard = state.login_guard.lock().await;
    let now = Instant::now();
    if let Some((count, started)) = guard.get(identity) {
        if now.duration_since(*started) < Duration::from_secs(300) && *count >= 8 {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "too many login attempts — try again in a few minutes".into(),
            ));
        }
        if now.duration_since(*started) >= Duration::from_secs(300) {
            guard.insert(identity.to_string(), (0, now));
        }
    }
    Ok(())
}

async fn register_login_failure(state: &AppState, identity: &str) {
    let mut guard = state.login_guard.lock().await;
    let now = Instant::now();
    let entry = guard.entry(identity.to_string()).or_insert((0, now));
    if now.duration_since(entry.1) >= Duration::from_secs(300) {
        *entry = (1, now);
    } else {
        entry.0 = entry.0.saturating_add(1);
    }
}

async fn clear_login_failures(state: &AppState, identity: &str) {
    let mut guard = state.login_guard.lock().await;
    guard.remove(identity);
}
