import { useEffect, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { api } from "../api";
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

  const online = devices.filter((d) => d.last_seen).length;
  const openAlerts = alerts.filter((a) => a.status === "open").length;
  const rulesById = Object.fromEntries(rules.map((r) => [r.id, r]));

  return (
    <>
      <PageHeader
        title="Overview"
        subtitle="Fleet health across devices, alarms, and the rule engine"
        actions={
          <Button variant="primary" icon="add" onClick={() => navigate("/devices")}>
            Add device
          </Button>
        }
      />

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
          value={rules.filter((r) => r.enabled).length}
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
            empty={<Empty icon="devices_other" title="No devices yet" hint="Create your first device" />}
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
                render: (a) => <Badge tone={a.status === "open" ? "major" : "idle"}>{a.status}</Badge>,
              },
              { key: "message", label: "Message" },
            ]}
            rows={alerts.slice(0, 8)}
            rowKey={(a) => a.id}
            onRowClick={() => navigate("/alarms")}
            empty={<Empty icon="notifications_off" title="No alarms" hint="Rule engine is quiet" />}
          />
        </Panel>
      </div>
    </>
  );
}
