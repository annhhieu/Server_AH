# Server_AH

```text
   ███████╗███████╗██████╗ ██╗   ██╗███████╗██████╗      █████╗ ██╗  ██╗
   ██╔════╝██╔════╝██╔══██╗██║   ██║██╔════╝██╔══██╗    ██╔══██╗██║  ██║
   ███████╗█████╗  ██████╔╝██║   ██║█████╗  ██████╔╝    ███████║███████║
   ╚════██║██╔══╝  ██╔══██╗╚██╗ ██╔╝██╔══╝  ██╔══██╗    ██╔══██║██╔══██║
   ███████║███████╗██║  ██║ ╚████╔╝ ███████╗██║  ██║    ██║  ██║██║  ██║
   ╚══════╝╚══════╝╚═╝  ╚═╝  ╚═══╝  ╚══════╝╚═╝  ╚═╝    ╚═╝  ╚═╝╚═╝  ╚═╝
```

### Self-hosted IoT control plane — MQTT · HTTP · Rules · Alarms · OTA · Dashboards

[![Version](https://img.shields.io/badge/version-0.2.1-0d8f7c?style=for-the-badge)](VERSION)
[![License](https://img.shields.io/badge/license-MIT-1a2336?style=for-the-badge)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust-Axum-dea584?style=for-the-badge&logo=rust)](backend/)
[![UI](https://img.shields.io/badge/Console-React-61dafb?style=for-the-badge&logo=react)](console/)
[![TLS](https://img.shields.io/badge/TLS-1.3-c53d3d?style=for-the-badge)](docs/security.md)
[![Author](https://img.shields.io/badge/by-AnnhHieu-0a6f61?style=for-the-badge&logo=github)](https://github.com/annhhieu)

> **Bạn sở hữu thiết bị. Bạn sở hữu dữ liệu. Bạn sở hữu server.**  
> Không cloud thuê tháng — stack IoT chạy trên máy thật của bạn: LAN / Tailscale / MQTT TLS.

**Author:** [AnnhHieu](https://github.com/annhhieu) · Embedded Programming Engineer · HBQ Technology  
**Release:** [`v0.2.1`](CHANGELOG.md) · tag `v0.2.1`

---

## Why Server_AH?

ThingsBoard-class capabilities, built lean for a **personal / lab / building** operator:

| Capability | Status |
|------------|--------|
| Device registry + one-shot tokens | ✅ |
| MQTT auth/ACL per `device_id` | ✅ |
| HTTP device transport (TB-style) | ✅ |
| Telemetry · shadow · RPC · OTA | ✅ |
| Device **profiles** + **attributes** (client/shared/server) | ✅ |
| Rules scoped to device · alarm severity · auto-clear | ✅ |
| HTTPS console (TLS 1.3) + audit log | ✅ |
| Argon2id passwords · session revoke on restart | ✅ |
| Retention ladder raw → 1m → 1h/1d · budget **300GB** | ✅ |
| Live project dashboards (campus map · motel rooms) | ✅ |

```text
  Devices ──MQTT/HTTP──► ah-ingest ──► SQLite (hot→warm→cold)
                 │                         ▲
                 │                         │
              RMQTT                     ah-api ◄── console (React)
                 │                         │
                 └──────── commands ───────┘
                              ▲
                         ah-gateway :4433 TLS1.3
```

---

## Architecture

| Binary | Role | Default bind |
|--------|------|--------------|
| **ah-gateway** | Public edge — HTTPS UI + API proxy, CSP / HSTS | `0.0.0.0:4433` |
| **ah-api** | REST control plane, sessions, dashboards, compaction | `127.0.0.1:8090` |
| **ah-ingest** | MQTT auth-http + ACL + telemetry bus | `127.0.0.1:8081` |
| **RMQTT** | Broker TCP `1883` · TLS `8883` | loopback / LAN |
| **console** | Operator UI — devices, profiles, rules, alarms, boards | served by gateway |

**External fleets** (not compiled into the server — talk over API + MQTT only):

| Fleet | What it proves |
|-------|----------------|
| [`examples/AH_VirtualFleet`](examples/AH_VirtualFleet) | 10 campus sensors — live map + KPI boards |
| [`examples/AH_MotelFleet`](examples/AH_MotelFleet) | 10 rooms — AC power + water + shadow desired control |

---

## Topics & transports

```text
ah/v1/{device_id}/telemetry
ah/v1/{device_id}/shadow/reported
ah/v1/{device_id}/shadow/desired
ah/v1/{device_id}/commands
ah/v1/{device_id}/ota
```

HTTP (device token):

```http
POST /api/v1/http/{device_id}/telemetry
POST /api/v1/http/{device_id}/attributes
X-Device-Token: <token shown once at create>
```

---

## Quick start

```bash
git clone https://github.com/annhhieu/Server_AH.git
cd Server_AH

./scripts/gen-certs.sh
./scripts/trust-ca.sh          # trust lab CA on this machine
./scripts/dev-up.sh            # build release + start stack
```

Open **`https://127.0.0.1:4433`** (or your LAN IP on `:4433`).

| | Lab default — **change before exposing** |
|--|--|
| User | `admin` |
| Password | `stm21f103C8T6` |

```bash
# Health
curl -sk https://127.0.0.1:4433/health

# MQTT endpoints helper
./scripts/mqtt-endpoints.sh
```

Remote devices → [`docs/remote-devices.md`](docs/remote-devices.md)  
Storage / HDD budget → [`docs/storage.md`](docs/storage.md)  
Security model → [`docs/security.md`](docs/security.md)

---

## Storage ladder (production-minded)

| Tier | Keep | Purpose |
|------|------|---------|
| **Hot** raw samples | 48h | realtime charts |
| **Warm** 1-minute averages | 90 days | recent history |
| **Cold** 1h / 1d averages | ≤ 730 days (~2y) | long archive |

Soft disk budget: **`STORAGE_BUDGET_GB=300`** — see `conf/storage.env.example`.  
Designed to sit on a dedicated data volume (NVMe OS + HDD data is fine).

---

## Operator console (v0.2)

- **Home** — fleet KPIs + first-run onboarding  
- **Devices** — presence (online/offline), profiles, one-shot tokens  
- **Profiles** — transport defaults for device classes  
- **Device detail** — attributes · telemetry · shadow · RPC · OTA · enable/disable · rotate token  
- **Rules / Alarms** — thresholds, severity, scoped rules, auto-clear  
- **Dashboards** — 24-col widget grid (value cards, attributes, timeseries, campus/motel boards)  
- **Users** — provisioning gate + audit trail  

---

## Security posture

- API & ingest bind **loopback** — only gateway faces the network  
- MQTT: `allow_anonymous=false` + HTTP auth/ACL  
- Passwords: **Argon2id** (legacy hashes upgrade on login)  
- Restart → `boot_id` rotates → all API sessions die  
- New users require `X-Server-Security-Key` (local file, never committed)  
- Gateway: TLS 1.3, HSTS, CSP, frame denial  

---

## Repo map

```text
Server_AH/
├── backend/       Rust workspace — ah-api · ah-ingest · ah-gateway · ah-sim
├── console/       React + Vite operator UI
├── migrations/    SQLite schema + retention rollups
├── scripts/       dev-up · certs · broker · eval-loop · HDD helpers
├── docs/          architecture · security · storage · remote · dashboards
├── conf/          rmqtt + storage.env.example
└── examples/      VirtualFleet · MotelFleet (external simulators)
```

---

## Versioning

| File / signal | Meaning |
|---------------|---------|
| [`VERSION`](VERSION) | Canonical release number |
| [`CHANGELOG.md`](CHANGELOG.md) | Human history |
| `backend` workspace version | Returned by `/health` |
| `console/package.json` | Shown on login + sidebar |
| Git tag `vX.Y.Z` | Immutable checkout / GitHub Release |

```bash
curl -sk https://127.0.0.1:4433/health   # → "version": "0.2.1"
```

---

## Author

Built and run by **AnnhHieu** on real iron — campus fleet + motel rooms + HDD-backed telemetry, not a toy README demo.

- GitHub: [github.com/annhhieu](https://github.com/annhhieu)  
- Issues / PRs / forks welcome if you self-host this stack.

---

## License

**MIT** © AnnhHieu (`annhhieu`) — see [`LICENSE`](LICENSE).
