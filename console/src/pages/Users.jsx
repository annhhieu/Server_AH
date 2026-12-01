import { useState } from "react";
import { getKey } from "../api";
import { Button, Field, PageHeader, Panel } from "../components/ui";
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

      <Panel title="Provision user">
        <div
          style={{
            display: "flex",
            gap: "0.75rem",
            alignItems: "flex-start",
            padding: "0.75rem 1rem",
            background: "#eef3f8",
            borderRadius: 4,
            marginBottom: "1rem",
            border: "1px solid #d5e0ec",
          }}
        >
          <Icon name="shield" size={22} />
          <div className="muted" style={{ margin: 0, fontSize: 13 }}>
            Creating accounts requires the <strong>server security key</strong> (
            <code>X-Server-Security-Key</code> / file <code>data/server_security_key.txt</code>). A
            session alone is not enough.
          </div>
        </div>

        <form className="stack" onSubmit={createUser} style={{ maxWidth: 560 }}>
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
    </>
  );
}
