import { useEffect, useState } from "react";
import { api } from "../api";
import {
  Button,
  Dialog,
  Empty,
  Field,
  PageHeader,
  Panel,
  SeverityBadge,
  StatusBadge,
  Table,
} from "../components/ui";

const emptyForm = {
  name: "",
  metric: "temperature",
  operator: "gt",
  threshold: 30,
  severity: "warning",
  webhook_url: "",
};

export default function Rules() {
  const [rules, setRules] = useState([]);
  const [form, setForm] = useState(emptyForm);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    setRules(await api("/api/v1/rules"));
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
  }, []);

  async function create(e) {
    e?.preventDefault?.();
    setBusy(true);
    setError("");
    try {
      await api("/api/v1/rules", {
        method: "POST",
        body: {
          ...form,
          threshold: Number(form.threshold),
          webhook_url: form.webhook_url || null,
        },
      });
      setForm(emptyForm);
      setOpen(false);
      await load();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  async function toggle(rule) {
    const path = rule.enabled ? "disable" : "enable";
    await api(`/api/v1/rules/${rule.id}/${path}`, { method: "POST" });
    await load();
  }

  async function remove(id) {
    await api(`/api/v1/rules/${id}`, { method: "DELETE" });
    await load();
  }

  return (
    <>
      <PageHeader
        title="Rule chains"
        subtitle="Threshold rules that create alarms from telemetry"
        actions={
          <Button variant="primary" icon="add" onClick={() => setOpen(true)}>
            Create rule
          </Button>
        }
      />

      <Panel>
        {error && !open && <p className="err">{error}</p>}
        <Table
          columns={[
            { key: "name", label: "Name", render: (r) => <strong>{r.name}</strong> },
            {
              key: "condition",
              label: "Condition",
              render: (r) => (
                <span className="mono">
                  {r.metric} {r.operator} {r.threshold}
                </span>
              ),
            },
            {
              key: "severity",
              label: "Severity",
              render: (r) => <SeverityBadge severity={r.severity} />,
            },
            {
              key: "enabled",
              label: "Enabled",
              render: (r) => <StatusBadge status={r.enabled ? "active" : "inactive"} />,
            },
            {
              key: "actions",
              label: "Actions",
              render: (r) => (
                <div className="form-row" style={{ gap: "0.35rem" }} onClick={(e) => e.stopPropagation()}>
                  <Button variant="ghost" onClick={() => toggle(r).catch((e) => setError(e.message))}>
                    {r.enabled ? "Disable" : "Enable"}
                  </Button>
                  <Button
                    variant="danger-ghost"
                    onClick={() => remove(r.id).catch((e) => setError(e.message))}
                  >
                    Delete
                  </Button>
                </div>
              ),
            },
          ]}
          rows={rules}
          rowKey={(r) => r.id}
          empty={<Empty icon="account_tree" title="No rule chains" hint="Create a threshold rule to raise alarms" />}
        />
      </Panel>

      <Dialog
        open={open}
        title="Create rule"
        onClose={() => setOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy || !form.name.trim()} onClick={create}>
              {busy ? "Saving…" : "Add"}
            </Button>
          </>
        }
      >
        <form className="stack" onSubmit={create}>
          <Field label="Name">
            <input
              className="tb-input"
              required
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              placeholder="temp-high"
            />
          </Field>
          <Field label="Metric">
            <input
              className="tb-input"
              value={form.metric}
              onChange={(e) => setForm({ ...form, metric: e.target.value })}
            />
          </Field>
          <div className="form-row">
            <Field label="Operator">
              <select
                className="tb-select"
                value={form.operator}
                onChange={(e) => setForm({ ...form, operator: e.target.value })}
              >
                <option value="gt">gt</option>
                <option value="gte">gte</option>
                <option value="lt">lt</option>
                <option value="lte">lte</option>
                <option value="eq">eq</option>
              </select>
            </Field>
            <Field label="Threshold">
              <input
                className="tb-input"
                type="number"
                step="any"
                value={form.threshold}
                onChange={(e) => setForm({ ...form, threshold: e.target.value })}
              />
            </Field>
          </div>
          <Field label="Severity">
            <select
              className="tb-select"
              value={form.severity}
              onChange={(e) => setForm({ ...form, severity: e.target.value })}
            >
              <option value="critical">CRITICAL</option>
              <option value="major">MAJOR</option>
              <option value="minor">MINOR</option>
              <option value="warning">WARNING</option>
              <option value="indeterminate">INDETERMINATE</option>
            </select>
          </Field>
          <Field label="Webhook URL (optional)">
            <input
              className="tb-input"
              value={form.webhook_url}
              onChange={(e) => setForm({ ...form, webhook_url: e.target.value })}
              placeholder="https://…"
            />
          </Field>
          {error && <p className="err">{error}</p>}
        </form>
      </Dialog>
    </>
  );
}
