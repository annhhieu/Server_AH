# Changelog

Mọi thay đổi đáng chú ý của **Server_AH** (by [AnnhHieu](https://github.com/annhhieu)) được ghi ở đây.

Format dựa trên [Keep a Changelog](https://keepachangelog.com/).  
Phiên bản theo [Semantic Versioning](https://semver.org/): `MAJOR.MINOR.PATCH`.

Cách đọc tag Git: `v0.1.0` = bản phát hành 0.1.0 trên GitHub Releases / `git checkout v0.1.0`.

---

## [Unreleased]

### Planned

- (để trống — ghi vào đây trước khi bump version lần sau)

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

[Unreleased]: https://github.com/annhhieu/Server_AH/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/annhhieu/Server_AH/releases/tag/v0.1.0
