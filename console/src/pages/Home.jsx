import { useEffect, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { api } from "../api";
import Icon from "../components/Icon";
import {
  Badge,
  Button,
  Empty,
  PageHeader,
  Panel,
  SeverityBadge,
  StatCard,
  StatusBadge,
  Table,
} from "../components/ui";

function severityFromAlert(a, rulesById) {
  const rule = rulesById[a.rule_id];
  return rule?.severity || "warning";
}

const QUICK_START = [
  {
    to: "/profiles",
    icon: "category",
    title: "Define profiles",
    hint: "Transport defaults for new hardware",
  },
  {
    to: "/devices",
    icon: "devices_other",
    title: "Register devices",
    hint: "Issue credentials and connect MQTT",
  },
  {
    to: "/rules",
    icon: "account_tree",
    title: "Create rules",
    hint: "Threshold alarms from telemetry",
  },
  {
    to: "/dashboards",
    icon: "dashboard",
    title: "Open dashboards",
    hint: "Live KPI boards for your fleet",
  },
];

export default function Home() {
  const navigate = useNavigate();
  const [devices, setDevices] = useState([]);
  const [alerts, setAlerts] = useState([]);
  const [rules, setRules] = useState([]);
  const [firmware, setFirmware] = useState([]);
  const [error, setError] = useState("");

  useEffect(() => {
    Promise.all([
      api("/api/v1/devices"),
      api("/api/v1/alerts"),
      api("/api/v1/rules"),
      api("/api/v1/firmware"),
    ])
      .then(([d, a, r, f]) => {
        setDevices(d);
        setAlerts(a);
        setRules(r);
        setFirmware(f);
      })
      .catch((e) => setError(e.message));
  }, []);

  const online = devices.filter((d) => {
    if (!d.last_seen) return false;
    return Date.now() - new Date(d.last_seen).getTime() < 5 * 60 * 1000;
  }).length;
  const openAlerts = alerts.filter((a) => a.status === "open").length;
  const activeRules = rules.filter((r) => r.enabled).length;
  const rulesById = Object.fromEntries(rules.map((r) => [r.id, r]));
  const isNewTenant = devices.length === 0;
  const onlinePct = devices.length ? Math.round((online / devices.length) * 100) : 0;

  return (
    <>
      <section className="home-hero">
        <div className="home-hero-copy">
          <p className="home-hero-brand">
            <span className="wm-alpha">ALPHA</span> <span className="wm-hydra">HYDRA</span>
          </p>
          <h1 className="home-hero-title">One core. Many nodes.</h1>
          <p className="home-hero-sub">
            {isNewTenant
              ? "Welcome — connect your first device to light up the fleet."
              : "Fleet health across devices, alarms, and the rule engine."}
          </p>
          <div className="home-hero-actions">
            <Button variant="primary" icon="add" onClick={() => navigate("/devices")}>
              Add device
            </Button>
            <Button variant="ghost" icon="dashboard" onClick={() => navigate("/dashboards")}>
              Dashboards
            </Button>
          </div>
        </div>
        <div className="home-hero-pulse" aria-hidden>
          <div className="hero-ring">
            <img src="/brand/alpha-hydra-icon.jpg" alt="" />
          </div>
          <div className="hero-metrics">
            <div>
              <strong>{onlinePct}%</strong>
              <span>nodes online</span>
            </div>
            <div>
              <strong>{openAlerts}</strong>
              <span>open alarms</span>
            </div>
            <div>
              <strong>{activeRules}</strong>
              <span>live rules</span>
            </div>
          </div>
        </div>
      </section>

      {isNewTenant && (
        <section className="onboard-card">
          <div className="onboard-card-head">
            <Icon name="rocket_launch" size={28} />
            <div>
              <h2>Get started in four steps</h2>
              <p className="muted">Profiles → devices → rules → dashboards.</p>
            </div>
          </div>
          <div className="onboard-steps">
            {QUICK_START.map((s, i) => (
              <Link key={s.to} to={s.to} className="onboard-step">
                <span className="onboard-step-num">{i + 1}</span>
                <Icon name={s.icon} size={22} />
                <strong>{s.title}</strong>
                <em>{s.hint}</em>
              </Link>
            ))}
          </div>
        </section>
      )}

      {!isNewTenant && (
        <PageHeader
          title="Overview"
          subtitle="Live snapshot of the control plane"
        />
      )}

      <div className="stat-grid">
        <StatCard
          icon="devices_other"
          label="Devices"
          value={devices.length}
          onClick={() => navigate("/devices")}
        />
        <StatCard
          icon="sensors"
          label="Seen recently"
          value={online}
          tone="ok"
          onClick={() => navigate("/devices")}
        />
        <StatCard
          icon="notifications_active"
          label="Open alarms"
          value={openAlerts}
          tone={openAlerts ? "danger" : "default"}
          onClick={() => navigate("/alarms")}
        />
        <StatCard
          icon="account_tree"
          label="Active rules"
          value={activeRules}
          onClick={() => navigate("/rules")}
        />
        <StatCard
          icon="system_update"
          label="Firmware"
          value={firmware.length}
          onClick={() => navigate("/ota")}
        />
      </div>

      {error && <p className="err">{error}</p>}

      <div className="split-2">
        <Panel
          title="Devices"
          actions={
            <Link to="/devices">
              <Button variant="ghost" icon="open_in_new">
                Open
              </Button>
            </Link>
          }
        >
          <Table
            columns={[
              { key: "name", label: "Name" },
              {
                key: "status",
                label: "Status",
                render: (d) => <StatusBadge status={d.status} />,
              },
              {
                key: "last_seen",
                label: "Last seen",
                render: (d) => (
                  <span className="muted">
                    {d.last_seen ? new Date(d.last_seen).toLocaleString() : "—"}
                  </span>
                ),
              },
            ]}
            rows={devices.slice(0, 8)}
            rowKey={(d) => d.id}
            onRowClick={(d) => navigate(`/devices/${d.id}`)}
            empty={
              <Empty
                icon="devices_other"
                title="No devices yet"
                hint="Create a profile, then register your first gateway or sensor"
              />
            }
          />
        </Panel>

        <Panel
          title="Latest alarms"
          actions={
            <Link to="/alarms">
              <Button variant="ghost" icon="open_in_new">
                Open
              </Button>
            </Link>
          }
        >
          <Table
            columns={[
              {
                key: "severity",
                label: "Severity",
                render: (a) => <SeverityBadge severity={severityFromAlert(a, rulesById)} />,
              },
              {
                key: "status",
                label: "Status",
                render: (a) => (
                  <Badge tone={a.status === "open" ? "major" : "idle"}>{a.status}</Badge>
                ),
              },
              { key: "message", label: "Message" },
            ]}
            rows={alerts.slice(0, 8)}
            rowKey={(a) => a.id}
            onRowClick={() => navigate("/alarms")}
            empty={
              <Empty
                icon="notifications_off"
                title="No alarms"
                hint="Rules will raise alarms when telemetry crosses thresholds"
              />
            }
          />
        </Panel>
      </div>
    </>
  );
}
