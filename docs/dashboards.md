# Dashboards (ThingsBoard-inspired)

## Mental model

ThingsBoard dashboards are **layouts of widgets** on a **column grid**, each widget bound to a **datasource** (devices, alarms, telemetry). Server_AH mirrors that without forking `ui-ngx`:

```
Dashboard
  └── configuration
        ├── columns: 24          # TB default
        ├── margin, background
        └── widgets[]
              ├── type           # entity_count | device_table | alarm_table |
              │                  # latest_telemetry | timeseries | shadow_card | markdown
              ├── title, icon
              ├── col, row       # grid origin (0-based)
              ├── sizeX, sizeY   # span in columns / row-units
              └── config         # type-specific (deviceId, entity, limit, …)
```

## Architecture samples (seeded templates)

| Key | ThingsBoard analogue | Widgets |
|-----|----------------------|---------|
| `tenant_overview` | Home / tenant board | 4× KPI cards + device table + alarm table |
| `device_monitoring` | Device telemetry dashboard | markdown + latest + timeseries + shadow |
| `alarm_desk` | Alarm widgets board | KPI by status + full alarm table |
| `blank` | Empty canvas | 24-col grid, no widgets |

Templates are seeded once per tenant (`ensure_sample_dashboards`) and can be cloned via `POST /api/v1/dashboards` with `template_key`.

## API

| Method | Path | Role |
|--------|------|------|
| GET | `/api/v1/dashboards` | viewer |
| GET | `/api/v1/dashboards/{id}` | viewer |
| POST | `/api/v1/dashboards` | admin |
| PUT | `/api/v1/dashboards/{id}` | admin |
| DELETE | `/api/v1/dashboards/{id}` | admin |
| GET | `/api/v1/dashboard-templates` | public catalog |

## Runtime data path

Widgets **do not** embed historical snapshots in the dashboard JSON. The console renderer polls existing REST APIs (`/devices`, `/alerts`, `/telemetry`, …) — same pattern as ThingsBoard widgets resolving datasources at view time.

## Roadmap (not in this MVP)

- Drag-resize editor (react-grid-layout)
- Dashboard states / aliases (TB entity aliases)
- Custom JS widgets
- Timewindow sync across charts
