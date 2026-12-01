import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { api } from "../api";
import {
  Button,
  Empty,
  PageHeader,
  Panel,
  SeverityBadge,
  StatusBadge,
  Table,
} from "../components/ui";

export default function Alarms() {
  const [alerts, setAlerts] = useState([]);
  const [rules, setRules] = useState([]);
  const [status, setStatus] = useState("open");
  const [error, setError] = useState("");

  async function load() {
    const q = status ? `?status=${encodeURIComponent(status)}` : "";
    const [a, r] = await Promise.all([api(`/api/v1/alerts${q}`), api("/api/v1/rules")]);
    setAlerts(a);
    setRules(r);
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
    const t = setInterval(() => load().catch(() => {}), 4000);
    return () => clearInterval(t);
  }, [status]);

  const rulesById = useMemo(() => Object.fromEntries(rules.map((r) => [r.id, r])), [rules]);

  async function ack(id) {
    await api(`/api/v1/alerts/${id}/ack`, { method: "POST" });
    await load();
  }

  async function resolve(id) {
    await api(`/api/v1/alerts/${id}/resolve`, { method: "POST" });
    await load();
  }

  return (
    <>
      <PageHeader
        title="Alarms"
        subtitle="Monitor severity, acknowledge, and clear alarms across your fleet"
      />

      <Panel>
        <div className="toolbar">
          <div className="toolbar-left">
            <div className="filter-chips">
              {[
                { id: "open", label: "Active" },
                { id: "acked", label: "Acknowledged" },
                { id: "resolved", label: "Cleared" },
                { id: "", label: "All" },
              ].map((s) => (
                <button
                  key={s.id || "all"}
                  type="button"
                  className={`chip ${status === s.id ? "active" : ""}`}
                  onClick={() => setStatus(s.id)}
                >
                  {s.label}
                </button>
              ))}
            </div>
          </div>
        </div>
        {error && <p className="err">{error}</p>}
        <Table
          columns={[
            {
              key: "created_at",
              label: "Created time",
              render: (a) => (
                <span className="muted">{new Date(a.created_at).toLocaleString()}</span>
              ),
            },
            {
              key: "severity",
              label: "Severity",
              render: (a) => (
                <SeverityBadge
                  severity={a.severity || rulesById[a.rule_id]?.severity || "warning"}
                />
              ),
            },
            {
              key: "status",
              label: "Status",
              render: (a) => <StatusBadge status={a.status} />,
            },
            {
              key: "device_id",
              label: "Originator",
              render: (a) => (
                <Link to={`/devices/${a.device_id}`} onClick={(e) => e.stopPropagation()}>
                  {a.device_id}
                </Link>
              ),
            },
            { key: "message", label: "Type / message" },
            {
              key: "value",
              label: "Value",
              render: (a) => a.value ?? "—",
            },
            {
              key: "actions",
              label: "Actions",
              render: (a) => (
                <div className="form-row" style={{ gap: "0.35rem" }} onClick={(e) => e.stopPropagation()}>
                  {a.status === "open" && (
                    <Button
                      variant="outline"
                      onClick={() => ack(a.id).catch((e) => setError(e.message))}
                    >
                      Acknowledge
                    </Button>
                  )}
                  {a.status !== "resolved" && (
                    <Button
                      variant="primary"
                      onClick={() => resolve(a.id).catch((e) => setError(e.message))}
                    >
                      Clear
                    </Button>
                  )}
                </div>
              ),
            },
          ]}
          rows={alerts}
          rowKey={(a) => a.id}
          empty={<Empty icon="notifications_off" title="No alarms" hint="Nothing matches this filter" />}
        />
      </Panel>
    </>
  );
}
