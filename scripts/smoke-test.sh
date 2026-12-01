#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
source "$HOME/.cargo/env" 2>/dev/null || true
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR_OVERRIDE:-$ROOT/backend/target}"
API="${API:-http://127.0.0.1:8090}"
KEY="${ADMIN_API_KEY:-ah_admin_dev_change_me}"
AUTH=(-H "Authorization: Bearer $KEY" -H "Content-Type: application/json")
BIN_DIR="$CARGO_TARGET_DIR/release"

echo "== health =="
curl -sf "$API/health"
echo
curl -skf "https://127.0.0.1:4433/health"
echo

echo "== tenants =="
curl -sf -H "Authorization: Bearer $KEY" "$API/api/v1/tenants"
echo

echo "== create device =="
CREATE=$(curl -sf "${AUTH[@]}" -d '{"name":"full-smoke"}' "$API/api/v1/devices")
echo "$CREATE"
DEVICE_ID=$(python3 -c "import json,sys; print(json.load(sys.stdin)['device']['id'])" <<<"$CREATE")
TOKEN=$(python3 -c "import json,sys; print(json.load(sys.stdin)['device_token'])" <<<"$CREATE")

echo "== create rule temp>0 =="
curl -sf "${AUTH[@]}" -d '{"name":"always-hot","metric":"temperature","operator":"gt","threshold":0,"severity":"warning"}' \
  "$API/api/v1/rules"
echo

FW_VER="sim-0.2.0-$(date +%s)"
echo "== register firmware $FW_VER =="
curl -sf "${AUTH[@]}" -d "{\"version\":\"$FW_VER\",\"url\":\"https://example.local/fw.bin\",\"checksum\":\"abc\"}" \
  "$API/api/v1/firmware"
echo

echo "== push OTA =="
curl -sf "${AUTH[@]}" -d "{\"version\":\"$FW_VER\"}" "$API/api/v1/devices/$DEVICE_ID/ota"
echo

echo "== run simulator 6s =="
DEVICE_ID="$DEVICE_ID" DEVICE_TOKEN="$TOKEN" MQTT_HOST=127.0.0.1 INTERVAL_MS=400 \
  timeout 6 "$BIN_DIR/ah-sim" || true
sleep 1

echo "== latest telemetry =="
curl -sf -H "Authorization: Bearer $KEY" "$API/api/v1/devices/$DEVICE_ID/telemetry/latest"
echo
echo "== alerts =="
curl -sf -H "Authorization: Bearer $KEY" "$API/api/v1/alerts?status=open"
echo
echo "== ota state =="
curl -sf -H "Authorization: Bearer $KEY" "$API/api/v1/devices/$DEVICE_ID/ota"
echo
echo "== https proxy devices =="
curl -skf -H "Authorization: Bearer $KEY" "https://127.0.0.1:4433/api/v1/devices" | head -c 200
echo
echo "FULL SMOKE OK device_id=$DEVICE_ID"
