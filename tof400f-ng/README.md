# tof400f-ng

`no_std` driver for the TOF400F laser ranging module: an MCU in front of an ST VL53L1X
time-of-flight sensor. It drives both interfaces of the module, blocking and (feature
`async`) async:

- `Tof400f`: the factory interface, Modbus RTU over the UART, on
  [`embedded-io`](https://crates.io/crates/embedded-io). It reads the distance, writes
  every holding register, and receives the unrequested output.
- `Vl53l1x`: the sensor itself over I²C, on
  [`embedded-hal`](https://crates.io/crates/embedded-hal) 1.0, after the module releases
  the bus (register `0x0009`). A port of ST's Ultra Lite Driver (ULD). It also works with
  bare VL53L1X boards.

```rust
use embedded_hal::delay::DelayNs;
use tof400f_ng::commands::{Distance, RangeMode};
use tof400f_ng::serial::Error;
use tof400f_ng::{Interface, Tof400f};

/// Reads one distance in long-distance mode (up to 4 m).
///
/// `serial` is the UART of any HAL at 115200 8N1 that implements the `embedded-io`
/// traits `Read`, `Write` and `ReadReady`.
fn read_distance<S: Interface, D: DelayNs>(
    serial: S,
    delay: D,
) -> Result<Option<u16>, Error<S::Error>> {
    let mut sensor = Tof400f::new(serial, delay);
    sensor.write(RangeMode::LongDistance)?;

    // `Distance::Invalid` is the module's 0xFFFF: no valid measurement.
    Ok(match sensor.distance()? {
        Distance::Millimeters(millimeters) => Some(millimeters),
        Distance::Invalid => None,
    })
}
```

## Why "-ng"

No crate drives the TOF400F's UART interface. Four crates drive the VL53L1X over I²C.
This one differs from them as follows:

| | `tof400f-ng` | `vl53l1x-uld` 2.0.1 | `vl53l1x-simple` 0.2.0 | `vl53l1` 0.1.2 | `vl53l1x` 1.2.0 |
|---|---|---|---|---|---|
| TOF400F Modbus UART | yes | no | no | no | no |
| `embedded-hal` | 1.0 | 0.2 | 1.0 | 0.2 | none |
| Async | yes (`embedded-hal-async`) | no | no | no | no |
| Timeout on every wait | yes | no | n/a | n/a | n/a |
| Negative offsets | keep the sign | lose the sign | n/a | n/a | n/a |
| Offset and xtalk calibration | fixed (see below) | the wait loop is inverted | n/a | n/a | n/a |

The `vl53l1x-uld` defects, against ST's C reference:

- `calibrate_offset` and `calibrate_cross_talk` wait with `while is_data_ready`, so they
  read stale data instead of waiting for new data.
- The offset register is 13-bit signed. The read shifts an unsigned value, so a negative
  offset reads back as a large positive one.
- `set_inter_measurement_period_ms` multiplies the oscillator value (up to 1023) and the
  period in `u16`. Longer periods overflow: a panic in debug builds, a wrong period in
  release builds.
- `calibrate_cross_talk` computes `1 - distance / target` in integers. The factor is
  1 or 0 instead of a fraction, and it underflows when the distance is twice the target.
- `init` waits for the first measurement without a limit; a missing sensor hangs it.

Other points:

- Every arithmetic step is checked; the crate denies `as` casts, indexing and unwraps.
- The tests run each driver against a behavioral model of the module
  (`tof400f-sim`) and against the byte examples in the vendor manual. Kani proves that
  the Modbus decoder does not panic on any input.
- The register types (`tof400f-commands`) are shared with any other user of the module's
  Modbus map.

## Module notes

The vendor manual contradicts itself in two places. The driver follows the register
tables; see [docs/protocol.md](https://github.com/sunsided/tof400f/blob/main/docs/protocol.md).

- **Range mode** (`0x0004`). The table says 0 = high precision (1.3 m) and 1 = long
  distance (4 m). An example caption calls `01 06 00 04 00 01` "high precision".
- **Unrequested output** (`0x0005`). The module sends distance frames that look like
  read replies. `distance()` discards pending input before it asks; `next_output()`
  waits for the next frame.

Setting `I2cPassthrough(true)` is stored in the module's flash and applies after a
restart. The manual does not say if the UART still answers in I²C mode; on the tested
module it does, so `I2cPassthrough(false)` and a restart give UART mode back.

## Speed and quality

The two modes read the same sensor, but the UART mode lets the module's MCU choose the
settings.

| | UART (`Tof400f`) | I²C passthrough (`Vl53l1x`) |
|---|---|---|
| New value every | 200 ms (long distance, 4 m) or 30 ms (high precision, 1.3 m) | the timing budget: 15 ms to 500 ms; at most 50 Hz |
| Range | the two module presets | short (1.3 m) or long (4 m), any budget |
| Per reading | distance only; `0xFFFF` if not valid | distance, range status, signal and ambient rates, SPAD count |
| Tuning | none | timing budget, inter-measurement period, region of interest, sigma and signal thresholds, distance interrupt |
| Bus cost | 15 bytes at 115200 baud, about 1.3 ms per read | a few register reads at 100 kHz or 400 kHz |

Reading the UART faster than the module measures returns the same value again. For
more than about 33 readings per second, or to drop doubtful readings by their range
status, use I²C passthrough.

On the bench (one module, a target at about 0.88 m, indoors):

| Mode | Readings | Spread |
|---|---|---|
| UART, long distance | 881 mm to 887 mm | about ±3 mm |
| UART, high precision | 871 mm to 872 mm | about ±1 mm |
| I²C, long, 100 ms budget | 883 mm to 889 mm, all `Valid`, signal ≈ 10.8 Mcps | about ±3 mm |

The values differ by about 10 mm between the modes: the module's stored offset applies to
the UART presets. A longer timing budget gives less noise and more range; strong ambient
light (sunlight) shortens the range in both modes. The sensor does not measure closer
than about 4 cm; it reports `Distance::Invalid` (UART) or a range status other than
`Valid` (I²C) there.

## Hardware check

[`examples/arduino-mkr1010`](https://github.com/sunsided/tof400f/tree/main/examples/arduino-mkr1010)
checks the drivers on a module connected to an Arduino MKR WiFi 1010. Its README has the
wiring and lists what it does not check.

## License

Licensed under the European Union Public Licence 1.2
([LICENSE-EUPL](https://github.com/sunsided/tof400f/blob/main/LICENSE-EUPL)), the MIT license
([LICENSE-MIT](https://github.com/sunsided/tof400f/blob/main/LICENSE-MIT)) or the Apache License
2.0 ([LICENSE-APACHE](https://github.com/sunsided/tof400f/blob/main/LICENSE-APACHE)), at your
option.

The VL53L1X register map, default configuration and sequences in `src/vl53l1x/` come from
ST's ULD, © 2018 STMicroelectronics, under the BSD 3-Clause license
([LICENSE-BSD-3-Clause-ST](https://github.com/sunsided/tof400f/blob/main/tof400f-ng/LICENSE-BSD-3-Clause-ST)).
