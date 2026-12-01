#!/usr/bin/env bash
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
fi

echo "== provision 10 rooms =="
python provision.py
echo "== setup dashboard =="
python setup_dashboard.py
echo "== start motel fleet =="
export PYTHONUNBUFFERED=1
python fleet.py
