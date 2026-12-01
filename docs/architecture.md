# Server_AH Architecture

## Data path

```
Device --MQTT--> RMQTT --sub/webhook--> ah-ingest --> Store
                                         |-> rule engine -> alerts (+ webhook)
Operator --HTTPS--> ah-gateway --> ah-api --> Store / MQTT commands+OTA+desired
```

## Processes

| Process | Port | Role |
|---------|------|------|
| RMQTT | 1883 | MQTT broker |
| ah-ingest | 8081 | Ingest + rules |
| ah-api | 8090 | REST control plane |
| ah-gateway | 4433 | TLS + console + `/api` proxy |

## RBAC

Roles (ascending): `viewer` < `operator` < `admin` < `owner`.

Devices and rules are scoped by `tenant_id`. Auth via `Authorization: Bearer <api_key>` (or bootstrap admin key).

## Anti-overlap rules

- Ingest owns telemetry + reported shadow writes
- API owns desired shadow, commands, OTA targets, rule CRUD, dashboards
- Telemetry / shadow updates dedupe on `event_id`

## Dashboards

ThingsBoard-style 24-column widget boards. See [dashboards.md](./dashboards.md).
