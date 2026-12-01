import { useEffect, useMemo, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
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
import { Empty, SeverityBadge, StatusBadge } from "../components/ui";

function WidgetShell({ widget, children, extra }) {
  return (
    <div className="db-widget">
      <div className="db-widget-head">
        <div className="db-widget-title">
          {widget.icon && <Icon name={widget.icon} size={18} />}
          <span>{widget.title || widget.type}</span>
        </div>
        {extra}
      </div>
      <div className="db-widget-body">{children}</div>
    </div>
  );
}

function usePoll(loader, ms = 4000) {
  const [data, setData] = useState(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let cancelled = false;
    async function tick() {
      try {
        const v = await loader();
        if (!cancelled) {
          setData(v);
          setError("");
        }
      } catch (e) {
        if (!cancelled) setError(e.message);
      }
    }
    tick();
    const id = setInterval(tick, ms);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [loader, ms]);
  return { data, error };
}

export function EntityCountWidget({ widget }) {
  const navigate = useNavigate();
  const entity = widget.config?.entity || "devices";
  const tone = widget.config?.tone || "default";
  const loader = useMemo(
    () => async () => {
      if (entity === "devices") return (await api("/api/v1/devices")).length;
      if (entity === "devices_seen" || entity === "devices_online")
        return (await api("/api/v1/devices")).filter((d) => {
          if (!d.last_seen) return false;
          return Date.now() - new Date(d.last_seen).getTime() < 5 * 60 * 1000;
        }).length;
      if (entity === "rules_active")
        return (await api("/api/v1/rules")).filter((r) => r.enabled).length;
      if (entity.startsWith("alarms_")) {
        const status =
          entity === "alarms_open" ? "open" : entity === "alarms_acked" ? "acked" : "";
        const q = status ? `?status=${status}` : "";
        return (await api(`/api/v1/alerts${q}`)).length;
      }
      return 0;
    },
    [entity]
  );
  const { data, error } = usePoll(loader, 5000);
  const href =
    entity.startsWith("alarms") ? "/alarms" : entity.startsWith("rules") ? "/rules" : "/devices";

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <button
        type="button"
        className={`db-kpi tone-${tone}`}
        onClick={() => navigate(href)}
      >
        <div className="db-kpi-value">{data ?? "…"}</div>
        <div className="db-kpi-label">{widget.title}</div>
      </button>
    </WidgetShell>
  );
}

