# Server_AH

**Personal IoT control-plane** — tự host, kiểu ThingsBoard CE: thiết bị MQTT, telemetry, shadow, rule/alarm, OTA, dashboard HTTPS.

> Tác giả: **[AnnhHieu](https://github.com/annhhieu)** (`annhhieu`)  
> Embedded Programming Engineer · HBQ Technology  
> Repo cá nhân — thiết kế, triển khai và vận hành trên máy thật (LAN / Tailscale / MQTT).

---

## Đây là gì?

Server_AH là stack IoT mình xây để **làm chủ dữ liệu thiết bị tại nhà / lab / nhà trọ**, không phụ thuộc cloud thương mại:

| Thành phần | Vai trò |
|------------|---------|
| **ah-gateway** | HTTPS (TLS 1.3) UI + proxy API |
| **ah-api** | REST, session, dashboard, lệnh shadow/RPC, compaction lưu trữ |
| **ah-ingest** | MQTT auth/ACL + nhận telemetry |
| **RMQTT** | Broker `1883` / `8883` |
| **console** | React console (shell + dashboard dự án) |
| **SQLite** | Registry + telemetry (có rollup dài hạn) |

Kèm **hai simulator tách server** (không build chung với Rust):

- `examples/AH_VirtualFleet` — 10 thiết bị cảm biến campus realtime  
- `examples/AH_MotelFleet` — 10 phòng nhà trọ: điện AC + khối nước + bật/tắt relay qua shadow desired  

---

## Tính năng chính

- Đăng ký thiết bị, token MQTT **một lần**, ACL theo `device_id`
- Telemetry topic: `ah/v1/{id}/telemetry` · shadow reported/desired · commands · OTA
- Force logout khi server restart (`boot_id` + revoke API keys)
- Dashboard dạng grid widget (KPI, bảng, timeseries, **bản đồ khuôn viên**, **điều khiển nhà trọ**)
- Lưu trữ dài hạn kiểu production: **raw → TB 1 phút → 1 giờ / 1 ngày**, tối đa **2 năm**, ngân sách đĩa mặc định **300GB** (không chiếm hết ổ)
- Tài liệu vận hành: `docs/` (architecture, security, remote devices, storage, dashboards)

---

## Yêu cầu

- Linux (đã chạy trên Ubuntu + NVMe hệ thống + HDD data)
- Rust stable + Node.js 20+
- RMQTT (script `scripts/start-broker.sh` / `.tools` local — **không** commit binary vào git)
- `mkcert` (tùy chọn) cho HTTPS lab

---

## Cài nhanh

```bash
git clone https://github.com/annhhieu/Server_AH.git
cd Server_AH

# TLS lab (mkcert)
./scripts/gen-certs.sh
./scripts/trust-ca.sh   # máy local

# Build + chạy stack
./scripts/dev-up.sh
```

Mở: `https://127.0.0.1:4433`  
Đăng nhập mặc định lab: `admin` / `stm21f103C8T6`  
(**Đổi password trước khi expose mạng.**)

Chi tiết MQTT từ mạng khác: [`docs/remote-devices.md`](docs/remote-devices.md)  
Lưu HDD / retention: [`docs/storage.md`](docs/storage.md)

---

## Simulator (tách biệt)

```bash
# Campus sensors
cd examples/AH_VirtualFleet
python3 -m venv .venv && .venv/bin/pip install -r requirements.txt
cp config.example.env config.env
./run.sh

# Nhà trọ AC + nước
cd examples/AH_MotelFleet
# tương tự…
./run.sh
```

Simulator chỉ nói chuyện với server qua **HTTPS API + MQTT** — không nằm trong `cargo build` của server.

---

## Lưu trữ (tóm tắt)

| Tầng | Giữ | Mục đích |
|------|-----|----------|
| Raw | 48h | realtime |
| Avg 1 phút | 90 ngày | chart gần |
| Avg 1h / 1d | ≤ 730 ngày | lịch sử 2 năm |

`DATA_ROOT` nên trỏ sang ổ data (xem `conf/storage.env.example`). Soft-cap: **`STORAGE_BUDGET_GB=300`**.

---

## Cấu trúc repo

```text
Server_AH/
├── backend/          # Rust: ah-api, ah-ingest, ah-gateway, ah-sim
├── console/          # React Vite console
├── migrations/       # SQLite schema + rollups
├── scripts/          # dev-up, certs, broker, HDD helpers
├── docs/             # tài liệu vận hành
├── conf/             # rmqtt + storage.env.example
└── examples/         # VirtualFleet + MotelFleet (external sims)
```

---

## Bảo mật (lab → thật)

- API/ingest bind `127.0.0.1`; public qua gateway TLS
- MQTT: `allow_anonymous=false` + auth-http
- Tạo user mới cần `X-Server-Security-Key` (file local, **không** commit)
- Xem [`docs/security.md`](docs/security.md)

---

## Tác giả

Dự án **cá nhân** của **AnnhHieu** — vừa học/thiết kế hệ IoT self-hosted, vừa chạy thật trên máy của mình (fleet ảo campus + nhà trọ, dashboard live, lưu HDD có giới hạn).

- GitHub: [github.com/annhhieu](https://github.com/annhhieu)  
- Bio: *Embedded Programming Engineer · HBQ Technology*

Issue / PR / fork đều welcome nếu bạn dùng lại stack này.

---

## License

MIT — © AnnhHieu (`annhhieu`). Xem file `LICENSE`.
