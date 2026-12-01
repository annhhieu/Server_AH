#!/usr/bin/env bash
# Print MQTT endpoints devices can use from other networks.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

LAN_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src"){print $(i+1); exit}}' || true)"
TS_IP="$(tailscale ip -4 2>/dev/null || true)"
PUB_IP="$(curl -4 -fsS --max-time 3 ifconfig.me 2>/dev/null || true)"

echo "Server_AH MQTT endpoints"
echo "========================"
echo "LAN (same Wi-Fi / Ethernet):"
echo "  tcp:// ${LAN_IP:-<unknown>}:1883"
echo "  ssl:// ${LAN_IP:-<unknown>}:8883"
echo
if [[ -n "${TS_IP:-}" ]]; then
  echo "Tailscale (recommended for khác mạng — không mở router):"
  echo "  tcp:// ${TS_IP}:1883"
  echo "  ssl:// ${TS_IP}:8883"
  echo "  → Cài Tailscale trên thiết bị / gateway rồi dùng IP trên."
  echo
fi
if [[ -n "${PUB_IP:-}" ]]; then
  echo "Public IP (cần port-forward 1883/8883 trên router → ${LAN_IP:-server}):"
  echo "  tcp:// ${PUB_IP}:1883"
  echo "  ssl:// ${PUB_IP}:8883"
  echo
fi
echo "Device credentials:"
echo "  username = <device_id>"
echo "  password = <device_token>   (hiện 1 lần khi Add device)"
echo "Topics:"
echo "  pub  ah/v1/<device_id>/telemetry"
echo "  pub  ah/v1/<device_id>/shadow/reported"
echo "  sub  ah/v1/<device_id>/commands|shadow/desired|ota"
echo
echo "Docs: $ROOT/docs/remote-devices.md"
