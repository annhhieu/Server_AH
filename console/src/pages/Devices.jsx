import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api";
import {
  Button,
  Dialog,
  Empty,
  Field,
  PageHeader,
  Panel,
  SearchBox,
  StatusBadge,
  Table,
} from "../components/ui";

export default function Devices() {
  const navigate = useNavigate();
  const [devices, setDevices] = useState([]);
  const [q, setQ] = useState("");
  const [statusFilter, setStatusFilter] = useState("all");
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [token, setToken] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    setDevices(await api("/api/v1/devices"));
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
  }, []);

  const filtered = useMemo(() => {
    return devices.filter((d) => {
      const matchQ =
        !q ||
        d.name.toLowerCase().includes(q.toLowerCase()) ||
        d.id.toLowerCase().includes(q.toLowerCase());
      const matchS = statusFilter === "all" || d.status === statusFilter;
      return matchQ && matchS;
    });
  }, [devices, q, statusFilter]);

  async function createDevice(e) {
    e.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    setError("");
    setToken("");
    try {
      const resp = await api("/api/v1/devices", { method: "POST", body: { name } });
      setToken(resp.device_token);
      setName("");
      await load();
      setOpen(false);
      navigate(`/devices/${resp.device.id}`, { state: { deviceToken: resp.device_token } });
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Devices"
        subtitle={`${filtered.length} of ${devices.length} entities`}
        actions={
          <Button variant="primary" icon="add" onClick={() => setOpen(true)}>
            Add device
          </Button>
        }
      />

      <Panel>
        <div className="toolbar">
          <div className="toolbar-left">
            <SearchBox value={q} onChange={setQ} placeholder="Search name or id…" />
            <div className="filter-chips">
              {["all", "active", "inactive"].map((s) => (
                <button
                  key={s}
                  type="button"
                  className={`chip ${statusFilter === s ? "active" : ""}`}
                  onClick={() => setStatusFilter(s)}
                >
                  {s}
                </button>
              ))}
            </div>
          </div>
        </div>
        {error && <p className="err">{error}</p>}
        {token && (
          <div className="token-box">
            Device token (save once): <strong>{token}</strong>
          </div>
        )}
        <Table
          columns={[
            { key: "name", label: "Name", render: (d) => <strong>{d.name}</strong> },
            {
              key: "id",
              label: "Device ID",
              render: (d) => <span className="mono muted">{d.id}</span>,
            },
            {
              key: "tenant_id",
              label: "Tenant",
              render: (d) => <span className="mono muted">{d.tenant_id}</span>,
            },
            {
              key: "status",
              label: "Status",
              render: (d) => <StatusBadge status={d.status} />,
            },
            {
              key: "last_seen",
              label: "Last activity time",
              render: (d) => (
                <span className="muted">
                  {d.last_seen ? new Date(d.last_seen).toLocaleString() : "—"}
                </span>
              ),
            },
          ]}
          rows={filtered}
          rowKey={(d) => d.id}
          onRowClick={(d) => navigate(`/devices/${d.id}`)}
          empty={<Empty icon="devices_other" title="No devices found" hint="Try another filter or add a device" />}
        />
      </Panel>

      <Dialog
        open={open}
        title="Add device"
        onClose={() => setOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy || !name.trim()} onClick={createDevice}>
              {busy ? "Creating…" : "Create"}
            </Button>
          </>
        }
      >
        <form className="stack" onSubmit={createDevice}>
          <Field label="Device name">
            <input
              className="tb-input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="esp32-lab"
              autoFocus
              required
            />
          </Field>
          <p className="muted" style={{ margin: 0 }}>
            A one-time device token will be shown after creation — store it for MQTT auth.
          </p>
          {error && <p className="err">{error}</p>}
        </form>
      </Dialog>
    </>
  );
}