export function DeviceTableWidget({ widget }) {
  const navigate = useNavigate();
  const limit = widget.config?.limit || 8;
  const loader = useMemo(() => async () => api("/api/v1/devices"), []);
  const { data, error } = usePoll(loader, 5000);
  const rows = (data || []).slice(0, limit);

  return (
    <WidgetShell
      widget={widget}
      extra={
        <Link to="/devices" className="db-widget-link">
          Open
        </Link>
      }
    >
      {error && <p className="err">{error}</p>}
      <table className="tb-table compact">
        <thead>
          <tr>
            <th>Name</th>
            <th>Status</th>
            <th>Last seen</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((d) => (
            <tr key={d.id} className="clickable" onClick={() => navigate(`/devices/${d.id}`)}>
              <td>{d.name}</td>
              <td>
                <StatusBadge status={d.status} />
              </td>
              <td className="muted">
                {d.last_seen ? new Date(d.last_seen).toLocaleString() : "—"}
              </td>
            </tr>
          ))}
          {!rows.length && (
            <tr>
              <td colSpan={3}>
                <Empty icon="devices_other" title="No devices" />
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </WidgetShell>
  );
}

export function AlarmTableWidget({ widget }) {
  const limit = widget.config?.limit || 8;
  const status = widget.config?.status ?? "open";
  const loader = useMemo(
    () => async () => {
      const [alerts, rules] = await Promise.all([
        api(`/api/v1/alerts${status ? `?status=${encodeURIComponent(status)}` : ""}`),
        api("/api/v1/rules"),
      ]);
      return { alerts, rules };
    },
    [status]
  );
  const { data, error } = usePoll(loader, 4000);
  const rulesById = Object.fromEntries((data?.rules || []).map((r) => [r.id, r]));
  const rows = (data?.alerts || []).slice(0, limit);

  return (
    <WidgetShell
      widget={widget}
      extra={
        <Link to="/alarms" className="db-widget-link">
          Open
        </Link>
      }
    >
      {error && <p className="err">{error}</p>}
      <table className="tb-table compact">
        <thead>
          <tr>
            <th>Severity</th>
            <th>Status</th>
            <th>Originator</th>
            <th>Message</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((a) => (
            <tr key={a.id}>
              <td>
                <SeverityBadge severity={rulesById[a.rule_id]?.severity || "warning"} />
              </td>
              <td>
                <StatusBadge status={a.status} />
              </td>
              <td>
                <Link to={`/devices/${a.device_id}`}>{a.device_id}</Link>
              </td>
              <td>{a.message}</td>
            </tr>
          ))}
          {!rows.length && (
            <tr>
              <td colSpan={4}>
                <Empty icon="notifications_off" title="No alarms" />
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </WidgetShell>
  );
}

async function resolveDeviceId(configured) {
  if (configured) return configured;
  const devices = await api("/api/v1/devices");
  return devices[0]?.id || null;
}

/** ThingsBoard Value Card / OpenRemote KPI — one key, large reading. */
export function ValueCardWidget({ widget }) {
  const deviceId = widget.config?.deviceId;
  const key = widget.config?.key || "temperature";
  const unit = widget.config?.unit || "";
  const decimals = widget.config?.decimals ?? 1;
  const loader = useMemo(
    () => async () => {
      let id = deviceId;
      if (!id) {
        const devices = await api("/api/v1/devices");
        id = devices[0]?.id;
      }
      if (!id) return null;
      const latest = await api(`/api/v1/devices/${id}/telemetry/latest`);
      const row = (latest || []).find((r) => r.key === key) || (latest || [])[0];
      return { id, row };
    },
    [deviceId, key]
  );
  const { data, error } = usePoll(loader, 3000);
  const val = data?.row?.value;
  const shown =
    typeof val === "number" ? Number(val).toFixed(decimals) : val ?? "—";
  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <div className="value-card">
        <div className="value-card-num">
          {shown}
          {unit && <span className="value-card-unit">{unit}</span>}
        </div>
        <div className="value-card-key">{data?.row?.key || key}</div>
        {data?.id && (
          <Link className="muted" to={`/devices/${data.id}`}>
            {data.id}
          </Link>
        )}
      </div>
    </WidgetShell>
  );
}

/** OpenRemote / TB attributes card */
export function AttributesCardWidget({ widget }) {
  const deviceId = widget.config?.deviceId;
  const scope = widget.config?.scope || "server";
  const loader = useMemo(
    () => async () => {
      let id = deviceId;
      if (!id) {
        const devices = await api("/api/v1/devices");
        id = devices[0]?.id;
      }
      if (!id) return [];
      return api(`/api/v1/devices/${id}/attributes?scope=${encodeURIComponent(scope)}`);
    },
    [deviceId, scope]
  );
  const { data, error } = usePoll(loader, 5000);
  const rows = data || [];
  return (
    <WidgetShell widget={widget} extra={<span className="muted">{scope}</span>}>
      {error && <p className="err">{error}</p>}
      {!rows.length ? (
        <Empty icon="tune" title="No attributes" hint={`Scope: ${scope}`} />
      ) : (
        <ul className="attr-list">
          {rows.slice(0, widget.config?.limit || 12).map((a) => (
            <li key={`${a.scope}-${a.key}`}>
              <span>{a.key}</span>
              <strong>{typeof a.value === "object" ? JSON.stringify(a.value) : String(a.value)}</strong>
            </li>
          ))}
        </ul>
      )}
    </WidgetShell>
  );
}

export function LatestTelemetryWidget({ widget }) {
  const loader = useMemo(
    () => async () => {
      const id = await resolveDeviceId(widget.config?.deviceId);
      if (!id) return { id: null, latest: [] };
      return { id, latest: await api(`/api/v1/devices/${id}/telemetry/latest`) };
    },
    [widget.config?.deviceId]
  );
  const { data, error } = usePoll(loader, 2500);

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      {!data?.id && <Empty icon="sensors" title="No device" hint="Create a device first" />}
      {data?.id && (
        <>
          <p className="muted" style={{ marginTop: 0, fontSize: 12 }}>
            Device: <Link to={`/devices/${data.id}`}>{data.id}</Link>
          </p>
          <div className="db-latest-grid">
            {(data.latest || []).map((m) => (
              <div className="db-latest-item" key={m.key}>
                <div className="k">{m.key}</div>
                <div className="v">{m.value}</div>
              </div>
            ))}
            {!data.latest?.length && <Empty icon="speed" title="Waiting for telemetry" />}
          </div>
        </>
      )}
    </WidgetShell>
  );
}

