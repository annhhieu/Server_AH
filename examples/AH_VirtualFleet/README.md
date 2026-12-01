# AH_VirtualFleet

**External** realtime device simulator for Server_AH (by [AnnhHieu](https://github.com/annhhieu)).  
Not part of the server build. Runs as a separate process and only talks to the server over **HTTPS API** (provision) + **MQTT** (telemetry).

## Layout

| Path | Role |
|------|------|
| `profiles.yaml` | 10 virtual devices + sensor profiles + site zones |
| `provision.py` | Login → create devices → save `runtime/credentials.json` |
| `fleet.py` | MQTT publishers (realtime multi-sensor) |
| `setup_dashboard.py` | Create “Campus Live” project dashboard on Server_AH |
| `run.sh` | provision → dashboard → fleet |

## Requirements

```bash
pip install -r requirements.txt
```

## Configure

```bash
cp config.example.env config.env
# edit API_BASE, MQTT_HOST, ADMIN_USER, ADMIN_PASSWORD
```

## Run

```bash
./run.sh
```

Credentials are stored only under `AH_VirtualFleet/runtime/` (gitignored).
