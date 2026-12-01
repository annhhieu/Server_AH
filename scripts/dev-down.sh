#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
for name in ah-api ah-ingest ah-gateway ah-sim rmqtt console; do
  pidfile="$ROOT/runtime/logs/${name}.pid"
  if [[ -f "$pidfile" ]]; then
    pid=$(cat "$pidfile" || true)
    if [[ -n "${pid:-}" ]] && kill -0 "$pid" 2>/dev/null; then
      kill "$pid" 2>/dev/null || true
      echo "stopped $name ($pid)"
    fi
    rm -f "$pidfile"
  fi
done
pkill -f "$ROOT/runtime/rmqtt/rmqttd" 2>/dev/null || true
pkill -f "$ROOT/backend/target/release/ah-" 2>/dev/null || true
pkill -f "vite.*5173" 2>/dev/null || true
echo "stack stopped"