export function TimeseriesWidget({ widget }) {
  const limit = widget.config?.limit || 100;
  const loader = useMemo(
    () => async () => {
      const id = await resolveDeviceId(widget.config?.deviceId);
      if (!id) return { id: null, history: [] };
      return {
        id,
        history: normalizeTelemetryList(
          await api(`/api/v1/devices/${id}/telemetry?limit=${limit}&resolution=auto`)
        ),
      };
    },
    [widget.config?.deviceId, limit]
  );
  const { data, error } = usePoll(loader, 3000);

  const chartData = useMemo(() => {
    const byTs = {};
    for (const r of [...(data?.history || [])].reverse()) {
      const ts = new Date(r.ts).toLocaleTimeString();
      byTs[ts] = byTs[ts] || { ts };
      byTs[ts][r.key] = r.value;
    }
    return Object.values(byTs);
  }, [data]);

  const keys = useMemo(
    () => [...new Set((data?.history || []).map((r) => r.key))],
    [data]
  );

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      {!data?.id && <Empty icon="show_chart" title="No device" />}
      {data?.id && keys.length === 0 && <Empty icon="show_chart" title="No history yet" />}
      {data?.id && keys.length > 0 && (
        <div className="chart-box" style={{ height: "100%", minHeight: 220 }}>
          <ResponsiveContainer width="100%" height="100%">
            <LineChart data={chartData}>
              <CartesianGrid strokeDasharray="3 3" stroke="#e0e0e0" />
              <XAxis dataKey="ts" tick={{ fontSize: 10 }} />
              <YAxis tick={{ fontSize: 10 }} />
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
      )}
    </WidgetShell>
  );
}

export function ShadowCardWidget({ widget }) {
  const loader = useMemo(
    () => async () => {
      const id = await resolveDeviceId(widget.config?.deviceId);
      if (!id) return { id: null, shadow: null };
      return { id, shadow: await api(`/api/v1/devices/${id}/shadow`) };
    },
    [widget.config?.deviceId]
  );
  const { data, error } = usePoll(loader, 4000);

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      {!data?.id && <Empty icon="cloud" title="No device" />}
      {data?.id && (
        <pre className="json-block">{JSON.stringify(data.shadow?.reported || {}, null, 2)}</pre>
      )}
    </WidgetShell>
  );
}

export function MarkdownWidget({ widget }) {
  return (
    <WidgetShell widget={widget}>
      <p className="db-markdown">{widget.config?.text || ""}</p>
    </WidgetShell>
  );
}

function formatReading(v) {
  if (v == null || Number.isNaN(Number(v))) return "—";
  const n = Number(v);
  if (Math.abs(n) >= 1000) return n.toFixed(0);
  if (Number.isInteger(n)) return String(n);
  return n.toFixed(1);
}

async function loadFleetSnapshot(deviceNames) {
  const devices = await api("/api/v1/devices");
  const wanted = new Set(deviceNames || []);
  const selected = wanted.size
    ? devices.filter((d) => wanted.has(d.name))
    : devices.filter((d) => String(d.name || "").startsWith("VF-"));
  const rows = await Promise.all(
    selected.map(async (d) => {
      try {
        const latest = await api(`/api/v1/devices/${d.id}/telemetry/latest`);
        return { device: d, latest: latest || [] };
      } catch {
        return { device: d, latest: [] };
      }
    })
  );
  return rows;
}

