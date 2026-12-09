# TOF400F hardware check on an Arduino MKR WiFi 1010

Firmware for the MKR WiFi 1010 (ATSAMD21G18A, Cortex-M0+) that runs the `tof400f-ng`
drivers against a real TOF400F and prints one `PASS` / `FAIL` / `INFO` line per check on
the USB serial port. Afterwards it streams distance frames (100 per second) for the
viewer in [`examples/viewer`](https://github.com/sunsided/tof400f/tree/main/examples/viewer): run `task viewer` in the repository root.

## Wiring

The MKR is a **3.3 V** board; its pins are not 5 V tolerant. Power the module from the
3.3 V `VCC` pin, never from `5V`: the module pulls SDA and SCL up to its own supply
(10 kΩ), and its TX drives at its supply level.

| TOF400F pin | MKR WiFi 1010 pin    | Why                                      |
|-------------|----------------------|------------------------------------------|
| 1 `VIN`     | `VCC` (3.3 V)        | Supply: 3.0 V to 5 V, at most 40 mA      |
| 2 `GND`     | `GND`                | Ground                                   |
| 3 `SDA`     | `D11` / `SDA` (PA08) | I²C data, used only in I²C mode          |
| 4 `SCL`     | `D12` / `SCL` (PA09) | I²C clock, used only in I²C mode         |
| 5 `RX`      | `D14` / `TX` (PB22)  | The module receives what the MKR sends   |
| 6 `TX`      | `D13` / `RX` (PB23)  | The MKR receives what the module sends   |

RX and TX cross: module `TX` goes to the MKR `RX` pin, and module `RX` to the MKR `TX`
pin. Go by the pin labels on the module, not by the cable colors. (The vendor's pin table
calls SDA the clock and SCL the data line. The pin names are correct; the descriptions
are swapped.)

The MKR's I²C bus also carries the board's crypto chip (`0x60`) and charger IC (`0x6B`).
The VL53L1X uses `0x29`, so they do not conflict. The firmware does not configure the
charger: run the board from USB, without a battery.

The UART check needs only VIN, GND, RX and TX. Connect SDA and SCL as well if you want
to run the optional I²C check.

```mermaid
flowchart LR
    subgraph TOF400F
        vin[VIN] ~~~ gnd[GND] ~~~ sda[SDA] ~~~ scl[SCL] ~~~ rx[RX] ~~~ tx[TX]
    end
    subgraph MKR["MKR WiFi 1010"]
        vcc["VCC 3.3V"] ~~~ g[GND] ~~~ d11["D11 SDA"] ~~~ d12["D12 SCL"] ~~~ d14["D14 TX"] ~~~ d13["D13 RX"]
    end
    vin --- vcc
    gnd --- g
    sda --- d11
    scl --- d12
    rx --- d14
    tx --- d13
```

## Build and flash

You need `llvm-objcopy` and `bossac`. The Arduino SAMD core installs `bossac`
(`arduino-cli core install arduino:samd`).

1. Run `task build`, or run `cargo build --release` and then `llvm-objcopy -O binary target/thumbv6m-none-eabi/release/tof400f-arduino-mkr1010 target/tof400f-check.bin`.
2. Double-tap RESET on the MKR. The LED fades in and out, and the bootloader shows up as
   `/dev/ttyACM0`. This firmware has no Arduino "1200 baud touch", so you must double-tap
   before each flash.
3. Run `task flash`, or `PORT=ttyACM1 task flash` for another port. Without `task`, run:
   `bossac -i -d --port=ttyACM0 -U true -i -e -w -v target/tof400f-check.bin -R`.
   The bootloader keeps its 8 KiB; the firmware links at `0x2000`.
4. Open the console with `task monitor`, or with `tio /dev/ttyACM0` (any baud rate
   works on USB). Press Enter to start the checks.

## What it checks

**UART / Modbus RTU** (always runs; every setting it changes is restored):

- Ping (`0x0001 = 0x0000`) and the echo.
- Each readable register decodes to a documented value.
- The distance read (`0x0010`).
- Both range modes: write, read back, measure. The vendor manual contradicts itself on
  which word is which mode. Point the sensor at a wall 1.5 m to 3 m away: the mode that
  still measures it is long distance. The driver assumes `1` = long distance.
- The unrequested output (`0x0005` = 200 ms): frames arrive, a distance read works
  while they arrive, and they stop after `0x0005` = 0.
- A read of the write-only register `0x0020` gets no reply (a timeout, not a Modbus
  exception), and the module still answers afterwards.
- The UART buffer lost no byte.

**I²C passthrough** (optional: press `i` when asked):

> **Warning:** this writes `0x0009 = 1` to the module's flash and restarts the module. The
> manual does not say whether the UART still answers in I²C mode. The check switches back
> over the UART (`0x0009 = 0`, restart) and reports whether that worked. If the UART does
> not answer in I²C mode, the module may stay in I²C mode. Then the `Vl53l1x` driver
> still works, but there is no documented way back to the UART. Skip this check if you
> need the module in UART mode.

- The VL53L1X boots, answers with model ID `0xEACC`, takes the ULD init and ranges.
- Ten measurements with status, distance, signal and ambient rates.
- A negative offset (−7 mm) round-trips; `vl53l1x-uld` loses the sign here.
- The module comes back on the UART after `0x0009 = 0` and a restart.

**Not checked** (each one changes a stored setting, and a wrong assumption can cut off
the UART link): the address change (`0x0002`) and which address echoes it, broadcast
(address 0), the baud rate change (`0x0003`), the calibration writes (`0x0020`,
`0x0021`, and the driver's `calibrate_offset` / `calibrate_xtalk`), and restore defaults
(`0xAA55`).

Report the output lines when a check fails, or when an `INFO` line contradicts
`docs/protocol.md`.
