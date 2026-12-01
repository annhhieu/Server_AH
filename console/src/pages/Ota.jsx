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

export default function Ota() {
  const [firmware, setFirmware] = useState([]);
  const [devices, setDevices] = useState([]);
  const [version, setVersion] = useState("");
  const [url, setUrl] = useState("https://example.local/fw.bin");
  const [deviceId, setDeviceId] = useState("");
  const [pushVersion, setPushVersion] = useState("");
  const [error, setError] = useState("");
  const [msg, setMsg] = useState("");
  const [regOpen, setRegOpen] = useState(false);
  const [busy, setBusy] = useState(false);

  async function load() {
    const [f, d] = await Promise.all([api("/api/v1/firmware"), api("/api/v1/devices")]);
    setFirmware(f);
    setDevices(d);
    if (!deviceId && d[0]) setDeviceId(d[0].id);
    if (!pushVersion && f[0]) setPushVersion(f[0].version);
  }

  useEffect(() => {
    load().catch((e) => setError(e.message));
  }, []);

  async function register(e) {
    e?.preventDefault?.();
    setBusy(true);
    setError("");
    setMsg("");
    try {
      await api("/api/v1/firmware", {
        method: "POST",
        body: { version, url, notes: "console" },
      });
      setMsg("Firmware registered");
      setVersion("");
      setRegOpen(false);
      await load();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  async function pushOta() {
    setError("");
    setMsg("");
    try {
      await api(`/api/v1/devices/${deviceId}/ota`, {
        method: "POST",
        body: { version: pushVersion },
      });
      setMsg(`OTA ${pushVersion} pushed to ${deviceId}`);
    } catch (err) {
      setError(err.message);
    }
  }

  return (
    <>
      <PageHeader
        title="OTA / Firmware"
        subtitle="Register packages and push update campaigns to devices"
        actions={
          <Button variant="primary" icon="add" onClick={() => setRegOpen(true)}>
            Register firmware
          </Button>
        }
      />

      <Panel title="Push OTA campaign">
        <div className="form-row">
          <Field label="Device">
            <select className="tb-select" value={deviceId} onChange={(e) => setDeviceId(e.target.value)}>
              {devices.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name} ({d.id})
                </option>
              ))}
            </select>
          </Field>
          <Field label="Firmware version">
            <select
              className="tb-select"
              value={pushVersion}
              onChange={(e) => setPushVersion(e.target.value)}
            >
              {firmware.map((f) => (
                <option key={f.id} value={f.version}>
                  {f.version}
                </option>
              ))}
            </select>
          </Field>
          <Button
            variant="accent"
            icon="system_update"
            onClick={pushOta}
            disabled={!deviceId || !pushVersion}
          >
            Push update
          </Button>
        </div>
        {msg && <p className="ok-msg">{msg}</p>}
        {error && <p className="err">{error}</p>}
      </Panel>

      <Panel title="Firmware registry">
        <Table
          columns={[
            { key: "version", label: "Version", render: (f) => <strong>{f.version}</strong> },
            {
              key: "url",
              label: "Download URL",
              render: (f) => <span className="mono muted">{f.url}</span>,
            },
            {
              key: "created_at",
              label: "Created time",
              render: (f) => (
                <span className="muted">{new Date(f.created_at).toLocaleString()}</span>
              ),
            },
          ]}
          rows={firmware}
          rowKey={(f) => f.id}
          empty={<Empty icon="system_update" title="No firmware packages" hint="Register a version to start OTA" />}
        />
      </Panel>

      <Dialog
        open={regOpen}
        title="Register firmware"
        onClose={() => setRegOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setRegOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy || !version.trim()} onClick={register}>
              {busy ? "Saving…" : "Register"}
            </Button>
          </>
        }
      >
        <form className="stack" onSubmit={register}>
          <Field label="Version">
            <input
              className="tb-input"
              required
              value={version}
              onChange={(e) => setVersion(e.target.value)}
              placeholder="1.2.0"
              autoFocus
            />
          </Field>
          <Field label="Download URL">
            <input className="tb-input" required value={url} onChange={(e) => setUrl(e.target.value)} />
          </Field>
          {error && <p className="err">{error}</p>}
        </form>
      </Dialog>
    </>
  );
}