export function SiteMapWidget({ widget }) {
  const zones = widget.config?.zones || [];
  const names = useMemo(() => zones.map((z) => z.deviceName).filter(Boolean), [zones]);
  const loader = useMemo(() => () => loadFleetSnapshot(names), [names]);
  const { data, error } = usePoll(loader, widget.config?.pollMs || 2500);
  const byName = Object.fromEntries((data || []).map((r) => [r.device.name, r]));

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <div className="site-map">
        <img
          className="site-map-img"
          src={widget.config?.image || "/sites/campus/overview.jpg"}
          alt="Campus overview"
        />
        <div className="site-map-overlay">
          {zones.map((z) => {
            const snap = byName[z.deviceName];
            const top = snap?.latest?.[0];
            const online = Boolean(snap?.device?.last_seen);
            return (
              <Link
                key={z.deviceName || z.zone}
                to={snap?.device ? `/devices/${snap.device.id}` : "/devices"}
                className={`site-pin ${online ? "online" : "offline"}`}
                style={{ left: `${z.x ?? 50}%`, top: `${z.y ?? 50}%` }}
                title={z.title || z.deviceName}
              >
                <span className="site-pin-dot" />
                <span className="site-pin-card">
                  <strong>{z.title || z.deviceName}</strong>
                  <em>
                    {top ? `${top.key}: ${formatReading(top.value)}` : online ? "live…" : "offline"}
                  </em>
                </span>
              </Link>
            );
          })}
        </div>
      </div>
      {widget.config?.caption && <p className="site-caption">{widget.config.caption}</p>}
    </WidgetShell>
  );
}

export function ZoneGalleryWidget({ widget }) {
  const zones = widget.config?.zones || [];
  const names = useMemo(() => zones.map((z) => z.deviceName).filter(Boolean), [zones]);
  const loader = useMemo(() => () => loadFleetSnapshot(names), [names]);
  const { data, error } = usePoll(loader, widget.config?.pollMs || 2500);
  const byName = Object.fromEntries((data || []).map((r) => [r.device.name, r]));

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <div className="zone-gallery">
        {zones.map((z) => {
          const snap = byName[z.deviceName];
          const keys = z.keys || [];
          const readings = (snap?.latest || []).filter((m) => !keys.length || keys.includes(m.key));
          const show = (readings.length ? readings : snap?.latest || []).slice(0, 4);
          return (
            <Link
              key={z.deviceName || z.zone}
              className="zone-card"
              to={snap?.device ? `/devices/${snap.device.id}` : "/devices"}
            >
              <div className="zone-card-media">
                <img src={z.image || "/sites/campus/overview.jpg"} alt={z.title || z.deviceName} />
                <span className={`zone-live ${snap?.device?.last_seen ? "on" : "off"}`}>
                  {snap?.device?.last_seen ? "LIVE" : "OFF"}
                </span>
              </div>
              <div className="zone-card-body">
                <h3>{z.title || z.deviceName}</h3>
                <p className="muted">{z.deviceName}</p>
                <div className="zone-metrics">
                  {show.map((m) => (
                    <div key={m.key} className="zone-metric">
                      <span>{m.key}</span>
                      <strong>{formatReading(m.value)}</strong>
                    </div>
                  ))}
                  {!show.length && <div className="muted">Waiting for telemetry…</div>}
                </div>
              </div>
            </Link>
          );
        })}
      </div>
    </WidgetShell>
  );
}

export function FleetLiveWidget({ widget }) {
  const names = widget.config?.deviceNames || [];
  const loader = useMemo(() => () => loadFleetSnapshot(names), [names]);
  const { data, error } = usePoll(loader, widget.config?.pollMs || 2000);

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <div className="fleet-live">
        {(data || []).map(({ device, latest }) => (
          <Link key={device.id} to={`/devices/${device.id}`} className="fleet-row">
            <div className="fleet-row-head">
              <span className={`pulse-dot ${device.last_seen ? "on" : ""}`} />
              <strong>{device.name}</strong>
              <StatusBadge status={device.status} />
            </div>
            <div className="fleet-chips">
              {(latest || []).slice(0, 5).map((m) => (
                <span key={m.key} className="fleet-chip">
                  <em>{m.key}</em> {formatReading(m.value)}
                </span>
              ))}
              {!latest?.length && <span className="muted">no data yet</span>}
            </div>
          </Link>
        ))}
        {!(data || []).length && <Empty icon="sensors" title="No fleet devices" hint="Run AH_VirtualFleet" />}
      </div>
    </WidgetShell>
  );
}

function readingMap(latest) {
  const m = {};
  for (const r of latest || []) m[r.key] = r.value;
  return m;
}

async function loadMotelRooms(rooms) {
  const devices = await api("/api/v1/devices");
  const byName = Object.fromEntries(devices.map((d) => [d.name, d]));
  const byId = Object.fromEntries(devices.map((d) => [d.id, d]));
  return Promise.all(
    (rooms || []).map(async (room) => {
      const device = (room.deviceId && byId[room.deviceId]) || byName[room.deviceName];
      if (!device) return { room, device: null, latest: [], shadow: null };
      const [latest, shadow] = await Promise.all([
        api(`/api/v1/devices/${device.id}/telemetry/latest`).catch(() => []),
        api(`/api/v1/devices/${device.id}/shadow`).catch(() => null),
      ]);
      return { room, device, latest: latest || [], shadow };
    })
  );
}

