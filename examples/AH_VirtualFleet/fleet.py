#!/usr/bin/env python3
"""Realtime multi-sensor MQTT fleet — runs OUTSIDE Server_AH."""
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
from pathlib import Path

import paho.mqtt.client as mqtt

from lib_config import RUNTIME, load_env

STOP = threading.Event()


def utc_now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


class SensorState:
    def __init__(self, spec: dict):
        self.spec = spec
        self.value = float(spec.get("base", 0))
        self.counter = int(spec.get("base", 0))
        self.energy = float(spec.get("base", 0))
        self.phase = random.random() * math.tau

    def next(self) -> float:
        kind = self.spec.get("discrete")
        if kind == "door":
            # mostly closed; brief open pulses
            if random.random() < 0.04:
                self.value = 1.0
            elif random.random() < 0.35:
                self.value = 0.0
            return self.value
        if kind == "compressor" or kind == "pump":
            if random.random() < 0.03:
                self.value = 1.0 - self.value
            return self.value
        if kind == "pulse":
            # barrier open pulse
            if random.random() < 0.08:
                self.value = 1.0
            else:
                self.value = 0.0
            return self.value
        if kind == "counter":
            if random.random() < 0.12:
                self.counter += 1
            return float(self.counter)
        if kind == "energy":
            # accumulate ~ power*dt approximation
            self.energy += random.uniform(0.002, 0.012)
            return round(self.energy, 3)
        if kind == "occupancy":
            if random.random() < 0.08:
                self.counter = max(0, min(12, self.counter + random.choice([-1, 0, 1, 1])))
            return float(self.counter)
        if kind == "rare_alarm":
            if random.random() < 0.002:
                self.value = 1.0
            elif random.random() < 0.15:
                self.value = 0.0
            return self.value

        # continuous walk + jitter + gentle sine
        walk = float(self.spec.get("walk", 0.05))
        jitter = float(self.spec.get("jitter", 1.0))
        self.phase += 0.07 + random.random() * 0.05
        drift = math.sin(self.phase) * (jitter * 0.15)
        self.value += random.uniform(-walk, walk) + drift * 0.02
        self.value += random.uniform(-jitter, jitter) * 0.08
        lo = self.spec.get("min")
        hi = self.spec.get("max")
        if lo is not None:
            self.value = max(float(lo), self.value)
        if hi is not None:
            self.value = min(float(hi), self.value)
        return round(self.value, 2)


def device_loop(dev: dict, host: str, port: int, default_interval: int) -> None:
    device_id = dev["device_id"]
    token = dev["device_token"]
    interval = int(dev.get("interval_ms") or default_interval) / 1000.0
    sensors = [SensorState(s) for s in dev["sensors"]]

    client = mqtt.Client(
        mqtt.CallbackAPIVersion.VERSION2,
        client_id=device_id,
        protocol=mqtt.MQTTv311,
    )
    client.username_pw_set(device_id, token)

    def on_connect(c, _u, _f, reason, _p=None):
        ok = getattr(reason, "is_failure", False) is False and int(getattr(reason, "value", reason) or 0) == 0
        # paho v2 ReasonCode
        code = int(reason) if not hasattr(reason, "is_failure") else (0 if not reason.is_failure else 1)
        if code == 0:
            print(f"[up]   {dev['name']} ({device_id})")
            reported = {
                "event_id": str(uuid.uuid4()),
                "reported": {
                    "fleet": "AH_VirtualFleet",
                    "zone": dev.get("zone"),
                    "zone_label": dev.get("zone_label"),
                    "image": dev.get("image"),
                    "map": dev.get("map"),
                    "fw": "vf-sim-1.0",
                },
            }
            c.publish(
                f"ah/v1/{device_id}/shadow/reported",
                json.dumps(reported),
                qos=1,
            )
        else:
            print(f"[fail] {dev['name']} connect rc={reason}", file=sys.stderr)

    client.on_connect = on_connect
    client.connect(host, port, keepalive=45)
    client.loop_start()

    try:
        while not STOP.is_set():
            readings = []
            for st in sensors:
                v = st.next()
                readings.append(
                    {
                        "key": st.spec["key"],
                        "value": float(v),
                        "metadata": {"unit": st.spec.get("unit", "")},
                    }
                )
            payload = {
                "event_id": str(uuid.uuid4()),
                "ts": utc_now(),
                "readings": readings,
            }
            client.publish(
                f"ah/v1/{device_id}/telemetry",
                json.dumps(payload),
                qos=1,
            )
            STOP.wait(interval)
    finally:
        client.loop_stop()
        client.disconnect()
        print(f"[down] {dev['name']}")


def main() -> int:
    env = load_env()
    cred_path = RUNTIME / "credentials.json"
    if not cred_path.exists():
        print("missing runtime/credentials.json — run provision.py first", file=sys.stderr)
        return 1
    cred = json.loads(cred_path.read_text())
    devices = cred.get("devices") or []
    if not devices:
        print("no devices in credentials.json", file=sys.stderr)
        return 1

    host = cred.get("mqtt_host") or env["MQTT_HOST"]
    port = int(cred.get("mqtt_port") or env["MQTT_PORT"])
    interval = int(env.get("INTERVAL_MS", "1500"))

    def _stop(*_a):
        STOP.set()

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)

    threads = []
    for d in devices:
        t = threading.Thread(
            target=device_loop,
            args=(d, host, port, interval),
            name=d["key"],
            daemon=True,
        )
        t.start()
        threads.append(t)
        time.sleep(0.15)

    print(f"fleet running: {len(threads)} devices → mqtt://{host}:{port}  (Ctrl+C to stop)")
    while not STOP.is_set():
        STOP.wait(1.0)
    for t in threads:
        t.join(timeout=3)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
