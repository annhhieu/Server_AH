# Lưu trữ dài hạn Server_AH (HDD 1TB)

## Nguyên tắc (giống hệ IoT production)

| Tầng | Độ phân giải | Giữ | Mục đích |
|------|--------------|-----|----------|
| **Hot** | raw (mỗi mẫu MQTT) | **48 giờ** | realtime / debug |
| **Warm** | trung bình **1 phút** | **90 ngày** | biểu đồ tuần–tháng |
| **Cold** | trung bình **1 giờ** + **1 ngày** | **tối đa 730 ngày (2 năm)** | lịch sử dài, báo cáo |

Đọc API tự chọn độ phân giải theo khoảng thời gian (`resolution=auto`):

- ≤ 6 giờ → raw  
- ≤ 14 ngày → 1m  
- ≤ 180 ngày → 1h  
- hơn nữa → 1d  

Dữ liệu **vẫn trải dài 2 năm**, nhưng càng xa càng “thưa” (đã average) → đĩa ổn định, chart vẫn hiểu được.

## Chỗ lưu — tách khỏi ổ hệ thống (NVMe)

| Ổ | Vai trò |
|---|--------|
| **NVMe** (`/`) | code, binary, certs, console build |
| **HDD Toshiba 1TB** (`sda1`) | **chỉ** thư mục `Server_AH/` (DB, logs, backups) |

Đường dẫn ổn định (symlink, không khoảng trắng):

```text
~/Server_AH_DATA  →  /run/media/annhhieu/New Volume/Server_AH
├── db/           # server_ah.db (+ WAL)
├── logs/
├── backups/
└── tmp/
```

**Ngân sách:** tối đa **300 GB** cho Server_AH — **không** dùng hết 1TB.  
Khi DB vượt ~85%/95% budget, compaction tự siết retention (raw ngắn hơn, cold rút còn 1 năm nếu cần).  
Env: `STORAGE_BUDGET_GB=300`.

## Mount HDD

```bash
./scripts/setup-hdd-storage.sh
# hoặc: udisksctl mount -b /dev/sda1
```

UUID: `1A34A5BA34A598F1` (NTFS *New Volume*).

## Chạy server với data trên HDD

`scripts/dev-up.sh` tự `source conf/storage.env` nếu có:

```bash
DATA_ROOT=/home/annhhieu/Server_AH_DATA
DATABASE_URL=sqlite:/home/annhhieu/Server_AH_DATA/db/server_ah.db
```

## Compaction

`ah-api` chạy nền mỗi **5 phút**: rollup raw→1m→1h→1d rồi xóa raw/warm quá hạn.  
Theo dõi: `GET /api/v1/system/storage`.

## Ước lượng dung lượng (≈25 thiết bị, ~10 key, ~1–2s/mẫu)

| Tầng | Gần đúng |
|------|----------|
| raw 48h | vài GB |
| 1m × 90d | vài GB |
| 1h/1d × 2y | < 2 GB |
| **Tổng ổn định** | **≪ 50 GB** — an toàn trên 1TB |

Nếu fleet lớn hơn nhiều: giảm `INTERVAL_MS` phía thiết bị/sim, hoặc hạ `TELEMETRY_RAW_RETENTION_HOURS`.
