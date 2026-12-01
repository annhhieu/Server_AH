import { useEffect, useMemo, useState } from "react";
import { Link, useLocation, useParams } from "react-router-dom";
import {
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api, normalizeTelemetryList } from "../api";
import Icon from "../components/Icon";
import {
  Button,
  Empty,
  Field,
  Panel,
  StatusBadge,
  Table,
  Tabs,
} from "../components/ui";

const ATTR_SCOPES = ["server", "client", "shared"];

const TABS = [
  { id: "details", label: "Details", icon: "info" },
  { id: "attributes", label: "Attributes", icon: "tune" },
  { id: "connectivity", label: "Connectivity", icon: "lan" },
  { id: "telemetry", label: "Latest telemetry", icon: "speed" },
  { id: "history", label: "Telemetry history", icon: "show_chart" },
  { id: "shadow", label: "Shadow", icon: "cloud" },
  { id: "commands", label: "RPC", icon: "terminal" },
  { id: "ota", label: "OTA", icon: "system_update" },
];

export default function DeviceDetail() {
  const { id } = useParams();
  const location = useLocation();
  const [tab, setTab] = useState("details");
  const [device, setDevice] = useState(null);
  const [shadow, setShadow] = useState(null);
  const [latest, setLatest] = useState([]);
  const [history, setHistory] = useState([]);
  const [ota, setOta] = useState(null);
  const [desiredText, setDesiredText] = useState("{}");
  const [cmd, setCmd] = useState("ping");
  const [error, setError] = useState("");
  const [msg, setMsg] = useState("");
  const [tokenOnce, setTokenOnce] = useState(location.state?.deviceToken || "");
  const [conn, setConn] = useState(null);
  const [profilesById, setProfilesById] = useState({});
  const [attrScope, setAttrScope] = useState("server");
  const [attributes, setAttributes] = useState([]);
  const [attrKey, setAttrKey] = useState("");
  const [attrValue, setAttrValue] = useState("");
  const [attrBusy, setAttrBusy] = useState(false);
  const [statusBusy, setStatusBusy] = useState(false);

  async function loadAttributes(scope = attrScope) {
    const rows = await api(
      `/api/v1/devices/${id}/attributes${scope ? `?scope=${encodeURIComponent(scope)}` : ""}`
    );
    setAttributes(rows || []);
  }

  async function load() {
    const [d, s, l, h, o, c, profiles] = await Promise.all([
      api(`/api/v1/devices/${id}`),
      api(`/api/v1/devices/${id}/shadow`),
      api(`/api/v1/devices/${id}/telemetry/latest`),
      api(`/api/v1/devices/${id}/telemetry?limit=100`),
      api(`/api/v1/devices/${id}/ota`),
      api("/api/v1/system/connectivity"),
      api("/api/v1/device-profiles").catch(() => []),
    ]);
    setDevice(d);
    setShadow(s);
    setLatest(l);
    setHistory(normalizeTelemetryList(h));
    setOta(o);
    setConn(c);
    setProfilesById(Object.fromEntries((profiles || []).map((p) => [p.id, p])));
    setDesiredText(JSON.stringify(s.desired || {}, null, 2));
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
    const t = setInterval(() => load().catch(() => {}), 2500);
    return () => clearInterval(t);
  }, [id]);

  useEffect(() => {
    if (tab !== "attributes") return;
    loadAttributes(attrScope).catch((e) => setError(e.message));
  }, [tab, attrScope, id]);

  const chartData = useMemo(() => {
    const byTs = {};
    for (const r of [...history].reverse()) {
      const ts = new Date(r.ts).toLocaleTimeString();
      byTs[ts] = byTs[ts] || { ts };
      byTs[ts][r.key] = r.value;
    }
    return Object.values(byTs);
  }, [history]);

  const keys = useMemo(() => [...new Set(history.map((r) => r.key))], [history]);

  async function saveDesired() {
    setError("");
    setMsg("");
    try {
      const desired = JSON.parse(desiredText);
      await api(`/api/v1/devices/${id}/shadow`, { method: "PUT", body: { desired } });
      setMsg("Desired shadow published");
      await load();
    } catch (e) {
      setError(e.message);
    }
  }

  async function setStatus(next) {
    setStatusBusy(true);
    setError("");
    setMsg("");
    try {
      const updated = await api(`/api/v1/devices/${id}/status`, {
        method: "POST",
        body: { status: next },
      });
      setDevice(updated);
      setMsg(next === "disabled" ? "Device disabled" : "Device enabled");
    } catch (e) {
      setError(e.message);
    } finally {
      setStatusBusy(false);
    }
  }

  async function rotateToken() {
    if (!window.confirm("Rotate device token? Old MQTT credentials stop working immediately.")) return;
    setError("");
    setMsg("");
    try {
      const resp = await api(`/api/v1/devices/${id}/token`, { method: "POST" });
      setTokenOnce(resp.device_token);
      setMsg("New token issued — copy it now");
    } catch (e) {
      setError(e.message);
    }
  }

  async function saveAttribute(e) {
    e?.preventDefault?.();
    if (!attrKey.trim()) return;
    setAttrBusy(true);
    setError("");
    setMsg("");
    try {
      let parsed = attrValue;
      const trimmed = attrValue.trim();
      if (trimmed.startsWith("{") || trimmed.startsWith("[") || trimmed === "true" || trimmed === "false" || !Number.isNaN(Number(trimmed))) {
        try {
          parsed = JSON.parse(trimmed);
        } catch {
          parsed = attrValue;
        }
      }
      await api(`/api/v1/devices/${id}/attributes`, {
        method: "POST",
        body: { scope: attrScope, attributes: { [attrKey.trim()]: parsed } },
      });
      setAttrKey("");
      setAttrValue("");
      setMsg("Attribute saved");
      await loadAttributes(attrScope);
    } catch (e) {
      setError(e.message);
    } finally {
      setAttrBusy(false);
    }
  }

  async function sendCommand() {
    setError("");
    setMsg("");
    try {
      await api(`/api/v1/devices/${id}/commands`, {
        method: "POST",
        body: { command: cmd, params: {} },
      });
      setMsg(`Command “${cmd}” sent`);
    } catch (e) {
      setError(e.message);
    }
  }

  if (!device) {
    return <p className="muted">{error || "Loading device…"}</p>;
  }

  return (
    <>
      <div className="entity-header">
        <div className="entity-ico">
          <Icon name="devices_other" size={28} />
        </div>
        <div>
          <h1>{device.name}</h1>
          <div className="entity-id">{device.id}</div>
        </div>
        <div className="entity-actions">
          <StatusBadge status={device.status} />
          {device.status === "disabled" ? (
            <Button variant="outline" disabled={statusBusy} icon="play_arrow" onClick={() => setStatus("active")}>
              Enable
            </Button>
          ) : (
            <Button variant="outline" disabled={statusBusy} icon="pause" onClick={() => setStatus("disabled")}>
              Disable
            </Button>
          )}
          <Button variant="ghost" icon="key" onClick={rotateToken}>
            Rotate token
          </Button>
        </div>
      </div>

      <p className="muted" style={{ marginTop: 0, marginBottom: "1rem" }}>
        <Link to="/devices">Devices</Link> / {device.name}
      </p>

      {tokenOnce && (
        <div className="token-box">
          <Icon name="key" size={20} />
          <div>
            Device credentials (shown once): <strong className="mono">{tokenOnce}</strong>
          </div>
        </div>
      )}
      {msg && <p className="ok-msg banner-msg">{msg}</p>}
      {error && tab !== "shadow" && tab !== "commands" && <p className="err banner-msg">{error}</p>}

      <Tabs tabs={TABS} value={tab} onChange={setTab} />

      {tab === "details" && (
        <Panel title="Device details">
          <div className="kv-grid">
            <div className="kv-row">
              <div className="k">Name</div>
              <div>{device.name}</div>
            </div>
            <div className="kv-row">
              <div className="k">Device ID</div>
              <div className="mono">{device.id}</div>
            </div>
            <div className="kv-row">
              <div className="k">Profile</div>
              <div>
                {device.profile_id ? (
                  <Link to="/profiles">
                    {profilesById[device.profile_id]?.name || device.profile_id}
                  </Link>
                ) : (
                  <span className="muted">—</span>
                )}
              </div>
            </div>
            <div className="kv-row">
              <div className="k">Tenant</div>
              <div className="mono">{device.tenant_id}</div>
            </div>
            <div className="kv-row">
              <div className="k">Status</div>
              <div>
                <StatusBadge status={device.status} />
              </div>
            </div>
            <div className="kv-row">
              <div className="k">Last seen</div>
              <div className="muted">
                {device.last_seen ? new Date(device.last_seen).toLocaleString() : "—"}
              </div>
            </div>
            <div className="kv-row">
              <div className="k">Created</div>
              <div className="muted">
                {device.created_at ? new Date(device.created_at).toLocaleString() : "—"}
              </div>
            </div>
          </div>
        </Panel>
      )}

      {tab === "attributes" && (
        <Panel
          title="Device attributes"
          actions={
            <p className="muted" style={{ margin: 0, fontSize: 12 }}>
              Scopes: server · client · shared
            </p>
          }
        >
          <div className="toolbar" style={{ borderBottom: "none", paddingTop: 0 }}>
            <div className="filter-chips">
              {ATTR_SCOPES.map((s) => (
                <button
                  key={s}
                  type="button"
                  className={`chip ${attrScope === s ? "active" : ""}`}
                  onClick={() => setAttrScope(s)}
                >
                  {s}
                </button>
              ))}
            </div>
          </div>
          <Table
            columns={[
              { key: "key", label: "Key", render: (a) => <span className="mono">{a.key}</span> },
              {
                key: "value",
                label: "Value",
                render: (a) => (
                  <span className="mono">
                    {typeof a.value === "object" ? JSON.stringify(a.value) : String(a.value)}
                  </span>
                ),
              },
              {
                key: "updated_at",
                label: "Updated",
                render: (a) => (
                  <span className="muted">
                    {a.updated_at ? new Date(a.updated_at).toLocaleString() : "—"}
                  </span>
                ),
              },
            ]}
            rows={attributes}
            rowKey={(a) => `${a.scope}:${a.key}`}
            empty={
              <Empty
                icon="tune"
                title="No attributes in this scope"
                hint="Add key/value pairs below — useful for metadata and rule context"
              />
            }
          />
          <form className="stack padded-form" onSubmit={saveAttribute}>
            <div className="form-row">
              <Field label="Key">
                <input
                  className="tb-input"
                  value={attrKey}
                  onChange={(e) => setAttrKey(e.target.value)}
                  placeholder="location"
                />
              </Field>
              <Field label="Value">
                <input
                  className="tb-input"
                  value={attrValue}
                  onChange={(e) => setAttrValue(e.target.value)}
                  placeholder='building-a, 42, or {"zone":1}'
                />
              </Field>
              <Button type="submit" variant="primary" icon="save" disabled={attrBusy || !attrKey.trim()}>
                {attrBusy ? "Saving…" : "Save attribute"}
              </Button>
            </div>
          </form>
        </Panel>
      )}

      {tab === "connectivity" && (
        <>
          <Panel title="MQTT credentials">
            <div className="kv-grid">
              <div className="kv-row">
                <div className="k">Username</div>
                <div className="mono">{device.id}</div>
              </div>
              <div className="kv-row">
                <div className="k">Password</div>
                <div className="mono muted">
                  {tokenOnce || "<device_token — only shown once at create>"}
                </div>
              </div>
              <div className="kv-row">
                <div className="k">Telemetry topic</div>
                <div className="mono">ah/v1/{device.id}/telemetry</div>
              </div>
            </div>
          </Panel>
          <Panel title="Reach this server from other networks">
            {!conn?.endpoints?.length && (
              <Empty
                icon="lan"
                title="No endpoints detected"
                hint="Set MQTT_PUBLIC_HOST or install Tailscale on the server"
              />
            )}
            {conn?.endpoints?.map((ep) => (
              <div key={ep.name} className="kv-grid" style={{ marginBottom: "1rem" }}>
                <div className="kv-row">
                  <div className="k">{ep.name}</div>
                  <div>
                    <div className="mono">{ep.tcp}</div>
                    <div className="mono muted">{ep.tls}</div>
                    <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>
                      {ep.recommended_for}
                    </div>
                  </div>
                </div>
              </div>
            ))}
            {conn?.tailscale_ip && (
              <p className="muted" style={{ marginBottom: 0 }}>
                Khuyến nghị: cài Tailscale trên gateway/thiết bị và dùng host{" "}
                <span className="mono">{conn.tailscale_ip}</span> — không cần mở port router.
              </p>
            )}
            {!conn?.tailscale_ip && (
              <p className="muted" style={{ marginBottom: 0 }}>
                Không có Tailscale — mở port-forward 1883/8883 trên router về LAN IP server, hoặc
                chạy <span className="mono">./scripts/mqtt-endpoints.sh</span>.
              </p>
            )}
          </Panel>
        </>
      )}

      {tab === "telemetry" && (
        <>
          <div className="stat-grid">
            {latest.map((m) => (
              <div className="stat-card" key={m.key}>
                <div className="stat-card-meta">
                  <div className="stat-card-label">{m.key}</div>
                  <div className="stat-card-value">{m.value}</div>
                </div>
              </div>
            ))}
          </div>
          {!latest.length && (
            <Panel>
              <Empty
                icon="speed"
                title="Waiting for telemetry"
                hint="Publish metrics to ah/v1/{id}/telemetry"
              />
            </Panel>
          )}
        </>
      )}

      {tab === "history" && (
        <Panel title="Time series">
          {keys.length ? (
            <div className="chart-box">
              <ResponsiveContainer width="100%" height="100%">
                <LineChart data={chartData}>
                  <CartesianGrid strokeDasharray="3 3" stroke="#e0e0e0" />
                  <XAxis dataKey="ts" tick={{ fontSize: 11 }} />
                  <YAxis tick={{ fontSize: 11 }} />
                  <Tooltip />
                  <Legend />
                  {keys.map((k, i) => (
                    <Line
                      key={k}
                      type="monotone"
                      dataKey={k}
                      stroke={["#305680", "#2a7bb8", "#4caf50", "#fb8c00"][i % 4]}
                      dot={false}
                      strokeWidth={2}
                    />
                  ))}
                </LineChart>
              </ResponsiveContainer>
            </div>
          ) : (
            <Empty icon="show_chart" title="No history yet" />
          )}
        </Panel>
      )}

      {tab === "shadow" && (
        <div className="split-2">
          <Panel title="Reported">
            <pre className="json-block">{JSON.stringify(shadow?.reported || {}, null, 2)}</pre>
          </Panel>
          <Panel
            title="Desired"
            actions={
              <Button variant="primary" icon="publish" onClick={saveDesired}>
                Save & publish
              </Button>
            }
          >
            <textarea
              className="tb-textarea"
              rows={12}
              style={{ width: "100%" }}
              value={desiredText}
              onChange={(e) => setDesiredText(e.target.value)}
            />
            {msg && <p className="ok-msg">{msg}</p>}
            {error && <p className="err">{error}</p>}
          </Panel>
        </div>
      )}

      {tab === "commands" && (
        <Panel title="RPC / Commands">
          <div className="form-row">
            <Field label="Command">
              <input className="tb-input" value={cmd} onChange={(e) => setCmd(e.target.value)} />
            </Field>
            <Button variant="primary" icon="send" onClick={sendCommand}>
              Send
            </Button>
          </div>
          {msg && <p className="ok-msg">{msg}</p>}
          {error && <p className="err">{error}</p>}
        </Panel>
      )}

      {tab === "ota" && (
        <Panel title="OTA status">
          <div className="kv-grid">
            <div className="kv-row">
              <div className="k">Status</div>
              <div>{ota?.status || "—"}</div>
            </div>
            <div className="kv-row">
              <div className="k">Target version</div>
              <div>{ota?.target_version || "—"}</div>
            </div>
            <div className="kv-row">
              <div className="k">Reported version</div>
              <div>{ota?.reported_version || "—"}</div>
            </div>
          </div>
          <p className="muted" style={{ marginTop: "1rem" }}>
            Push campaigns from <Link to="/ota">OTA / Firmware</Link>.
          </p>
        </Panel>
      )}
    </>
  );
}
