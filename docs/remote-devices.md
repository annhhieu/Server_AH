# Kết nối thiết bị IoT từ mạng khác

Thiết bị **không cùng LAN** với Server_AH vẫn đẩy telemetry qua **MQTT**. Broker đã listen `0.0.0.0:1883` (TCP) và `:8883` (TLS). Mỗi thiết bị phải auth:

| Field | Value |
|-------|--------|
| Username | `device_id` (vd. `dev_…`) |
| Password | `device_token` (chỉ hiện **một lần** khi Add device) |
| Client ID | nên = `device_id` |

## Chọn cách lộ mạng

### A. Tailscale (khuyến nghị)

Máy server đã có Tailscale (`tailscale ip -4`).

1. Cài [Tailscale](https://tailscale.com/download) trên máy/gateway của thiết bị (ESP32 thường đi qua một SBC/phone hotspot đã join tailnet).
2. Lấy IP server: `./scripts/mqtt-endpoints.sh`
3. Firmware MQTT host = Tailscale IP (vd. `100.68.218.118`), port `1883`.

Ưu điểm: không mở port router, mã hóa WireGuard, hoạt động qua 4G/Wi-Fi khác.

### B. Port-forward trên router (public internet)

1. Router → Forward **TCP 1883** và **8883** → LAN IP server (vd. `192.168.1.82`).
2. (Tuỳ chọn) DDNS nếu IP WAN đổi.
3. Mở firewall host:

```bash
sudo ufw allow 1883/tcp comment 'Server_AH MQTT'
sudo ufw allow 8883/tcp comment 'Server_AH MQTT/TLS'
```

4. Thiết bị dùng public IP / hostname, ưu tiên **8883 + TLS** (CA: `certs/ca/rootCA.pem` từ mkcert, hoặc tạm `insecure` khi lab).

### C. Cùng LAN

Host = LAN IP server, port `1883`.

## Topic

| Topic | Chiều |
|-------|--------|
| `ah/v1/{id}/telemetry` | device → server |
| `ah/v1/{id}/shadow/reported` | device → server |
| `ah/v1/{id}/shadow/desired` | server → device |
| `ah/v1/{id}/commands` | server → device |
| `ah/v1/{id}/ota` | server → device |

Payload telemetry ví dụ:

```json
{
  "event_id": "550e8400-e29b-41d4-a716-446655440000",
  "ts": "2026-11-30T13:00:00Z",
  "readings": [
    { "key": "temperature", "value": 24.5, "metadata": { "unit": "C" } }
  ]
}
```

## ESP32 (PubSubClient) — sketch tối thiểu

```cpp
const char* MQTT_HOST = "100.68.218.118"; // Tailscale hoặc LAN/public
const uint16_t MQTT_PORT = 1883;
const char* DEVICE_ID = "dev_xxxxxxxx";
const char* DEVICE_TOKEN = "ah_yyyyyyyy";

client.setServer(MQTT_HOST, MQTT_PORT);
client.connect(DEVICE_ID, DEVICE_ID, DEVICE_TOKEN);
client.publish(("ah/v1/" + String(DEVICE_ID) + "/telemetry").c_str(), payload);
```

## Kiểm tra nhanh từ máy khác

```bash
# cài mosquitto clients
mosquitto_pub -h <SERVER_IP> -p 1883 \
  -u "$DEVICE_ID" -P "$DEVICE_TOKEN" -i "$DEVICE_ID" \
  -t "ah/v1/$DEVICE_ID/telemetry" \
  -m '{"event_id":"11111111-1111-1111-1111-111111111111","readings":[{"key":"temperature","value":22.1}]}'
```

Sai token → connect bị **deny**. Đúng token → thấy trên console Devices / telemetry.

## Bảo mật

- `allow_anonymous = false` + `rmqtt-auth-http` → chỉ device đã provision.
- Device chỉ pub/sub topic của **chính nó**.
- API/ingest vẫn bind `127.0.0.1`; chỉ MQTT (+ HTTPS UI :4433) nên lộ ra ngoài.
- Production: ưu tiên Tailscale hoặc MQTT/TLS 8883; hạn chế mở 1883 plain ra internet.
