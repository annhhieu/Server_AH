use std::path::PathBuf;
use std::time::Duration;

use ah_domain::{
    parse_device_topic, EventKind, NormalizedEvent, TelemetryBatch, TOPIC_PREFIX,
};
use ah_storage::{load_migrations, ApplyResult, Store};
use anyhow::{Context, Result};
use axum::{
    extract::{Form, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use base64::Engine;
use chrono::Utc;
use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    bus_tx: mpsc::Sender<NormalizedEvent>,
    store: Store,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ah_ingest=info,tower_http=info".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite:../data/server_ah.db".into());
    let migrations_dir = PathBuf::from(
        std::env::var("MIGRATIONS_DIR").unwrap_or_else(|_| "../../migrations".into()),
    );
    let mqtt_host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mqtt_port: u16 = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1883);
    let listen = std::env::var("INGEST_LISTEN").unwrap_or_else(|_| "127.0.0.1:8081".into());
    let admin_key =
        std::env::var("ADMIN_API_KEY").unwrap_or_else(|_| "ah_admin_dev_change_me".into());
    let admin_email = std::env::var("ADMIN_EMAIL").unwrap_or_else(|_| "admin".into());
    let admin_password =
        std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "stm21f103C8T6".into());

    let store = Store::connect(&database_url).await?;
    let sql = load_migrations(&migrations_dir)?;
    store.migrate(&sql).await?;
    let _ = store
        .bootstrap_defaults(&admin_email, &admin_password, &admin_key)
        .await?;

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?;

    let (bus_tx, mut bus_rx) = mpsc::channel::<NormalizedEvent>(10_000);
    let store_worker = store.clone();
    tokio::spawn(async move {
        while let Some(event) = bus_rx.recv().await {
            match store_worker.apply_event(&event).await {
                Ok(ApplyResult::Applied) => {
                    info!(
                        device_id = %event.device_id,
                        kind = ?event.kind,
                        event_id = %event.event_id,
                        "event applied"
                    );
                    if event.kind == EventKind::Telemetry {
                        if let Err(err) =
                            evaluate_rules(&store_worker, &http, &event).await
                        {
                            warn!(?err, "rule evaluation failed");
                        }
                    }
                }
                Ok(ApplyResult::Duplicate) => {
                    info!(event_id = %event.event_id, "duplicate event ignored");
                }
                Err(err) => error!(?err, "failed to apply event"),
            }
        }
    });

    let bus_mqtt = bus_tx.clone();
    tokio::spawn(async move {
        if let Err(err) = run_mqtt_subscriber(&mqtt_host, mqtt_port, bus_mqtt).await {
            error!(?err, "mqtt subscriber stopped");
        }
    });

    let state = AppState { bus_tx, store };
    let app = Router::new()
        .route(
            "/health",
            get(|| async {
                Json(json!({
                    "ok": true,
                    "service": "ah-ingest",
                    "version": env!("CARGO_PKG_VERSION"),
                }))
            }),
        )
        .route("/mqtt/webhook", post(webhook_handler))
        .route("/mqtt/auth", post(mqtt_auth))
        .route("/mqtt/acl", post(mqtt_acl))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("bind {listen}"))?;
    info!(%listen, "ah-ingest listening (mqtt auth/acl ready)");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn evaluate_rules(
    store: &Store,
    http: &reqwest::Client,
    event: &NormalizedEvent,
) -> Result<()> {
    let batch: TelemetryBatch = serde_json::from_value(event.payload.clone())?;
    let rules = store.list_enabled_rules_for_device(&event.device_id).await?;
    for rule in rules {
        for point in &batch.readings {
            if point.key != rule.metric {
                continue;
            }
            let matches = Store::rule_matches(&rule.operator, point.value, rule.threshold);
            if matches {
                let message = format!(
                    "{} {} {} (got {}) on {}",
                    rule.metric, rule.operator, rule.threshold, point.value, event.device_id
                );
                let alert = store
                    .raise_alert(
                        &rule.tenant_id,
                        &rule.id,
                        &event.device_id,
                        &message,
                        point.value,
                    )
                    .await?;
                info!(alert_id = %alert.id, rule = %rule.name, "alert raised");
                if let Some(url) = &rule.webhook_url {
                    let body = json!({
                        "alert": alert,
                        "rule": &rule,
                        "device_id": event.device_id,
                    });
                    match http.post(url).json(&body).send().await {
                        Ok(resp) if resp.status().is_success() => {
                            info!(%url, "webhook delivered");
                        }
                        Ok(resp) => warn!(%url, status = %resp.status(), "webhook non-success"),
                        Err(err) => warn!(%url, ?err, "webhook failed"),
                    }
                }
            } else {
                // ThingsBoard-style auto-clear when condition returns to normal
                let cleared = store
                    .clear_open_alerts(&rule.tenant_id, &rule.id, &event.device_id)
                    .await
                    .unwrap_or(0);
                if cleared > 0 {
                    info!(rule = %rule.name, cleared, "alerts auto-cleared");
                }
            }
        }
    }
    Ok(())
}

