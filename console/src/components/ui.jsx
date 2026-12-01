import Icon from "./Icon";

export function PageHeader({ title, subtitle, actions }) {
  return (
    <div className="page-header">
      <div>
        <h1 className="page-title">{title}</h1>
        {subtitle && <p className="page-sub">{subtitle}</p>}
      </div>
      {actions && <div className="page-actions">{actions}</div>}
    </div>
  );
}

export function Panel({ title, actions, children, className = "" }) {
  return (
    <section className={`tb-panel ${className}`}>
      {(title || actions) && (
        <div className="tb-panel-head">
          {title && <h2>{title}</h2>}
          {actions && <div className="tb-panel-actions">{actions}</div>}
        </div>
      )}
      <div className="tb-panel-body">{children}</div>
    </section>
  );
}

export function StatCard({ icon, label, value, tone = "default", onClick }) {
  return (
    <button type="button" className={`stat-card tone-${tone}`} onClick={onClick} disabled={!onClick}>
      <div className="stat-card-ico">
        <Icon name={icon} size={26} />
      </div>
      <div className="stat-card-meta">
        <div className="stat-card-label">{label}</div>
        <div className="stat-card-value">{value}</div>
      </div>
    </button>
  );
}

export function Badge({ children, tone = "default" }) {
  return <span className={`tb-badge tone-${tone}`}>{children}</span>;
}

export function SeverityBadge({ severity = "warning" }) {
  const s = String(severity || "warning").toLowerCase();
  const map = {
    critical: "critical",
    major: "major",
    minor: "minor",
    warning: "warning",
    indeterminate: "indeterminate",
  };
  const tone = map[s] || "warning";
  return <Badge tone={tone}>{s.toUpperCase()}</Badge>;
}

export function StatusBadge({ status }) {
  const s = String(status || "").toLowerCase();
  if (s === "disabled" || s === "inactive") {
    return <Badge tone="idle">{status}</Badge>;
  }
  if (s === "active" || s === "ok" || s === "resolved" || s === "enabled" || s === "on") {
    return <Badge tone="ok">{status}</Badge>;
  }
  if (s === "open") return <Badge tone="major">{status}</Badge>;
  if (s === "acked" || s === "warning") return <Badge tone="warning">{status}</Badge>;
  return <Badge tone="idle">{status}</Badge>;
}

export function Button({
  children,
  variant = "primary",
  icon,
  className = "",
  type = "button",
  ...rest
}) {
  return (
    <button type={type} className={`tb-btn tb-btn-${variant} ${className}`} {...rest}>
      {icon && <Icon name={icon} size={18} />}
      {children}
    </button>
  );
}

export function Field({ label, children, className = "" }) {
  return (
    <label className={`tb-field ${className}`}>
      {label && <span className="tb-field-label">{label}</span>}
      {children}
    </label>
  );
}

export function Empty({ icon = "inbox", title, hint }) {
  return (
    <div className="tb-empty">
      <Icon name={icon} size={40} />
      <div className="tb-empty-title">{title}</div>
      {hint && <div className="tb-empty-hint">{hint}</div>}
    </div>
  );
}

export function Tabs({ tabs, value, onChange }) {
  return (
    <div className="tb-tabs" role="tablist">
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          role="tab"
          aria-selected={value === t.id}
          className={`tb-tab ${value === t.id ? "active" : ""}`}
          onClick={() => onChange(t.id)}
        >
          {t.icon && <Icon name={t.icon} size={18} />}
          {t.label}
        </button>
      ))}
    </div>
  );
}

export function Dialog({ open, title, onClose, children, footer }) {
  if (!open) return null;
  return (
    <div className="tb-dialog-backdrop" onClick={onClose}>
      <div className="tb-dialog" onClick={(e) => e.stopPropagation()} role="dialog" aria-modal>
        <div className="tb-dialog-head">
          <h3>{title}</h3>
          <button type="button" className="tb-icon-btn" onClick={onClose} aria-label="Close">
            <Icon name="close" size={20} />
          </button>
        </div>
        <div className="tb-dialog-body">{children}</div>
        {footer && <div className="tb-dialog-foot">{footer}</div>}
      </div>
    </div>
  );
}

export function SearchBox({ value, onChange, placeholder = "Search…" }) {
  return (
    <div className="tb-search">
      <Icon name="search" size={20} />
      <input value={value} onChange={(e) => onChange(e.target.value)} placeholder={placeholder} />
    </div>
  );
}

export function Table({ columns, rows, rowKey, onRowClick, empty }) {
  return (
    <div className="tb-table-wrap">
      <table className="tb-table">
        <thead>
          <tr>
            {columns.map((c) => (
              <th key={c.key} style={c.width ? { width: c.width } : undefined}>
                {c.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr
              key={rowKey(row)}
              className={onRowClick ? "clickable" : ""}
              onClick={onRowClick ? () => onRowClick(row) : undefined}
            >
              {columns.map((c) => (
                <td key={c.key}>{c.render ? c.render(row) : row[c.key]}</td>
              ))}
            </tr>
          ))}
          {!rows.length && (
            <tr>
              <td colSpan={columns.length}>{empty || <Empty title="No data" />}</td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}
