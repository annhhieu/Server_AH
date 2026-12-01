#!/usr/bin/env python3
"""Create/update Nhà trọ Live dashboard via Server_AH API."""
from __future__ import annotations

import json
import sys

from lib_config import RUNTIME, api_session, load_env


def build_configuration(cred: dict) -> dict:
    devices = cred["devices"]
    project = cred.get("project") or {}
    overview = project.get("overview_image") or "/sites/motel/overview.jpg"

    rooms = []
    for d in devices:
        rooms.append(
            {
                "deviceName": d["name"],
                "deviceId": d["device_id"],
                "title": d.get("tenant_label") or d["name"],
                "floor": d.get("floor"),
                "room_no": d.get("room_no"),
                "x": (d.get("map") or {}).get("x", 50),
                "y": (d.get("map") or {}).get("y", 50),
                "image": "/sites/motel/room.jpg",
            }
        )

    zones = [
        {
            "deviceName": devices[0]["name"],
            "deviceId": devices[0]["device_id"],
            "title": "Khu nhà trọ",
            "image": overview,
            "x": 50,
            "y": 50,
            "keys": ["ac_power_w", "water_m3", "room_temp"],
        },
        {
            "deviceName": devices[0]["name"],
            "deviceId": devices[0]["device_id"],
            "title": "Điều hòa AC / relay",
            "image": "/sites/motel/ac.jpg",
            "x": 30,
            "y": 40,
            "keys": ["ac_relay", "ac_power_w", "ac_energy_kwh"],
        },
        {
            "deviceName": devices[1]["name"] if len(devices) > 1 else devices[0]["name"],
            "deviceId": devices[1]["device_id"] if len(devices) > 1 else devices[0]["device_id"],
            "title": "Đồng hồ / van nước",
            "image": "/sites/motel/water.jpg",
            "x": 70,
            "y": 40,
            "keys": ["water_valve", "water_flow_lpm", "water_m3"],
        },
    ]

    return {
        "columns": 24,
        "margin": 10,
        "backgroundColor": "transparent",
        "widgets": [
            {
                "id": "w_map",
                "type": "site_map",
                "title": "Sơ đồ nhà trọ",
                "icon": "apartment",
                "col": 0,
                "row": 0,
                "sizeX": 14,
                "sizeY": 11,
                "config": {
                    "image": overview,
                    "caption": project.get("description") or "",
                    "zones": [
                        {
                            "deviceName": r["deviceName"],
                            "title": r["title"],
                            "x": r["x"],
                            "y": r["y"],
                            "keys": ["ac_power_w", "water_m3"],
                        }
                        for r in rooms
                    ],
                    "pollMs": 2000,
                },
            },
            {
                "id": "w_summary",
                "type": "motel_summary",
                "title": "Tổng quan AC / nước",
                "icon": "analytics",
                "col": 14,
                "row": 0,
                "sizeX": 10,
                "sizeY": 11,
                "config": {
                    "deviceNames": [d["name"] for d in devices],
                    "pollMs": 2000,
                },
            },
            {
                "id": "w_rooms",
                "type": "motel_rooms",
                "title": "Kiểm soát 10 phòng",
                "icon": "toggle_on",
                "col": 0,
                "row": 11,
                "sizeX": 24,
                "sizeY": 16,
                "config": {
                    "rooms": rooms,
                    "pollMs": 1800,
                },
            },
            {
                "id": "w_env",
                "type": "zone_gallery",
                "title": "Môi trường lắp đặt",
                "icon": "photo_camera",
                "col": 0,
                "row": 27,
                "sizeX": 24,
                "sizeY": 8,
                "config": {"zones": zones, "pollMs": 3000},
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

    title = (cred.get("project") or {}).get("title") or "Nhà trọ Live"
    description = (cred.get("project") or {}).get("description") or ""
    configuration = build_configuration(cred)

    listed = s.get(f"{base}/api/v1/dashboards", headers=headers, timeout=20)
    listed.raise_for_status()
    existing = next((d for d in listed.json() if d.get("title") == title), None)
    body = {"title": title, "description": description, "configuration": configuration}

    if existing:
        resp = s.put(
            f"{base}/api/v1/dashboards/{existing['id']}",
            headers=headers,
            json=body,
            timeout=30,
        )
        action = "updated"
    else:
        resp = s.post(f"{base}/api/v1/dashboards", headers=headers, json=body, timeout=30)
        action = "created"

    if resp.status_code >= 400:
        print(action, "failed:", resp.status_code, resp.text, file=sys.stderr)
        return 1

    dash = resp.json()
    (RUNTIME / "dashboard.json").write_text(
        json.dumps(
            {"id": dash["id"], "title": title, "url": f"{base}/dashboards/{dash['id']}"},
            indent=2,
            ensure_ascii=False,
        )
        + "\n"
    )
    print(f"{action} dashboard {dash['id']}")
    print(f"open: {base}/dashboards/{dash['id']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
