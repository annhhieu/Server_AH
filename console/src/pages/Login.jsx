import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { api, setBootId, setKey, setTenantId } from "../api";
import { Button, Field } from "../components/ui";

export default function Login() {
  const navigate = useNavigate();
  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("");
  const [showPass, setShowPass] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function onSubmit(e) {
    e.preventDefault();
    setBusy(true);
    setError("");
    const ac = new AbortController();
    const timer = window.setTimeout(() => ac.abort(), 20000);
    try {
      const resp = await api("/api/v1/auth/login", {
        method: "POST",
        key: "",
        body: { email: username.trim(), password },
        signal: ac.signal,
      });
      setKey(resp.api_key);
      setTenantId(resp.tenant_id);
      if (resp.boot_id) setBootId(resp.boot_id);
      navigate("/");
    } catch (err) {
      if (err?.name === "AbortError" || ac.signal.aborted) {
        setError("Server busy — try again in a moment");
      } else {
        setError(err.message || "Login failed");
      }
    } finally {
      window.clearTimeout(timer);
      setBusy(false);
    }
  }

  return (
    <div className="login-page">
      <div className="login-shell">
        <form className="login-card" onSubmit={onSubmit} autoComplete="on">
          <div className="login-brand">
            <div className="login-brand-row">
              <img
                className="login-mark"
                src="/brand/alpha-hydra-icon.jpg"
                alt=""
                width={128}
                height={128}
              />
              <div className="login-brand-copy">
                <div className="login-wordmark" aria-label="Alpha Hydra">
                  <span className="wm-alpha">ALPHA</span>
                  <span className="wm-hydra">HYDRA</span>
                </div>
                <p className="login-tag">One core. Many nodes.</p>
              </div>
            </div>
          </div>

          <div className="login-form">
            <Field label="Email / Username">
              <input
                className="tb-input"
                name="username"
                autoComplete="username"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                required
                autoFocus
              />
            </Field>
            <Field label="Password">
              <div className="pass-row">
                <input
                  className="tb-input"
                  name="password"
                  type={showPass ? "text" : "password"}
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  required
                />
                <Button type="button" variant="ghost" onClick={() => setShowPass((v) => !v)}>
                  {showPass ? "Hide" : "Show"}
                </Button>
              </div>
            </Field>
            <Button type="submit" variant="primary" className="login-submit" disabled={busy}>
              {busy ? "Signing in…" : "Sign in"}
            </Button>
            {error && <p className="err">{error}</p>}
          </div>

          <p className="login-sign">AnhHieu</p>
        </form>
      </div>
      <p className="login-footer-note">
        v{typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "0.2.1"} · MQTT · RULES · OTA
      </p>
    </div>
  );
}
