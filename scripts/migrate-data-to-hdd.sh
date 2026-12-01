#!/usr/bin/env bash
# Copy live SQLite DB from repo data/ → HDD DATA_ROOT (300GB budget).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck disable=SC1091
[[ -f "$ROOT/conf/storage.env" ]] && source "$ROOT/conf/storage.env"
DATA_ROOT="${DATA_ROOT:-$HOME/Server_AH_DATA}"
SRC_DB="$ROOT/data/server_ah.db"
DST_DIR="$DATA_ROOT/db"
DST_DB="$DST_DIR/server_ah.db"

if [[ ! -d "$DATA_ROOT" ]]; then
  echo "DATA_ROOT missing — run ./scripts/setup-hdd-storage.sh first"
  exit 1
fi
mkdir -p "$DST_DIR" "$DATA_ROOT/logs" "$DATA_ROOT/backups"

echo "[migrate] stopping ah-api / ah-ingest briefly..."
pkill -f "$ROOT/backend/target/release/ah-api" 2>/dev/null || true
pkill -f "$ROOT/backend/target/release/ah-ingest" 2>/dev/null || true
sleep 1

if [[ -f "$SRC_DB" ]]; then
  if command -v sqlite3 >/dev/null; then
    sqlite3 "$SRC_DB" "PRAGMA wal_checkpoint(TRUNCATE);" || true
  fi
  stamp="$(date -u +%Y%m%dT%H%M%SZ)"
  if [[ -f "$DST_DB" ]]; then
    cp -a "$DST_DB" "$DATA_ROOT/backups/server_ah.db.bak.$stamp" || true
  fi
  echo "[migrate] copy $SRC_DB → $DST_DB"
  cp -a "$SRC_DB" "$DST_DB"
  # also copy key if present
  if [[ -f "$ROOT/data/server_security_key.txt" ]]; then
    cp -a "$ROOT/data/server_security_key.txt" "$DATA_ROOT/server_security_key.txt"
  fi
  # leave a pointer in old location
  cat > "$ROOT/data/MOVED_TO_HDD.txt" <<EOF
Database moved to HDD:
  $DST_DB
Do not write here. See conf/storage.env and docs/storage.md
Budget: 300 GB max for Server_AH
EOF
else
  echo "[migrate] no source DB at $SRC_DB — empty destination OK"
fi

ls -lh "$DST_DIR"
echo "[migrate] done. Restart with: source conf/storage.env && ./scripts/dev-up.sh"
echo "  or restart ah-api/ah-ingest with DATABASE_URL=$DATABASE_URL"
