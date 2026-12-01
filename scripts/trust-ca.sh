#!/usr/bin/env bash
# Trust Server_AH local CA in Chrome/Chromium (user NSS DB) — no sudo required.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$ROOT/.tools/bin:$ROOT/.tools/nss/usr/bin:$PATH"
CA="$ROOT/certs/ca/rootCA.pem"
CERTUTIL="$ROOT/.tools/nss/usr/bin/certutil"

if [[ ! -f "$CA" ]]; then
  echo "Missing $CA — run scripts/gen-certs.sh first"
  exit 1
fi
if [[ ! -x "$CERTUTIL" ]]; then
  echo "Missing certutil at $CERTUTIL"
  exit 1
fi

mkdir -p "$HOME/.pki/nssdb"
if [[ ! -f "$HOME/.pki/nssdb/cert9.db" ]]; then
  "$CERTUTIL" -N -d sql:"$HOME/.pki/nssdb" --empty-password
fi

"$CERTUTIL" -d sql:"$HOME/.pki/nssdb" -D -n "Server_AH mkcert Root CA" 2>/dev/null || true
"$CERTUTIL" -d sql:"$HOME/.pki/nssdb" -A -t "C,," -n "Server_AH mkcert Root CA" -i "$CA"
echo "Trusted CA installed into $HOME/.pki/nssdb"
echo "IMPORTANT: fully quit Chrome/Chromium (all windows) and reopen, then visit https://127.0.0.1:4433"
"$CERTUTIL" -L -d sql:"$HOME/.pki/nssdb"