async fn run_mqtt_subscriber(
    host: &str,
    port: u16,
    bus_tx: mpsc::Sender<NormalizedEvent>,
) -> Result<()> {
    let mut opts = MqttOptions::new("ah-ingest", host, port);
    opts.set_keep_alive(Duration::from_secs(30));
    opts.set_clean_session(true);
    let (client, mut eventloop) = AsyncClient::new(opts, 128);
    for attempt in 1..=30 {
        match client
            .subscribe(format!("{TOPIC_PREFIX}/+/telemetry"), QoS::AtLeastOnce)
            .await
        {
            Ok(()) => break,
            Err(err) => {
                warn!(attempt, ?err, "waiting for mqtt broker");
                if attempt == 30 {
                    return Err(err.into());
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
    client
        .subscribe(format!("{TOPIC_PREFIX}/+/shadow/reported"), QoS::AtLeastOnce)
        .await?;
    info!(%host, port, "subscribed to device topics");

    loop {
        match eventloop.poll().await {
            Ok(Event::Incoming(Packet::Publish(publish))) => {
                let topic = publish.topic.clone();
                match normalize_from_mqtt(&topic, &publish.payload) {
                    Ok(event) => {
                        if bus_tx.send(event).await.is_err() {
                            break;
                        }
                    }
                    Err(err) => warn!(%topic, ?err, "skip invalid mqtt message"),
                }
            }
            Ok(_) => {}
            Err(err) => {
                warn!(?err, "mqtt eventloop error; reconnecting");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
    Ok(())
}

fn normalize_from_mqtt(topic: &str, payload: &[u8]) -> Result<NormalizedEvent> {
    let (device_id, kind) = parse_device_topic(topic)?;
    let raw: Value = serde_json::from_slice(payload).context("json payload")?;
    let (event_id, payload) = match kind {
        EventKind::Telemetry => {
            let mut batch: TelemetryBatch =
                serde_json::from_value(raw).context("telemetry batch")?;
            if batch.event_id.is_nil() {
                batch.event_id = Uuid::new_v4();
            }
            let id = batch.event_id;
            (id, serde_json::to_value(batch)?)
        }
        EventKind::ShadowReported => {
            let event_id = raw
                .get("event_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
                .unwrap_or_else(Uuid::new_v4);
            let reported = raw.get("reported").cloned().unwrap_or(raw);
            (
                event_id,
                json!({ "event_id": event_id, "reported": reported }),
            )
        }
    };
    Ok(NormalizedEvent {
        event_id,
        device_id,
        kind,
        ts: Utc::now(),
        payload,
    })
}

#[derive(Debug, Deserialize)]
struct WebhookBody {
    action: Option<String>,
    topic: Option<String>,
    payload: Option<String>,
    #[serde(default)]
    from: Option<String>,
}

async fn webhook_handler(
    State(state): State<AppState>,
    Json(body): Json<WebhookBody>,
) -> Result<StatusCode, (StatusCode, String)> {
    if body.action.as_deref().unwrap_or("") != "message_publish" {
        return Ok(StatusCode::NO_CONTENT);
    }
    let topic = body
        .topic
        .as_deref()
        .ok_or((StatusCode::BAD_REQUEST, "missing topic".into()))?;
    let b64 = body
        .payload
        .as_deref()
        .ok_or((StatusCode::BAD_REQUEST, "missing payload".into()))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let event = normalize_from_mqtt(topic, &bytes).map_err(|e| {
        warn!(%topic, from = ?body.from, ?e, "webhook normalize failed");
        (StatusCode::BAD_REQUEST, e.to_string())
    })?;
    state
        .bus_tx
        .send(event)
        .await
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "bus closed".into()))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, Default)]
struct MqttAuthForm {
    #[serde(default)]
    clientid: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    ipaddr: String,
    #[serde(default)]
    protocol: String,
}

fn is_loopback(ip: &str) -> bool {
    let ip = ip.trim();
    ip == "127.0.0.1" || ip == "::1" || ip.starts_with("127.") || ip == "localhost"
}

/// RMQTT auth-http callback.
/// - Local platform services (loopback) → superuser
/// - Devices: username=device_id, password=device_token
async fn mqtt_auth(
    State(state): State<AppState>,
    Form(form): Form<MqttAuthForm>,
) -> impl IntoResponse {
    info!(
        clientid = %form.clientid,
        username = %form.username,
        ipaddr = %form.ipaddr,
        "mqtt auth request"
    );
    // Only platform services on loopback get a free pass — devices always need tokens
    // (even when testing from 127.0.0.1).
    let is_service = form.clientid == "ah-ingest"
        || form.clientid == "ah-api"
        || form.clientid.starts_with("ah-api");
    if is_loopback(&form.ipaddr) && is_service {
        let mut headers = HeaderMap::new();
        headers.insert("X-Superuser", HeaderValue::from_static("true"));
        return (StatusCode::OK, headers, "allow").into_response();
    }

    let device_id = if form.username.is_empty() {
        form.clientid.clone()
    } else {
        form.username.clone()
    };

    match state
        .store
        .authenticate_device(&device_id, &form.password)
        .await
    {
        Ok(true) => {
            info!(%device_id, "mqtt auth allow device");
            let body = json!({
                "result": "allow",
                "superuser": false,
                "acl": [
                    {
                        "permission": "allow",
                        "action": "publish",
                        "topic": format!("ah/v1/{device_id}/telemetry")
                    },
                    {
                        "permission": "allow",
                        "action": "publish",
                        "topic": format!("ah/v1/{device_id}/shadow/reported")
                    },
                    {
                        "permission": "allow",
                        "action": "subscribe",
                        "topic": format!("ah/v1/{device_id}/commands")
                    },
                    {
                        "permission": "allow",
                        "action": "subscribe",
                        "topic": format!("ah/v1/{device_id}/shadow/desired")
                    },
                    {
                        "permission": "allow",
                        "action": "subscribe",
                        "topic": format!("ah/v1/{device_id}/ota")
                    },
                    {
                        "permission": "deny",
                        "action": "all",
                        "topic": "#"
                    }
                ]
            });
            (
                StatusCode::OK,
                [("content-type", "application/json")],
                body.to_string(),
            )
                .into_response()
        }
        Ok(false) => {
            warn!(%device_id, "mqtt auth deny device");
            (StatusCode::OK, "deny").into_response()
        }
        Err(err) => {
            warn!(?err, "mqtt auth store error");
            (StatusCode::OK, "deny").into_response()
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct MqttAclForm {
    #[serde(default)]
    access: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    clientid: String,
    #[serde(default)]
    ipaddr: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    protocol: String,
}

async fn mqtt_acl(Form(form): Form<MqttAclForm>) -> impl IntoResponse {
    let is_service = form.clientid == "ah-ingest"
        || form.clientid == "ah-api"
        || form.clientid.starts_with("ah-api");
    if is_loopback(&form.ipaddr) && is_service {
        return (StatusCode::OK, "allow");
    }
    let device_id = if form.username.is_empty() {
        form.clientid.as_str()
    } else {
        form.username.as_str()
    };
    let prefix = format!("ah/v1/{device_id}/");
    if !form.topic.starts_with(&prefix) {
        return (StatusCode::OK, "deny");
    }
    let rest = &form.topic[prefix.len()..];
    let ok = match form.access.as_str() {
        "2" => rest == "telemetry" || rest == "shadow/reported",
        "1" => rest == "commands" || rest == "shadow/desired" || rest == "ota",
        _ => false,
    };
    (StatusCode::OK, if ok { "allow" } else { "deny" })
}
