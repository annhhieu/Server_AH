# Console UI — design source

## Why not fork ThingsBoard `ui-ngx`?

- Repo: [thingsboard/thingsboard](https://github.com/thingsboard/thingsboard) → `ui-ngx/`
- Stack: Angular + Material, tightly coupled to ThingsBoard REST/WS APIs
- License: LTS ≤4.2 Apache-2.0; master ≥4.4 is BUSL-1.1 (production limits)
- Porting the whole Angular app onto Server_AH APIs would be a multi-month rewrite

## What we did instead

Built a **ThingsBoard-inspired React console** that mirrors TB information architecture:

| ThingsBoard | Server_AH console |
|-------------|-------------------|
| Home | `/` overview cards |
| Devices entity table + details | `/devices`, `/devices/:id` |
| Alarms | `/alarms` |
| Rule chains | `/rules` |
| Firmware / OTA | `/ota` |
| Login | `/login` |

Visual language: navy sidebar, white content panels, entity tables, detail + telemetry charts (Recharts) — same operator workflow as TB, wired to Server_AH APIs.
