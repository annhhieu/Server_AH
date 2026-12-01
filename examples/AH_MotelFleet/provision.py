#!/usr/bin/env python3
"""Provision 10 nhà-trọ room gateways on Server_AH (external)."""
from __future__ import annotations

import json
import sys

import yaml

from lib_config import PROFILES, RUNTIME, api_session, load_env


def main() -> int:
    env = load_env()
    profiles = yaml.safe_load(PROFILES.read_text())
    rooms = profiles["rooms"]
    RUNTIME.mkdir(parents=True, exist_ok=True)

    s = api_session(env)
    base = env["API_BASE"].rstrip("/")
    login = s.post(
        f"{base}/api/v1/auth/login",
        json={"email": env["ADMIN_USER"], "password": env["ADMIN_PASSWORD"]},
        timeout=20,
    )
    if login.status_code >= 400:
        print("login failed:", login.status_code, login.text, file=sys.stderr)
        return 1
    headers = {"Authorization": f"Bearer {login.json()['api_key']}"}

    existing = s.get(f"{base}/api/v1/devices", headers=headers, timeout=20)
    existing.raise_for_status()
    by_id = {d["id"]: d for d in existing.json()}

    cred_path = RUNTIME / "credentials.json"
    prev_by_name = {}
    if cred_path.exists():
        prev = json.loads(cred_path.read_text())
        prev_by_name = {x["name"]: x for x in prev.get("devices", [])}

    out = {
        "api_base": base,
        "mqtt_host": env["MQTT_HOST"],
        "mqtt_port": int(env["MQTT_PORT"]),
        "project": profiles.get("project", {}),
        "devices": [],
    }

    for r in rooms:
        name = r["name"]
        old = prev_by_name.get(name)
        if old and old.get("device_id") in by_id and old.get("device_token"):
            row = {**r, "device_id": old["device_id"], "device_token": old["device_token"], "reused": True}
            print(f"reuse  {name}  id={row['device_id']}")
            out["devices"].append(row)
            continue

        by_name = {d["name"]: d for d in existing.json()}
        if name in by_name:
            print(
                f"ERROR: '{name}' exists on server without local token. Rename or remove it.",
                file=sys.stderr,
            )
            return 1

        resp = s.post(
            f"{base}/api/v1/devices",
            headers=headers,
            json={"name": name},
            timeout=20,
        )
        if resp.status_code >= 400:
            print("create failed:", name, resp.status_code, resp.text, file=sys.stderr)
            return 1
        body = resp.json()
        row = {
            **r,
            "device_id": body["device"]["id"],
            "device_token": body["device_token"],
            "reused": False,
        }
        print(f"create {name}  id={row['device_id']}")
        out["devices"].append(row)
        # refresh existing list for next conflict check
        existing = s.get(f"{base}/api/v1/devices", headers=headers, timeout=20)
        existing.raise_for_status()

    cred_path.write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n")
    print(f"wrote {cred_path} ({len(out['devices'])} rooms)")
    return 0 if len(out["devices"]) == 10 else 2


if __name__ == "__main__":
    raise SystemExit(main())
