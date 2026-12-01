#!/usr/bin/env python3
"""Realtime AC + water room gateways with shadow-desired control. External to Server_AH."""
from __future__ import annotations

import json
import math
import random
import signal
import sys
import threading
import time
import uuid
from datetime import datetime, timezone

import paho.mqtt.client as mqtt

from lib_config import RUNTIME, load_env

STOP = threading.Event()


def utc_now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def as_bool(v, default=False) -> bool:
    if isinstance(v, bool):
        return v
    if isinstance(v, (int, float)):
        return v != 0
    if isinstance(v, str):
        return v.strip().lower() in ("1", "true", "on", "yes")
    return default


class RoomState:
    def __init__(self, room: dict):
        self.room = room
        occupied = bool(room.get("occupied", True))
        # default: AC on if occupied, water valve open
        self.ac_relay = occupied
        self.water_valve = True
        self.energy_kwh = random.uniform(180, 420)
        self.water_m3 = float(room.get("water_base_m3", 40))
        self.room_temp = 27.0 if not self.ac_relay else 25.0
        self.phase = random.random() * math.tau
        self.rated_w = float(room.get("ac_rated_w", 1000))

    def apply_desired(self, desired: dict) -> None:
        if "ac_relay" in desired:
            self.ac_relay = as_bool(desired["ac_relay"], self.ac_relay)
        if "water_valve" in desired:
            self.water_valve = as_bool(desired["water_valve"], self.water_valve)
        # aliases
        if "ac_on" in desired:
            self.ac_relay = as_bool(desired["ac_on"], self.ac_relay)
        if "water_on" in desired:
            self.water_valve = as_bool(desired["water_on"], self.water_valve)

    def sample(self, dt_s: float) -> list[dict]:
        self.phase += 0.05
        occupied = bool(self.room.get("occupied", True))

        if self.ac_relay:
            load = 0.55 + 0.35 * (0.5 + 0.5 * math.sin(self.phase))
            if not occupied:
                load *= 0.35
            power_w = self.rated_w * load + random.uniform(-40, 40)
            power_w = max(80.0, power_w)
            voltage = 220 + random.uniform(-4, 4)
            current = power_w / max(voltage, 1)
            self.energy_kwh += (power_w / 1000.0) * (dt_s / 3600.0)
            self.room_temp += random.uniform(-0.15, 0.05)
            self.room_temp = max(22.0, min(27.5, self.room_temp))
        else:
            power_w = random.uniform(0, 8)  # standby meter
            voltage = 220 + random.uniform(-2, 2)
            current = power_w / max(voltage, 1)
            self.room_temp += random.uniform(0.02, 0.12)
            self.room_temp = min(34.0, self.room_temp)

        if self.water_valve and occupied and random.random() < 0.35:
            flow = random.uniform(1.5, 12.0)
        elif self.water_valve and random.random() < 0.08:
            flow = random.uniform(0.2, 2.0)
        else:
            flow = 0.0
        self.water_m3 += (flow / 1000.0) * (dt_s / 60.0)  # L/min → m³

        return [
            {"key": "ac_relay", "value": 1.0 if self.ac_relay else 0.0, "metadata": {"unit": "bool"}},
            {"key": "ac_power_w", "value": round(power_w, 1), "metadata": {"unit": "W"}},
            {"key": "ac_voltage", "value": round(voltage, 1), "metadata": {"unit": "V"}},
            {"key": "ac_current", "value": round(current, 2), "metadata": {"unit": "A"}},
            {"key": "ac_energy_kwh", "value": round(self.energy_kwh, 3), "metadata": {"unit": "kWh"}},
            {"key": "water_valve", "value": 1.0 if self.water_valve else 0.0, "metadata": {"unit": "bool"}},
            {"key": "water_flow_lpm", "value": round(flow, 2), "metadata": {"unit": "L/min"}},
            {"key": "water_m3", "value": round(self.water_m3, 3), "metadata": {"unit": "m3"}},
            {"key": "room_temp", "value": round(self.room_temp, 1), "metadata": {"unit": "C"}},
            {"key": "occupied", "value": 1.0 if occupied else 0.0, "metadata": {"unit": "bool"}},
        ]


