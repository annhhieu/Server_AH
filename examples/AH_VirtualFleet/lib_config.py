from __future__ import annotations

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent
RUNTIME = ROOT / "runtime"
PROFILES = ROOT / "profiles.yaml"


def load_env() -> dict[str, str]:
    cfg = ROOT / "config.env"
    src = cfg if cfg.exists() else ROOT / "config.example.env"
    out: dict[str, str] = {}
    for line in src.read_text().splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        out[k.strip()] = v.strip()
    # process env overrides
    for k in list(out):
        if k in os.environ:
            out[k] = os.environ[k]
    return out


def api_session(env: dict):
    import requests

    s = requests.Session()
    s.verify = env.get("API_INSECURE", "1") not in ("1", "true", "True")
    return s
