# TOF400F laser ranging module

`no_std` Rust driver for the TOF400F: an MCU in front of an ST VL53L1X time-of-flight
sensor, up to 4 m. It drives both interfaces of the module, blocking and async: Modbus
RTU over the UART, and the VL53L1X itself over I²C.

| Crate | Role |
|---|---|
| [`tof400f-ng`](https://github.com/sunsided/tof400f/tree/main/tof400f-ng) | The drivers: `Tof400f` (UART, Modbus RTU) and `Vl53l1x` (I²C, port of ST's ULD) |
| [`tof400f-commands`](https://github.com/sunsided/tof400f/tree/main/tof400f-commands) | Typed Modbus register commands on [`hardware-commands`](https://crates.io/crates/hardware-commands) |
| `tof400f-sim` | Behavioral models of the module and the VL53L1X for tests (not published) |

```mermaid
flowchart LR
    host["host MCU"] -- "UART 115200 8N1<br/>Modbus RTU" --> mcu["module MCU"]
    mcu -- I²C --> sensor["VL53L1X"]
    host -. "I²C after register 0x0009 = 1" .-> sensor
```

## Viewer

![The viewer at 212 frames per second without loss: a target moves between 0.2 m and 1 m; the readings step every 200 ms in long distance mode](https://github.com/sunsided/tof400f/blob/main/docs/viewer.png?raw=true)

[`examples/viewer`](https://github.com/sunsided/tof400f/tree/main/examples/viewer) is an
egui app that shows the readings that the
[MKR WiFi 1010 firmware](https://github.com/sunsided/tof400f/tree/main/examples/arduino-mkr1010)
streams over USB: the distance, a 0–4 m gauge, the statistics of the plot window, the
link counters and the check report. Flash the board with `task mkr:flash`, then run
`task viewer`. The firmware reads the module about 210 times per second; the steps in the
plot are the module's measurement period, 200 ms in long distance mode.

## Naming

The name has the `-ng` suffix because four VL53L1X crates already exist. The
[`tof400f-ng` README](https://github.com/sunsided/tof400f/tree/main/tof400f-ng) compares
them, and lists the defects of `vl53l1x-uld` that this port fixes.

## Datasheet notes

[docs/protocol.md](https://github.com/sunsided/tof400f/blob/main/docs/protocol.md) lists every
protocol fact with its source and status. The vendor manual contradicts itself on the
range mode values (`0x0004`) and on the SDA/SCL pin descriptions. It says nothing about
error replies (the module sends none) or about the UART in I²C mode (it still answers).

## Status

Written from the manual and ST's ULD, then checked on a module. The tests check the
manual's byte examples and run the drivers against behavioral models.
[`examples/arduino-mkr1010`](https://github.com/sunsided/tof400f/tree/main/examples/arduino-mkr1010)
runs both drivers against a real module; all its checks pass. The
[`tof400f-ng` README](https://github.com/sunsided/tof400f/tree/main/tof400f-ng#speed-and-quality)
compares the speed and quality of the UART and I²C modes.

## License

Licensed under the European Union Public Licence 1.2
([LICENSE-EUPL](https://github.com/sunsided/tof400f/blob/main/LICENSE-EUPL)), the MIT license
([LICENSE-MIT](https://github.com/sunsided/tof400f/blob/main/LICENSE-MIT)) or the Apache License
2.0 ([LICENSE-APACHE](https://github.com/sunsided/tof400f/blob/main/LICENSE-APACHE)), at your
option. The VL53L1X parts of `tof400f-ng` also carry ST's BSD 3-Clause license
([LICENSES/BSD-3-Clause.txt](https://github.com/sunsided/tof400f/blob/main/LICENSES/BSD-3-Clause.txt)).
The vendor documents are not in the repository; their sources and hashes are in
[docs/datasheets/README.md](https://github.com/sunsided/tof400f/blob/main/docs/datasheets/README.md).
