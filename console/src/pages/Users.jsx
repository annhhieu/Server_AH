import { useEffect, useState } from "react";
import { api, getKey } from "../api";
import { Button, Empty, Field, PageHeader, Panel, Table } from "../components/ui";
import Icon from "../components/Icon";

export default function Users() {
  const [securityKey, setSecurityKey] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [role, setRole] = useState("operator");
  const [msg, setMsg] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [audit, setAudit] = useState([]);
  const [auditErr, setAuditErr] = useState("");

  useEffect(() => {
    api("/api/v1/audit?limit=12")
      .then(setAudit)
      .catch((e) => setAuditErr(e.message));
  }, []);

  async function createUser(e) {
    e.preventDefault();
    setBusy(true);
    setError("");
    setMsg("");
    try {
      const res = await fetch("/api/v1/users", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${getKey()}`,
          "Content-Type": "application/json",
          "X-Server-Security-Key": securityKey,
        },
        body: JSON.stringify({
          email,
          password,
          display_name: displayName || email,
          role,
        }),
      });
      const text = await res.text();
      let data;
      try {
        data = text ? JSON.parse(text) : null;
      } catch {
        data = text;
      }
      if (!res.ok) throw new Error(typeof data === "string" ? data : JSON.stringify(data));
      setMsg(`Created user ${data.email} (${data.id})`);
      setEmail("");
      setPassword("");
      setDisplayName("");
      api("/api/v1/audit?limit=12")
        .then(setAudit)
        .catch(() => {});
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Users"
        subtitle="Provision tenant users — requires server security key"
      />

      <div className="split-2">
        <Panel title="Provision user">
          <div className="callout callout-shield">
            <Icon name="shield" size={22} />
            <div>
              <strong>Server security key required</strong>
              <p className="muted" style={{ margin: "6px 0 0" }}>
                Send <code className="mono">X-Server-Security-Key</code> (from{" "}
                <code className="mono">data/server_security_key.txt</code>). A bearer session alone is not
                enough to create users.
              </p>
            </div>
          </div>

          <form className="stack padded-form" onSubmit={createUser}>
            <Field label="Server security key">
              <input
                className="tb-input"
                type="password"
                required
                value={securityKey}
                onChange={(e) => setSecurityKey(e.target.value)}
                placeholder="ssk_…"
              />
            </Field>
            <Field label="Username / email">
              <input
                className="tb-input"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
              />
            </Field>
            <Field label="Display name">
              <input
                className="tb-input"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
              />
            </Field>
            <Field label="Password (≥10 chars)">
              <input
                className="tb-input"
                type="password"
                required
                minLength={10}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </Field>
            <Field label="Role">
              <select className="tb-select" value={role} onChange={(e) => setRole(e.target.value)}>
                <option value="viewer">viewer</option>
                <option value="operator">operator</option>
                <option value="admin">admin</option>
              </select>
            </Field>
            <div>
              <Button type="submit" variant="primary" icon="person_add" disabled={busy}>
                {busy ? "Creating…" : "Create user"}
              </Button>
            </div>
            {msg && <p className="ok-msg">{msg}</p>}
            {error && <p className="err">{error}</p>}
          </form>
        </Panel>

        <Panel title="Recent audit (admin)">
          <p className="muted padded-form" style={{ margin: 0, paddingBottom: 0 }}>
            Provision and device actions are logged to <code className="mono">/api/v1/audit</code>.
          </p>
          {auditErr && (
            <p className="muted padded-form" style={{ margin: 0 }}>
              {auditErr.includes("403") || auditErr.toLowerCase().includes("forbidden")
                ? "Sign in as admin to view audit entries."
                : auditErr}
            </p>
          )}
          <Table
            columns={[
              {
                key: "created_at",
                label: "Time",
                render: (r) => (
                  <span className="muted">
                    {r.created_at ? new Date(r.created_at).toLocaleString() : "—"}
                  </span>
                ),
              },
              { key: "actor", label: "Actor" },
              { key: "action", label: "Action", render: (r) => <span className="mono">{r.action}</span> },
              {
                key: "target",
                label: "Target",
                render: (r) => <span className="mono muted">{r.target || "—"}</span>,
              },
            ]}
            rows={audit}
            rowKey={(r) => r.id}
            empty={
              <Empty icon="history" title="No audit rows" hint="Actions appear here after admin operations" />
            }
          />
        </Panel>
      </div>
    </>
  );
}