import { useState } from "react";
import { NavLink, Outlet, useNavigate } from "react-router-dom";
import Icon from "../components/Icon";
import { clearSession } from "../api";

const groups = [
  {
    label: null,
    items: [
      { to: "/", label: "Home", icon: "home", end: true },
      { to: "/dashboards", label: "Dashboards", icon: "dashboard" },
    ],
  },
  {
    label: "Entities",
    items: [
      { to: "/devices", label: "Devices", icon: "devices_other" },
      { to: "/profiles", label: "Profiles", icon: "category" },
    ],
  },
  {
    label: "Monitoring",
    items: [{ to: "/alarms", label: "Alarms", icon: "notifications_active" }],
  },
  {
    label: "Automation",
    items: [{ to: "/rules", label: "Rule chains", icon: "account_tree" }],
  },
  {
    label: "Fleet",
    items: [{ to: "/ota", label: "OTA / Firmware", icon: "system_update_alt" }],
  },
  {
    label: "Admin",
    items: [{ to: "/users", label: "Users", icon: "manage_accounts" }],
  },
];

export default function Shell({ title }) {
  const navigate = useNavigate();
  const [collapsed, setCollapsed] = useState(false);

  function logout() {
    clearSession();
    navigate("/login");
  }

  return (
    <div className={`shell ${collapsed ? "collapsed" : ""}`}>
      <aside className="sidebar">
        <div className="sidebar-brand">
          <img className="brand-mark-img" src="/brand/alpha-hydra-icon.jpg" alt="" />
          <div className="brand-text">
            <strong>
              <span className="side-alpha">ALPHA</span>{" "}
              <span className="side-hydra">HYDRA</span>
            </strong>
            <span>One core · v{typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "0.2.1"}</span>
          </div>
        </div>
        <div className="nav-scroll">
          {groups.map((g, gi) => (
            <div className="nav-group" key={g.label || `g${gi}`}>
              {g.label && <div className="nav-group-label">{g.label}</div>}
              <nav className="nav">
                {g.items.map((item) => (
                  <NavLink
                    key={item.to}
                    to={item.to}
                    end={item.end}
                    title={item.label}
                    className={({ isActive }) => (isActive ? "active" : "")}
                  >
                    <Icon name={item.icon} size={22} />
                    <span className="nav-label">{item.label}</span>
                  </NavLink>
                ))}
              </nav>
            </div>
          ))}
        </div>
        <div className="sidebar-foot">
          <button
            type="button"
            className="tb-icon-btn"
            onClick={() => setCollapsed((v) => !v)}
            title={collapsed ? "Expand menu" : "Collapse menu"}
          >
            <Icon name={collapsed ? "keyboard_double_arrow_right" : "keyboard_double_arrow_left"} />
          </button>
        </div>
      </aside>

      <div className="main">
        <header className="topbar">
          <div className="topbar-left">
            <div className="topbar-title">{title}</div>
          </div>
          <div className="topbar-right">
            <button type="button" className="tb-icon-btn" title="Devices" onClick={() => navigate("/devices")}>
              <Icon name="search" />
            </button>
            <div className="user-chip" title="Signed in as admin">
              <div className="user-avatar">A</div>
              <span>admin</span>
            </div>
            <button type="button" className="tb-icon-btn" title="Logout" onClick={logout}>
              <Icon name="logout" />
            </button>
          </div>
        </header>
        <div className="content">
          <Outlet />
        </div>
      </div>
    </div>
  );
}
