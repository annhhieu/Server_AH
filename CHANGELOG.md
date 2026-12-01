# Changelog

Mọi thay đổi đáng chú ý của **Server_AH** (by [AnnhHieu](https://github.com/annhhieu)) được ghi ở đây.

Format dựa trên [Keep a Changelog](https://keepachangelog.com/).  
Phiên bản theo [Semantic Versioning](https://semver.org/): `MAJOR.MINOR.PATCH`.

Cách đọc tag Git: `v0.1.0` = bản phát hành 0.1.0 trên GitHub Releases / `git checkout v0.1.0`.

---

## [Unreleased]

### Added

- Product brand **Alpha Hydra** (logo α-core + nodes) on login, sidebar, favicon, README
- Brand kit under `brand/` (logo / horizontal / icon + `BRAND.md`)

### Planned

- Profile-level alarm rules & calculated fields (ThingsBoard parity)
- Dashboard entity aliases / drill-down states
- WebSocket live telemetry stream

---

## [0.2.1] — 2026-12-01

### Fixed

- Login `SQLITE_BUSY` under live fleet ingest on NTFS/HDD: per-connection `busy_timeout`, busy-retry on session key create, smaller SQLite pools

### Changed

- README rewritten for a sharper product landing (architecture, capability matrix, transports)

---

## [0.2.0] — 2026-12-01

### Added

- Device profiles API + Profiles console page (TB-style transport defaults)
- Device attributes (client / shared / server) REST + UI tabs
- HTTP device transport: `POST /api/v1/http/{device_id}/telemetry|attributes`
- Alarm severity on alerts + rule auto-clear when condition recovers
- Scoped rules (`device_id`) and audit log API
- Dashboard widgets: `value_card`, `attributes_card`
- Presence UX: online/offline filters & dots (AWS Fleet Hub / TB pattern)
- Continuous product eval harness: `scripts/eval-loop.py` (100-cycle)
- Multi-platform design research notes (ThingsBoard, OpenRemote, HA, AWS, ChirpStack, DeviceHive)

### Security

- Argon2id password hashing with transparent upgrade from legacy SHA-256
- Login rate limiting + boot_id session revoke (unchanged, hardened paths)
- Audit events for profile/device admin actions

### Fixed

- SQLite lock storms on NTFS/HDD: busy_timeout, chunked compaction deletes, WAL checkpoint, deferred compaction
- WAL balloon (~60GB) truncated; autocheckpoint enforced

### Changed

- Workspace / console version → `0.2.0`
- Compaction configurable via `COMPACTION_DELAY_SECS`, `COMPACTION_INTERVAL_SECS`, `COMPACTION_DISABLED`

---

## [0.1.0] — 2026-12-01

### Added

- Bản public đầu tiên trên GitHub (`annhhieu/Server_AH`)
- Stack Rust: `ah-api`, `ah-ingest`, `ah-gateway`, `ah-sim`
- Console React: shell, devices, dashboards, motel/campus widgets
- MQTT device auth/ACL, telemetry + shadow + commands + OTA
- Retention ladder (raw → 1m → 1h/1d, tối đa 2 năm, budget 300GB)
- Examples tách server: `AH_VirtualFleet`, `AH_MotelFleet`
- Docs: architecture, security, remote-devices, storage, dashboards

[Unreleased]: https://github.com/annhhieu/Server_AH/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/annhhieu/Server_AH/releases/tag/v0.2.1
[0.2.0]: https://github.com/annhhieu/Server_AH/releases/tag/v0.2.0
[0.1.0]: https://github.com/annhhieu/Server_AH/releases/tag/v0.1.0
