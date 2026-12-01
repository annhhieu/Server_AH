#!/usr/bin/env bash
# External virtual fleet — never builds Server_AH
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

if [[ ! -d .venv ]]; then
  python3 -m venv .venv
  .venv/bin/pip install -r requirements.txt
fi
# shellcheck disable=SC1091
source .venv/bin/activate

if [[ ! -f config.env ]]; then
  cp config.example.env config.env
  echo "created config.env — edit if needed"
fi

echo "== provision devices =="
python provision.py

echo "== setup campus dashboard =="
python setup_dashboard.py

echo "== start realtime fleet (Ctrl+C to stop) =="
export PYTHONUNBUFFERED=1
python fleet.py
