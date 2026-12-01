use std::time::Duration;

use ah_domain::{commands_topic, shadow_reported_topic, telemetry_topic};
use anyhow::{bail, Result};
use chrono::Utc;
use rand::Rng;
use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde_json::json;
use tracing::{info, warn};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ah_sim=info".into()),
        )
        .init();

    let device_id = std::env::var("DEVICE_ID").unwrap_or_else(|_| "sim-001".into());
    let token = std::env::var("DEVICE_TOKEN").unwrap_or_default();
    let host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port: u16 = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1883);
    let interval_ms: u64 = std::env::var("INTERVAL_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2000);

    if token.is_empty() {
        bail!("DEVICE_TOKEN is required (MQTT password from device create response)");
    }

    let mut opts = MqttOptions::new(&device_id, &host, port);
    opts.set_credentials(&device_id, &token);
    opts.set_keep_alive(Duration::from_secs(30));

    let (client, mut eventloop) = AsyncClient::new(opts, 32);
    client
        .subscribe(commands_topic(&device_id), QoS::AtLeastOnce)
        .await?;
    client
        .subscribe(
            format!("ah/v1/{device_id}/shadow/desired"),
            QoS::AtLeastOnce,
        )
        .await?;
    client
        .subscribe(format!("ah/v1/{device_id}/ota"), QoS::AtLeastOnce)
        .await?;

    info!(%device_id, %host, port, "simulator connected");

    let pub_client = client.clone();
    let did = device_id.clone();
    tokio::spawn(async move {
        loop {
            let (temp, humidity, rssi) = {
                let mut rng = rand::thread_rng();
                (
                    20.0 + rng.gen_range(-2.0..5.0),
                    50.0 + rng.gen_range(-10.0..10.0),
                    rng.gen_range(-90..-40),
                )
            };
            let event_id = Uuid::new_v4();
            let batch = json!({
                "event_id": event_id,
                "ts": Utc::now(),
                "readings": [
                    {"key": "temperature", "value": (temp * 100.0_f64).round() / 100.0, "metadata": {"unit": "C"}},
                    {"key": "humidity", "value": (humidity * 100.0_f64).round() / 100.0, "metadata": {"unit": "%"}}
                ]
            });
            if let Ok(bytes) = serde_json::to_vec(&batch) {
                if let Err(err) = pub_client
                    .publish(telemetry_topic(&did), QoS::AtLeastOnce, false, bytes)
                    .await
                {
                    warn!(?err, "telemetry publish failed");
                }
            }

            let shadow = json!({
                "event_id": Uuid::new_v4(),
                "reported": {
                    "online": true,
                    "firmware": "sim-0.1.0",
                    "rssi": rssi
                }
            });
            if let Ok(bytes) = serde_json::to_vec(&shadow) {
                let _ = pub_client
                    .publish(shadow_reported_topic(&did), QoS::AtLeastOnce, false, bytes)
                    .await;
            }

            tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        }
    });

    loop {
        match eventloop.poll().await {
            Ok(Event::Incoming(Packet::Publish(p))) => {
                let payload = String::from_utf8_lossy(&p.payload);
                info!(topic = %p.topic, %payload, "received cloud message");
            }
            Ok(_) => {}
            Err(err) => {
                warn!(?err, "mqtt error");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}
