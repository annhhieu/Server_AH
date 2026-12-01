import { useEffect, useState } from "react";
import { Navigate, Route, Routes, useLocation, useNavigate } from "react-router-dom";
import Shell from "./layout/Shell";
import Login from "./pages/Login";
import Home from "./pages/Home";
import Devices from "./pages/Devices";
import DeviceDetail from "./pages/DeviceDetail";
import Alarms from "./pages/Alarms";
import Rules from "./pages/Rules";
import Ota from "./pages/Ota";
import Users from "./pages/Users";
import Dashboards from "./pages/Dashboards";
import DashboardView from "./pages/DashboardView";
import Profiles from "./pages/Profiles";
import {
  api,
  clearSession,
  getKey,
  scrubLegacyKey,
  serverRestarted,
  setBootId,
} from "./api";

function RequireAuth({ children }) {
  const loc = useLocation();
  const navigate = useNavigate();
  const [state, setState] = useState(() => {
    if (scrubLegacyKey() || !getKey()) return "anon";
    return "checking";
  });

  useEffect(() => {
    if (!getKey()) {
      setState("anon");
      return;
    }
    let cancelled = false;
    (async () => {
      try {
        if (await serverRestarted()) {
          if (!cancelled) setState("anon");
          return;
        }
        const sess = await api("/api/v1/auth/session", { skipAuthRedirect: true });
        if (sess?.boot_id) setBootId(sess.boot_id);
        if (!cancelled) setState("ok");
      } catch {
        clearSession();
        if (!cancelled) setState("anon");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (state !== "ok") return;
    let cancelled = false;
    const tick = async () => {
      try {
        if (await serverRestarted()) {
          if (!cancelled) {
            setState("anon");
            navigate("/login", { replace: true });
          }
        }
      } catch {
        /* ignore */
      }
    };
    const id = setInterval(tick, 2000);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [state, navigate]);

  if (state === "checking") {
    return (
      <div className="boot-screen">
        <div className="boot-mark">
          <img src="/brand/alpha-hydra-icon.jpg" alt="" />
        </div>
        <p>Connecting to core…</p>
      </div>
    );
  }
  if (state !== "ok") {
    return <Navigate to="/login" replace state={{ from: loc }} />;
  }
  return children;
}

const titles = {
  "/": "Home",
  "/dashboards": "Dashboards",
  "/devices": "Devices",
  "/profiles": "Device profiles",
  "/alarms": "Alarms",
  "/rules": "Rule chains",
  "/ota": "OTA / Firmware",
  "/users": "Users",
};

function titleFor(pathname) {
  if (pathname.startsWith("/devices/")) return "Device details";
  if (pathname.startsWith("/dashboards/")) return "Dashboard";
  return titles[pathname] || "Alpha Hydra";
}

function ShellWithTitle() {
  const loc = useLocation();
  return (
    <RequireAuth>
      <Shell title={titleFor(loc.pathname)} />
    </RequireAuth>
  );
}

export default function App() {
  return (
    <Routes>
      <Route path="/login" element={<Login />} />
      <Route element={<ShellWithTitle />}>
        <Route path="/" element={<Home />} />
        <Route path="/dashboards" element={<Dashboards />} />
        <Route path="/dashboards/:id" element={<DashboardView />} />
        <Route path="/devices" element={<Devices />} />
        <Route path="/profiles" element={<Profiles />} />
        <Route path="/devices/:id" element={<DeviceDetail />} />
        <Route path="/alarms" element={<Alarms />} />
        <Route path="/rules" element={<Rules />} />
        <Route path="/ota" element={<Ota />} />
        <Route path="/users" element={<Users />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}
