#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
source "$HOME/.cargo/env" 2>/dev/null || true
export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
[[ -s "$NVM_DIR/nvm.sh" ]] && . "$NVM_DIR/nvm.sh"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR_OVERRIDE:-$ROOT/backend/target}"
# Prefer HDD data root when configured (max 300GB — see conf/storage.env / docs/storage.md)
if [[ -f "$ROOT/conf/storage.env" ]]; then
  # shellcheck disable=SC1091
  set -a
  source "$ROOT/conf/storage.env"
  set +a
fi
export DATABASE_URL="${DATABASE_URL:-sqlite:$ROOT/data/server_ah.db}"
export MIGRATIONS_DIR="${MIGRATIONS_DIR:-$ROOT/migrations}"
export MQTT_HOST="${MQTT_HOST:-127.0.0.1}"
export MQTT_PORT="${MQTT_PORT:-1883}"
export ADMIN_API_KEY="${ADMIN_API_KEY:-ah_admin_dev_change_me}"
export ADMIN_EMAIL="${ADMIN_EMAIL:-admin}"
export ADMIN_PASSWORD="${ADMIN_PASSWORD:-stm21f103C8T6}"
export API_LISTEN="${API_LISTEN:-127.0.0.1:8090}"
export INGEST_LISTEN="${INGEST_LISTEN:-127.0.0.1:8081}"
export GATEWAY_LISTEN="${GATEWAY_LISTEN:-0.0.0.0:4433}"
export API_UPSTREAM="${API_UPSTREAM:-http://127.0.0.1:8090}"
export TLS_CERT="${TLS_CERT:-$ROOT/certs/server.crt}"
export TLS_KEY="${TLS_KEY:-$ROOT/certs/server.key}"
export STATIC_DIR="${STATIC_DIR:-$ROOT/console/dist}"
export RUST_LOG="${RUST_LOG:-info}"
export SERVER_AH_ROOT="$ROOT"
export STORAGE_BUDGET_GB="${STORAGE_BUDGET_GB:-300}"

if [[ -n "${DATA_ROOT:-}" ]]; then
  mkdir -p "$DATA_ROOT"/{db,logs,backups,tmp}
else
  mkdir -p "$ROOT/data"
fi
mkdir -p "$ROOT/runtime/logs" "$ROOT/certs"

"$ROOT/scripts/gen-certs.sh"

echo "[dev-up] building release binaries..."
(cd "$ROOT/backend" && cargo build --release -p ah-api -p ah-ingest -p ah-sim -p ah-gateway)

echo "[dev-up] building console..."
(cd "$ROOT/console" && npm install --silent && npm run build)

"$ROOT/scripts/dev-down.sh" >/dev/null 2>&1 || true
sleep 0.3

start_bin() {
  local name="$1"
  nohup "$CARGO_TARGET_DIR/release/$name" >"$ROOT/runtime/logs/${name}.out" 2>&1 &
  echo $! >"$ROOT/runtime/logs/${name}.pid"
}

# Ingest first — RMQTT auth-http calls http://127.0.0.1:8081/mqtt/auth
echo "[dev-up] starting ah-ingest (mqtt auth)..."
start_bin ah-ingest
for i in $(seq 1 30); do
  if curl -sf "http://127.0.0.1:8081/health" >/dev/null; then
    echo "[dev-up] ingest ready"
    break
  fi
  sleep 0.3
  if [[ $i -eq 30 ]]; then
    echo "[dev-up] ingest failed"; tail -40 "$ROOT/runtime/logs/ah-ingest.out"; exit 1
  fi
done

echo "[dev-up] starting RMQTT..."
nohup "$ROOT/scripts/start-broker.sh" >"$ROOT/runtime/logs/rmqtt.out" 2>&1 &
echo $! >"$ROOT/runtime/logs/rmqtt.pid"
for i in $(seq 1 30); do
  if (echo >/dev/tcp/127.0.0.1/1883) >/dev/null 2>&1; then
    echo "[dev-up] broker ready"
    break
  fi
  sleep 0.5
  if [[ $i -eq 30 ]]; then
    echo "[dev-up] broker failed"; tail -40 "$ROOT/runtime/logs/rmqtt.out"; exit 1
  fi
done

start_bin ah-api
start_bin ah-gateway

sleep 1
curl -sf "http://127.0.0.1:8090/health" >/dev/null || { echo "api FAIL"; tail -40 "$ROOT/runtime/logs/ah-api.out"; exit 1; }
curl -sf "http://127.0.0.1:8081/health" >/dev/null || { echo "ingest FAIL"; tail -40 "$ROOT/runtime/logs/ah-ingest.out"; exit 1; }
curl -skf "https://127.0.0.1:4433/health" >/dev/null || { echo "gateway FAIL"; tail -40 "$ROOT/runtime/logs/ah-gateway.out"; exit 1; }

echo "[dev-up] OK"
echo "  API      http://127.0.0.1:8090"
echo "  Ingest   http://127.0.0.1:8081"
echo "  MQTT     tcp://0.0.0.0:1883  (auth required)"
echo "  MQTT/TLS tcp://0.0.0.0:8883"
echo "  HTTPS    https://127.0.0.1:4433"
echo "  Login: $ADMIN_EMAIL / $ADMIN_PASSWORD"
echo "  Remote devices: ./scripts/mqtt-endpoints.sh  |  docs/remote-devices.md"
