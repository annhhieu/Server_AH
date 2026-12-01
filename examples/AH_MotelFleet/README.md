# AH_MotelFleet

**External** simulator for boarding-house (nhà trọ) control — **not** part of Server_AH.  
Personal project companion by [AnnhHieu](https://github.com/annhhieu).

10 rooms, each with:

- **AC electricity**: relay on/off, W / A / V, kWh
- **Water (khối nước)**: valve on/off, L/min, cumulative m³

Talks to Server_AH only via HTTPS (provision + dashboard) and MQTT (telemetry + shadow desired).

```bash
cp config.example.env config.env   # edit if needed
./run.sh
```

Control from console dashboard **Nhà trọ Live**: toggles write `desired.ac_relay` / `desired.water_valve`; this fleet applies and reports back.