async function setRoomRelays(deviceId, patch) {
  const shadow = await api(`/api/v1/devices/${deviceId}/shadow`);
  const desired = { ...(shadow?.desired || {}), ...patch };
  await api(`/api/v1/devices/${deviceId}/shadow`, {
    method: "PUT",
    body: { desired },
  });
}

export function MotelSummaryWidget({ widget }) {
  const names = widget.config?.deviceNames || [];
  const loader = useMemo(() => () => loadFleetSnapshot(names), [names]);
  const { data, error } = usePoll(loader, widget.config?.pollMs || 2000);

  const stats = useMemo(() => {
    const rows = data || [];
    let acOn = 0;
    let waterOn = 0;
    let power = 0;
    let energy = 0;
    let water = 0;
    let online = 0;
    for (const r of rows) {
      if (r.device?.last_seen) online += 1;
      const m = readingMap(r.latest);
      if (Number(m.ac_relay) === 1) acOn += 1;
      if (Number(m.water_valve) === 1) waterOn += 1;
      power += Number(m.ac_power_w) || 0;
      energy += Number(m.ac_energy_kwh) || 0;
      water += Number(m.water_m3) || 0;
    }
    return {
      rooms: rows.length,
      online,
      acOn,
      waterOn,
      power,
      energy,
      water,
    };
  }, [data]);

  return (
    <WidgetShell widget={widget}>
      {error && <p className="err">{error}</p>}
      <div className="motel-summary">
        <div className="motel-kpi">
          <span>Phòng online</span>
          <strong>
            {stats.online}/{stats.rooms}
          </strong>
        </div>
        <div className="motel-kpi">
          <span>AC đang bật</span>
          <strong className="tone-ac">{stats.acOn}</strong>
        </div>
        <div className="motel-kpi">
          <span>Van nước mở</span>
          <strong className="tone-water">{stats.waterOn}</strong>
        </div>
        <div className="motel-kpi">
          <span>Công suất AC</span>
          <strong>{formatReading(stats.power)} W</strong>
        </div>
        <div className="motel-kpi">
          <span>Điện tích lũy</span>
          <strong>{formatReading(stats.energy)} kWh</strong>
        </div>
        <div className="motel-kpi">
          <span>Tổng khối nước</span>
          <strong>{formatReading(stats.water)} m³</strong>
        </div>
      </div>
    </WidgetShell>
  );
}

