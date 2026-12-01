import { useEffect, useState } from "react";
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

export default function Profiles() {
  const [profiles, setProfiles] = useState([]);
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [transport, setTransport] = useState("mqtt");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    setProfiles(await api("/api/v1/device-profiles"));
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
  }, []);

  async function create(e) {
    e?.preventDefault?.();
    if (!name.trim()) return;
    setBusy(true);
    setError("");
    try {
      await api("/api/v1/device-profiles", {
        method: "POST",
        body: {
          name: name.trim(),
          description: description.trim() || null,
          transport,
        },
      });
      setName("");
      setDescription("");
      setOpen(false);
      await load();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  async function remove(id) {
    if (!window.confirm("Delete this profile? Devices keep running but lose the profile link.")) return;
    setError("");
    try {
      await api(`/api/v1/device-profiles/${id}`, { method: "DELETE" });
      await load();
    } catch (err) {
      setError(err.message);
    }
  }

  return (
    <>
      <PageHeader
        title="Device profiles"
        subtitle="Reusable transport and defaults for new devices — ThingsBoard-style profiles"
        actions={
          <Button variant="primary" icon="category" onClick={() => setOpen(true)}>
            Create profile
          </Button>
        }
      />

      <Panel>
        {error && !open && <p className="err padded-msg">{error}</p>}
        <Table
          columns={[
            { key: "name", label: "Name", render: (p) => <strong>{p.name}</strong> },
            {
              key: "id",
              label: "Profile ID",
              render: (p) => <span className="mono muted">{p.id}</span>,
            },
            {
              key: "transport",
              label: "Transport",
              render: (p) => <span className="pill">{p.transport || "mqtt"}</span>,
            },
            {
              key: "description",
              label: "Description",
              render: (p) => (
                <span className="muted">{p.description || "—"}</span>
              ),
            },
            {
              key: "created_at",
              label: "Created",
              render: (p) => (
                <span className="muted">
                  {p.created_at ? new Date(p.created_at).toLocaleString() : "—"}
                </span>
              ),
            },
            {
              key: "actions",
              label: "Actions",
              render: (p) => (
                <Button
                  variant="danger-ghost"
                  onClick={(e) => {
                    e.stopPropagation();
                    remove(p.id);
                  }}
                >
                  Delete
                </Button>
              ),
            },
          ]}
          rows={profiles}
          rowKey={(p) => p.id}
          empty={
            <Empty
              icon="category"
              title="No profiles yet"
              hint="Create a profile, then assign it when you add devices"
            />
          }
        />
      </Panel>

      <Dialog
        open={open}
        title="Create device profile"
        onClose={() => setOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy || !name.trim()} onClick={create}>
              {busy ? "Creating…" : "Create"}
            </Button>
          </>
        }
      >
        <form className="stack" onSubmit={create}>
          <Field label="Name">
            <input
              className="tb-input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="gateway-mqtt"
              autoFocus
              required
            />
          </Field>
          <Field label="Description (optional)">
            <input
              className="tb-input"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Default MQTT fleet profile"
            />
          </Field>
          <Field label="Transport">
            <select
              className="tb-select"
              value={transport}
              onChange={(e) => setTransport(e.target.value)}
            >
              <option value="mqtt">mqtt</option>
              <option value="http">http</option>
              <option value="coap">coap</option>
            </select>
          </Field>
          {error && <p className="err">{error}</p>}
        </form>
      </Dialog>
    </>
  );
}