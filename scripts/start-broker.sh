#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUNTIME="$ROOT/runtime/rmqtt"

# Sync broker config + auth plugin from project conf/
mkdir -p "$RUNTIME/etc/plugins" "$RUNTIME/etc/certs"
cp -f "$ROOT/conf/rmqtt.toml" "$RUNTIME/etc/rmqtt.toml"
cp -f "$ROOT/conf/plugins/rmqtt-auth-http.toml" "$RUNTIME/etc/plugins/rmqtt-auth-http.toml"
cp -f "$ROOT/conf/plugins/rmqtt-acl.toml" "$RUNTIME/etc/plugins/rmqtt-acl.toml"

# Prefer mkcert TLS material for MQTT/TLS :8883 (same CA as HTTPS console)
if [[ -f "$ROOT/certs/server.crt" && -f "$ROOT/certs/server.key" ]]; then
  cp -f "$ROOT/certs/server.crt" "$RUNTIME/etc/certs/rmqtt.pem"
  cp -f "$ROOT/certs/server.key" "$RUNTIME/etc/certs/rmqtt.key"
fi

cd "$RUNTIME"
chmod +x ./rmqttd
exec ./rmqttd -f etc/rmqtt.toml
