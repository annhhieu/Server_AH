#!/usr/bin/env bash
# Issue locally-trusted HTTPS certs via mkcert (strong ECDSA under local CA).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$ROOT/.tools/bin:$PATH"
export CAROOT="$ROOT/certs/ca"
mkdir -p "$CAROOT" "$ROOT/.tools/bin"

if [[ ! -x "$ROOT/.tools/bin/mkcert" ]]; then
  curl -fsSL -o "$ROOT/.tools/bin/mkcert" \
    "https://github.com/FiloSottile/mkcert/releases/download/v1.4.4/mkcert-v1.4.4-linux-amd64"
  chmod +x "$ROOT/.tools/bin/mkcert"
fi

# Include LAN + Tailscale IPs so Chrome accepts https://<lan-ip>:4433
LAN_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src"){print $(i+1); exit}}' || true)"
TS_IP="$(tailscale ip -4 2>/dev/null || true)"

NAMES=(127.0.0.1 localhost ::1 server-ah.local "*.server-ah.local")
[[ -n "${LAN_IP:-}" ]] && NAMES+=("$LAN_IP")
[[ -n "${TS_IP:-}" ]] && NAMES+=("$TS_IP")
# Optional extras: MQTT_PUBLIC_HOST / EXTRA_CERT_HOSTS="a.com b.com"
[[ -n "${MQTT_PUBLIC_HOST:-}" ]] && NAMES+=("$MQTT_PUBLIC_HOST")
if [[ -n "${EXTRA_CERT_HOSTS:-}" ]]; then
  # shellcheck disable=SC2206
  EXTRA=( $EXTRA_CERT_HOSTS )
  NAMES+=("${EXTRA[@]}")
fi

echo "[gen-certs] SANs: ${NAMES[*]}"
mkcert -cert-file "$ROOT/certs/server.crt" -key-file "$ROOT/certs/server.key" "${NAMES[@]}"

chmod 600 "$ROOT/certs/server.key"
echo "certs ready: $ROOT/certs/server.crt"
# Always refresh user browser trust store
"$ROOT/scripts/trust-ca.sh"
