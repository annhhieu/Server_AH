import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api";
import {
  Button,
  Dialog,
  Empty,
  Field,
  PageHeader,
  Panel,
  Table,
} from "../components/ui";
import Icon from "../components/Icon";

export default function Dashboards() {
  const navigate = useNavigate();
  const [list, setList] = useState([]);
  const [templates, setTemplates] = useState([]);
  const [error, setError] = useState("");
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [templateKey, setTemplateKey] = useState("tenant_overview");
  const [busy, setBusy] = useState(false);

  async function load() {
    const [d, t] = await Promise.all([
      api("/api/v1/dashboards"),
      api("/api/v1/dashboard-templates"),
    ]);
    setList(d);
    setTemplates(t);
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
  }, []);

  async function create(e) {
    e?.preventDefault?.();
    setBusy(true);
    setError("");
    try {
      const body = {
        title: title.trim() || templates.find((x) => x.key === templateKey)?.title || "Dashboard",
        template_key: templateKey === "blank" ? null : templateKey,
        configuration: templateKey === "blank" ? { columns: 24, margin: 8, widgets: [] } : undefined,
      };
      const dash = await api("/api/v1/dashboards", { method: "POST", body });
      setOpen(false);
      setTitle("");
      await load();
      navigate(`/dashboards/${dash.id}`);
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  async function remove(id) {
    await api(`/api/v1/dashboards/${id}`, { method: "DELETE" });
    await load();
  }

  return (
    <>
      <PageHeader
        title="Dashboards"
        subtitle="ThingsBoard-style widget boards — 24-column grid layouts"
        actions={
          <Button variant="primary" icon="add" onClick={() => setOpen(true)}>
            Create dashboard
          </Button>
        }
      />

      <div className="stat-grid" style={{ marginBottom: "1rem" }}>
        {templates
          .filter((t) => t.key !== "blank")
          .map((t) => (
            <button
              key={t.key}
              type="button"
              className="stat-card"
              onClick={() => {
                setTemplateKey(t.key);
                setTitle(t.title);
                setOpen(true);
              }}
            >
              <div className="stat-card-ico">
                <Icon name="dashboard_customize" size={26} />
              </div>
              <div className="stat-card-meta">
                <div className="stat-card-label">Template</div>
                <div className="stat-card-value" style={{ fontSize: 16 }}>
                  {t.title}
                </div>
                <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>
                  {t.description}
                </div>
              </div>
            </button>
          ))}
      </div>

      <Panel title="All dashboards">
        {error && !open && <p className="err">{error}</p>}
        <Table
          columns={[
            {
              key: "title",
              label: "Title",
              render: (d) => (
                <strong style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                  <Icon name="dashboard" size={18} />
                  {d.title}
                </strong>
              ),
            },
            {
              key: "template_key",
              label: "Template",
              render: (d) => <span className="mono muted">{d.template_key || "custom"}</span>,
            },
            {
              key: "widgets",
              label: "Widgets",
              render: (d) => d.configuration?.widgets?.length ?? 0,
            },
            {
              key: "updated_at",
              label: "Updated",
              render: (d) => (
                <span className="muted">{new Date(d.updated_at).toLocaleString()}</span>
              ),
            },
            {
              key: "actions",
              label: "Actions",
              render: (d) => (
                <div className="form-row" style={{ gap: 6 }} onClick={(e) => e.stopPropagation()}>
                  <Button variant="outline" onClick={() => navigate(`/dashboards/${d.id}`)}>
                    Open
                  </Button>
                  <Button
                    variant="danger-ghost"
                    onClick={() => remove(d.id).catch((e) => setError(e.message))}
                  >
                    Delete
                  </Button>
                </div>
              ),
            },
          ]}
          rows={list}
          rowKey={(d) => d.id}
          onRowClick={(d) => navigate(`/dashboards/${d.id}`)}
          empty={<Empty icon="dashboard" title="No dashboards" hint="Create from a template" />}
        />
      </Panel>

      <Dialog
        open={open}
        title="Create dashboard"
        onClose={() => setOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy} onClick={create}>
              {busy ? "Creating…" : "Create"}
            </Button>
          </>
        }
      >
        <form className="stack" onSubmit={create}>
          <Field label="Title">
            <input
              className="tb-input"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="My dashboard"
              autoFocus
            />
          </Field>
          <Field label="Architecture template">
            <select
              className="tb-select"
              value={templateKey}
              onChange={(e) => setTemplateKey(e.target.value)}
            >
              {templates.map((t) => (
                <option key={t.key} value={t.key}>
                  {t.title} — {t.description}
                </option>
              ))}
            </select>
          </Field>
          {error && <p className="err">{error}</p>}
        </form>
      </Dialog>
    </>
  );
}