export function MotelRoomsWidget({ widget }) {
  const rooms = widget.config?.rooms || [];
  const loader = useMemo(() => () => loadMotelRooms(rooms), [rooms]);
  const { data, error } = usePoll(loader, widget.config?.pollMs || 1800);
  const [busy, setBusy] = useState("");
  const [localErr, setLocalErr] = useState("");

  async function toggle(deviceId, key, next) {
    setLocalErr("");
    setBusy(`${deviceId}:${key}`);
    try {
      await setRoomRelays(deviceId, { [key]: next ? 1 : 0 });
    } catch (e) {
      setLocalErr(e.message || "control failed");
    } finally {
      setBusy("");
    }
  }

  return (
    <WidgetShell widget={widget}>
      {(error || localErr) && <p className="err">{error || localErr}</p>}
      <div className="motel-rooms">
        {(data || []).map(({ room, device, latest }) => {
          const m = readingMap(latest);
          const acOn = Number(m.ac_relay) === 1;
          const waterOn = Number(m.water_valve) === 1;
          const id = device?.id;
          return (
            <div key={room.deviceName || room.title} className="motel-room">
              <div className="motel-room-media">
                <img src={room.image || "/sites/motel/room.jpg"} alt={room.title} />
                <span className={`zone-live ${device?.last_seen ? "on" : "off"}`}>
                  {device?.last_seen ? "LIVE" : "OFF"}
                </span>
              </div>
              <div className="motel-room-body">
                <div className="motel-room-head">
                  <div>
                    <h3>{room.title || room.deviceName}</h3>
                    <p className="muted">
                      Tầng {room.floor ?? "—"} · {room.deviceName}
                    </p>
                  </div>
                  {id && (
                    <Link to={`/devices/${id}`} className="db-widget-link">
                      Chi tiết
                    </Link>
                  )}
                </div>

                <div className="motel-meters">
                  <div>
                    <span>AC</span>
                    <strong>{formatReading(m.ac_power_w)} W</strong>
                    <em>{formatReading(m.ac_energy_kwh)} kWh</em>
                  </div>
                  <div>
                    <span>Nước</span>
                    <strong>{formatReading(m.water_m3)} m³</strong>
                    <em>{formatReading(m.water_flow_lpm)} L/min</em>
                  </div>
                  <div>
                    <span>Phòng</span>
                    <strong>{formatReading(m.room_temp)} °C</strong>
                    <em>{Number(m.occupied) === 1 ? "có khách" : "trống"}</em>
                  </div>
                </div>

                <div className="motel-controls">
                  <button
                    type="button"
                    className={`motel-toggle ${acOn ? "on ac" : ""}`}
                    disabled={!id || busy === `${id}:ac_relay`}
                    onClick={() => id && toggle(id, "ac_relay", !acOn)}
                  >
                    <Icon name="mode_fan" size={18} />
                    AC {acOn ? "ON" : "OFF"}
                  </button>
                  <button
                    type="button"
                    className={`motel-toggle ${waterOn ? "on water" : ""}`}
                    disabled={!id || busy === `${id}:water_valve`}
                    onClick={() => id && toggle(id, "water_valve", !waterOn)}
                  >
                    <Icon name="water_drop" size={18} />
                    Nước {waterOn ? "MỞ" : "KHÓA"}
                  </button>
                </div>
              </div>
            </div>
          );
        })}
        {!(data || []).length && (
          <Empty icon="apartment" title="Chưa có phòng" hint="Chạy AH_MotelFleet" />
        )}
      </div>
    </WidgetShell>
  );
}

export function renderWidget(widget) {
  switch (widget.type) {
    case "entity_count":
      return <EntityCountWidget widget={widget} />;
    case "device_table":
      return <DeviceTableWidget widget={widget} />;
    case "alarm_table":
      return <AlarmTableWidget widget={widget} />;
    case "value_card":
      return <ValueCardWidget widget={widget} />;
    case "attributes_card":
      return <AttributesCardWidget widget={widget} />;
    case "latest_telemetry":
      return <LatestTelemetryWidget widget={widget} />;
    case "timeseries":
      return <TimeseriesWidget widget={widget} />;
    case "shadow_card":
      return <ShadowCardWidget widget={widget} />;
    case "markdown":
      return <MarkdownWidget widget={widget} />;
    case "site_map":
      return <SiteMapWidget widget={widget} />;
    case "zone_gallery":
      return <ZoneGalleryWidget widget={widget} />;
    case "fleet_live":
      return <FleetLiveWidget widget={widget} />;
    case "motel_summary":
      return <MotelSummaryWidget widget={widget} />;
    case "motel_rooms":
      return <MotelRoomsWidget widget={widget} />;
    default:
      return (
        <WidgetShell widget={widget}>
          <Empty icon="extension" title={`Unknown widget: ${widget.type}`} />
        </WidgetShell>
      );
  }
}

export function DashboardGrid({ configuration }) {
  const columns = configuration?.columns || 24;
  const margin = configuration?.margin ?? 8;
  const widgets = configuration?.widgets || [];
  const rowHeight = 36;

  const maxRow = widgets.reduce((m, w) => Math.max(m, (w.row || 0) + (w.sizeY || 3)), 8);

  return (
    <div
      className="db-grid"
      style={{
        gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
        gridAutoRows: `${rowHeight}px`,
        gap: margin,
        minHeight: maxRow * (rowHeight + margin),
        background: configuration?.backgroundColor || "transparent",
      }}
    >
      {widgets.map((w) => (
        <div
          key={w.id || `${w.type}-${w.col}-${w.row}`}
          className="db-grid-item"
          style={{
            gridColumn: `${(w.col || 0) + 1} / span ${w.sizeX || 6}`,
            gridRow: `${(w.row || 0) + 1} / span ${w.sizeY || 3}`,
          }}
        >
          {renderWidget(w)}
        </div>
      ))}
      {!widgets.length && (
        <div style={{ gridColumn: "1 / -1" }}>
          <Empty icon="dashboard" title="Empty canvas" hint="Add widgets via template or API" />
        </div>
      )}
    </div>
  );
}
