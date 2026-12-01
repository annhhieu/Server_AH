use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

pub const TOPIC_PREFIX: &str = "ah/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Viewer = 1,
    Operator = 2,
    Admin = 3,
    Owner = 4,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Operator => "operator",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "viewer" => Some(Self::Viewer),
            "operator" => Some(Self::Operator),
            "admin" => Some(Self::Admin),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    pub fn allows(self, required: Role) -> bool {
        self >= required
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tenant {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthContext {
    pub user_id: String,
    pub tenant_id: String,
    pub role: Role,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
    pub status: DeviceStatus,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub labels: Value,
    pub created_at: DateTime<Utc>,
    pub last_seen: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceProfile {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
    pub description: Option<String>,
    pub transport: String,
    pub default_keys: Value,
    pub config: Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDeviceProfileRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_transport")]
    pub transport: String,
    #[serde(default)]
    pub default_keys: Option<Value>,
    #[serde(default)]
    pub config: Option<Value>,
}

fn default_transport() -> String {
    "mqtt".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceAttribute {
    pub device_id: String,
    pub scope: String,
    pub key: String,
    pub value: Value,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Active,
    Disabled,
}

impl DeviceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceShadow {
    pub device_id: String,
    pub reported: Value,
    pub desired: Value,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryReading {
    pub device_id: String,
    pub event_id: Uuid,
    pub ts: DateTime<Utc>,
    pub key: String,
    pub value: f64,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryBatch {
    pub event_id: Uuid,
    pub ts: Option<DateTime<Utc>>,
    pub readings: Vec<TelemetryPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryPoint {
    pub key: String,
    pub value: f64,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRequest {
    pub command: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDeviceRequest {
    pub name: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub labels: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDeviceResponse {
    pub device: Device,
    pub device_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
    pub enabled: bool,
    pub metric: String,
    pub operator: String,
    pub threshold: f64,
    pub severity: String,
    pub webhook_url: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRuleRequest {
    pub name: String,
    pub metric: String,
    pub operator: String,
    pub threshold: f64,
    #[serde(default = "default_severity")]
    pub severity: String,
    #[serde(default)]
    pub webhook_url: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// When set, rule only applies to this device (ThingsBoard-style scoping).
    #[serde(default)]
    pub device_id: Option<String>,
}

fn default_severity() -> String {
    "warning".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alert {
    pub id: String,
    pub tenant_id: String,
    pub rule_id: String,
    pub device_id: String,
    pub status: String,
    pub message: String,
    pub value: Option<f64>,
    #[serde(default)]
    pub severity: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Firmware {
    pub id: String,
    pub tenant_id: String,
    pub version: String,
    pub url: String,
    pub checksum: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateFirmwareRequest {
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub checksum: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceOta {
    pub device_id: String,
    pub tenant_id: String,
    pub target_version: Option<String>,
    pub reported_version: Option<String>,
    pub status: String,
    pub updated_at: DateTime<Utc>,
}

/// ThingsBoard-inspired dashboard (24-column widget grid).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dashboard {
    pub id: String,
    pub tenant_id: String,
    pub title: String,
    pub description: Option<String>,
    /// Built-in template id when seeded (`tenant_overview`, …).
    pub template_key: Option<String>,
    pub configuration: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDashboardRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Clone from a built-in template key, or omit for empty canvas.
    #[serde(default)]
    pub template_key: Option<String>,
    #[serde(default)]
    pub configuration: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateDashboardRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub configuration: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedEvent {
    pub event_id: Uuid,
    pub device_id: String,
    pub kind: EventKind,
    pub ts: DateTime<Utc>,
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Telemetry,
    ShadowReported,
}

#[derive(Debug, thiserror::Error)]
pub enum TopicError {
    #[error("invalid topic: {0}")]
    Invalid(String),
}

pub fn parse_device_topic(topic: &str) -> Result<(String, EventKind), TopicError> {
    let parts: Vec<&str> = topic.split('/').collect();
    match parts.as_slice() {
        ["ah", "v1", device_id, "telemetry"] if !device_id.is_empty() => {
            Ok((device_id.to_string(), EventKind::Telemetry))
        }
        ["ah", "v1", device_id, "shadow", "reported"] if !device_id.is_empty() => {
            Ok((device_id.to_string(), EventKind::ShadowReported))
        }
        _ => Err(TopicError::Invalid(topic.to_string())),
    }
}

pub fn telemetry_topic(device_id: &str) -> String {
    format!("{TOPIC_PREFIX}/{device_id}/telemetry")
}

pub fn shadow_reported_topic(device_id: &str) -> String {
    format!("{TOPIC_PREFIX}/{device_id}/shadow/reported")
}

pub fn commands_topic(device_id: &str) -> String {
    format!("{TOPIC_PREFIX}/{device_id}/commands")
}

pub fn shadow_desired_topic(device_id: &str) -> String {
    format!("{TOPIC_PREFIX}/{device_id}/shadow/desired")
}

pub fn ota_topic(device_id: &str) -> String {
    format!("{TOPIC_PREFIX}/{device_id}/ota")
}
