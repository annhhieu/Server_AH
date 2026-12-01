#!/usr/bin/env python3
"""Create Campus Live project dashboard on Server_AH (API only; no server code changes)."""
from __future__ import annotations

import json
import sys

from lib_config import RUNTIME, api_session, load_env


def build_configuration(cred: dict) -> dict:
    devices = cred["devices"]
    project = cred.get("project") or {}
    overview = project.get("overview_image") or "/sites/campus/overview.jpg"

    zones = []
    for d in devices:
        zones.append(
            {
                "deviceName": d["name"],
                "deviceId": d["device_id"],
                "zone": d.get("zone"),
                "title": d.get("zone_label") or d["name"],
                "image": d.get("image"),
                "x": (d.get("map") or {}).get("x", 50),
                "y": (d.get("map") or {}).get("y", 50),
                "keys": [s["key"] for s in d.get("sensors", [])][:4],
            }
        )

    # pin a few timeseries to interesting devices
    by_key = {d["key"]: d for d in devices}

    return {
        "columns": 24,
        "margin": 10,
        "backgroundColor": "transparent",
        "widgets": [
            {
                "id": "w_site_map",
                "type": "site_map",
                "title": "Bản đồ khuôn viên",
                "icon": "map",
                "col": 0,
                "row": 0,
                "sizeX": 14,
                "sizeY": 12,
                "config": {
                    "image": overview,
                    "caption": project.get("description")
                    or "Vị trí lắp đặt thiết bị trên campus",
                    "zones": zones,
                },
            },
            {
                "id": "w_fleet_live",
                "type": "fleet_live",
                "title": "Live sensors",
                "icon": "sensors",
                "col": 14,
                "row": 0,
                "sizeX": 10,
                "sizeY": 12,
                "config": {
                    "deviceNames": [d["name"] for d in devices],
                    "pollMs": 2000,
                },
            },
            {
                "id": "w_zones",
                "type": "zone_gallery",
                "title": "Môi trường lắp đặt",
                "icon": "photo_camera",
                "col": 0,
                "row": 12,
                "sizeX": 24,
                "sizeY": 10,
                "config": {"zones": zones, "pollMs": 2500},
            },
            {
                "id": "w_ts_server",
                "type": "timeseries",
                "title": "Server room — temperature / rack power",
                "icon": "show_chart",
                "col": 0,
                "row": 22,
                "sizeX": 12,
                "sizeY": 7,
                "config": {
                    "deviceId": by_key.get("vf03", devices[0])["device_id"],
                    "limit": 80,
                },
            },
            {
                "id": "w_ts_energy",
                "type": "timeseries",
                "title": "Main energy — power / current",
                "icon": "bolt",
                "col": 12,
                "row": 22,
                "sizeX": 12,
                "sizeY": 7,
                "config": {
                    "deviceId": by_key.get("vf07", devices[0])["device_id"],
                    "limit": 80,
                },
            },
            {
                "id": "w_alarms",
                "type": "alarm_table",
                "title": "Open alarms",
                "icon": "notification_important",
                "col": 0,
                "row": 29,
                "sizeX": 24,
                "sizeY": 6,
                "config": {"status": "open", "limit": 8},
            },
        ],
    }


def main() -> int:
    env = load_env()
    cred_path = RUNTIME / "credentials.json"
    if not cred_path.exists():
        print("run provision.py first", file=sys.stderr)
        return 1
    cred = json.loads(cred_path.read_text())
    if len(cred.get("devices") or []) < 1:
        print("no devices", file=sys.stderr)
        return 1

    s = api_session(env)
    base = env["API_BASE"].rstrip("/")
    login = s.post(
        f"{base}/api/v1/auth/login",
        json={"email": env["ADMIN_USER"], "password": env["ADMIN_PASSWORD"]},
        timeout=20,
    )
    login.raise_for_status()
    headers = {"Authorization": f"Bearer {login.json()['api_key']}"}

    title = (cred.get("project") or {}).get("title") or "AH Campus Live"
    description = (cred.get("project") or {}).get("description") or ""
    configuration = build_configuration(cred)

    # replace existing dashboard with same title if present
    listed = s.get(f"{base}/api/v1/dashboards", headers=headers, timeout=20)
    listed.raise_for_status()
    existing = next((d for d in listed.json() if d.get("title") == title), None)

    body = {
        "title": title,
        "description": description,
        "configuration": configuration,
    }

    if existing:
        resp = s.put(
            f"{base}/api/v1/dashboards/{existing['id']}",
            headers=headers,
            json=body,
            timeout=20,
        )
        action = "updated"
    else:
        resp = s.post(
            f"{base}/api/v1/dashboards",
            headers=headers,
            json=body,
            timeout=20,
        )
        action = "created"

    if resp.status_code >= 400:
        print(action, "failed:", resp.status_code, resp.text, file=sys.stderr)
        return 1

    dash = resp.json()
    dash_id = dash["id"]
    (RUNTIME / "dashboard.json").write_text(
        json.dumps({"id": dash_id, "title": title, "url": f"{base}/dashboards/{dash_id}"}, indent=2)
        + "\n"
    )
    print(f"{action} dashboard {dash_id}")
    print(f"open: {base}/dashboards/{dash_id}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