def room_loop(dev: dict, host: str, port: int, interval_ms: int) -> None:
    device_id = dev["device_id"]
    token = dev["device_token"]
    interval = max(0.4, interval_ms / 1000.0)
    state = RoomState(dev)
    lock = threading.Lock()

    client = mqtt.Client(
        mqtt.CallbackAPIVersion.VERSION2,
        client_id=device_id,
        protocol=mqtt.MQTTv311,
    )
    client.username_pw_set(device_id, token)

    def publish_reported(c):
        with lock:
            reported = {
                "event_id": str(uuid.uuid4()),
                "reported": {
                    "fleet": "AH_MotelFleet",
                    "site": "nha_tro",
                    "floor": dev.get("floor"),
                    "room_no": dev.get("room_no"),
                    "tenant_label": dev.get("tenant_label"),
                    "ac_relay": state.ac_relay,
                    "water_valve": state.water_valve,
                    "fw": "motel-sim-1.0",
                },
            }
        c.publish(f"ah/v1/{device_id}/shadow/reported", json.dumps(reported), qos=1)

    def on_connect(c, _u, _f, reason, _p=None):
        code = int(reason) if not hasattr(reason, "is_failure") else (0 if not reason.is_failure else 1)
        if code != 0:
            print(f"[fail] {dev['name']} connect {reason}", file=sys.stderr)
            return
        print(f"[up]   {dev['name']} ({device_id})")
        c.subscribe(f"ah/v1/{device_id}/shadow/desired", qos=1)
        c.subscribe(f"ah/v1/{device_id}/commands", qos=1)
        publish_reported(c)

    def on_message(_c, _u, msg):
        try:
            payload = json.loads(msg.payload.decode("utf-8"))
        except Exception:
            return
        topic = msg.topic
        with lock:
            if topic.endswith("/shadow/desired"):
                desired = payload.get("desired", payload)
                if isinstance(desired, dict):
                    state.apply_desired(desired)
                    print(f"[ctrl] {dev['name']} desired → ac={state.ac_relay} water={state.water_valve}")
            elif topic.endswith("/commands"):
                cmd = str(payload.get("command") or "").lower()
                params = payload.get("params") or {}
                if cmd in ("ac_on", "ac_off"):
                    state.ac_relay = cmd == "ac_on"
                elif cmd in ("water_on", "water_off"):
                    state.water_valve = cmd == "water_on"
                elif cmd == "set_relays":
                    state.apply_desired(params)
                print(f"[cmd]  {dev['name']} {cmd} → ac={state.ac_relay} water={state.water_valve}")
        publish_reported(client)

    client.on_connect = on_connect
    client.on_message = on_message
    client.connect(host, port, keepalive=45)
    client.loop_start()

    try:
        while not STOP.is_set():
            t0 = time.time()
            with lock:
                readings = state.sample(interval)
            payload = {
                "event_id": str(uuid.uuid4()),
                "ts": utc_now(),
                "readings": readings,
            }
            client.publish(f"ah/v1/{device_id}/telemetry", json.dumps(payload), qos=1)
            elapsed = time.time() - t0
            STOP.wait(max(0.05, interval - elapsed))
    finally:
        client.loop_stop()
        client.disconnect()
        print(f"[down] {dev['name']}")


def main() -> int:
    env = load_env()
    cred_path = RUNTIME / "credentials.json"
    if not cred_path.exists():
        print("run provision.py first", file=sys.stderr)
        return 1
    cred = json.loads(cred_path.read_text())
    devices = cred.get("devices") or []
    if not devices:
        print("no devices", file=sys.stderr)
        return 1

    host = cred.get("mqtt_host") or env["MQTT_HOST"]
    port = int(cred.get("mqtt_port") or env["MQTT_PORT"])
    interval = int(env.get("INTERVAL_MS", "1200"))

    def _stop(*_a):
        STOP.set()

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)

    threads = []
    for d in devices:
        t = threading.Thread(
            target=room_loop,
            args=(d, host, port, interval),
            name=d.get("key", d["name"]),
            daemon=True,
        )
        t.start()
        threads.append(t)
        time.sleep(0.12)

    print(f"motel fleet: {len(threads)} rooms → mqtt://{host}:{port}")
    while not STOP.is_set():
        STOP.wait(1.0)
    for t in threads:
        t.join(timeout=3)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
