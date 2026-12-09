# TOF400F hardware check on an Arduino MKR WiFi 1010

Firmware for the MKR WiFi 1010 (ATSAMD21G18A, Cortex-M0+, 48 MHz) that runs the
`tof400f-ng` drivers against a real TOF400F. It prints one `PASS` / `FAIL` / `INFO` line
per check on the USB serial port. Then it streams distance frames, one per read (about 210 per second), for
the viewer in [`examples/viewer`](https://github.com/sunsided/tof400f/tree/main/examples/viewer).

## Quick start

You need [`task`](https://taskfile.dev), `llvm-objcopy` (`rustup component add
llvm-tools` puts a copy in the toolchain; a system LLVM also works) and `bossac`. The
Arduino SAMD core installs `bossac` (`arduino-cli core install arduino:samd`); set
`BOSSAC=/path/to/bossac` if the Taskfile does not find it.

1. Wire the module (see [Wiring](#wiring)) and connect the MKR over USB.
2. Run `task flash` (or `task mkr:flash` from the repository root).
3. When it asks, double-tap RESET. The task waits for the bootloader, flashes, and waits
   for the firmware's USB port.
4. Run `task viewer` in the repository root and click Connect. Or run `task monitor`
   and press Enter to see the check report as text.

| Task               | What it does                                                          |
|--------------------|-----------------------------------------------------------------------|
| `task build`       | Builds both images: `target/tof400f-check.bin` and `target/blink.bin` |
| `task flash`       | Builds, waits for the bootloader, flashes the check firmware          |
| `task flash:blink` | Flashes the boot test: D6 blinks at 2 Hz, nothing else                |
| `task monitor`     | Opens the console with `tio` (or `screen`)                            |
| `task lint`        | `cargo fmt --check` and pedantic clippy                               |

`WAIT=120 task flash` waits longer than the default 60 s for a port. Without `task`:

```sh
cargo build --release
llvm-objcopy -O binary target/thumbv6m-none-eabi/release/tof400f-arduino-mkr1010 target/tof400f-check.bin
# Double-tap RESET, then:
bossac -i -d --port=ttyACM0 -U true -i -e -w -v target/tof400f-check.bin -R
```

## What is where

| File                | Contents                                                                   |
|---------------------|----------------------------------------------------------------------------|
| `src/main.rs`       | Start-up, the UART and I²C checks, and the frame stream                    |
| `src/console.rs`    | The USB CDC serial port (`usb-device` + `usbd-serial`), run from the USB interrupt |
| `src/uart.rs`       | An interrupt-driven, buffered UART on SERCOM5 that the Modbus driver uses   |
| `src/bin/blink.rs`  | A boot test without clock or USB setup                                      |
| `memory.x`          | Flash from `0x2000`: the bootloader keeps the first 8 KiB                   |
| `../tof400f-wire`   | The frame format shared with the viewer: `COBS(postcard(Frame) ‖ CRC-16) 00` |

The firmware identifies on USB as `16c0:27dd`, "TOF400F check" by "tof400f-ng". udev
links it as `/dev/serial/by-id/usb-tof400f-ng_TOF400F_check_0001-if00`.

The LED on D6 (orange, next to the USB connector):

| LED                     | Meaning                                                    |
|-------------------------|------------------------------------------------------------|
| Fades in and out        | The bootloader runs (after a double-tap of RESET)          |
| Blinks at 2 Hz          | The firmware runs and waits for a terminal to open the port |
| On                      | A terminal is connected; the check or the stream runs      |
| Off                     | The firmware did not start: flash `task flash:blink` to test the boot |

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

## Gotchas

**Board and bootloader**

- **Double-tap RESET before each flash.** The firmware has no Arduino "1200 baud touch",
  so `bossac` cannot reset it into the bootloader. A single RESET restarts the firmware.
- **The bootloader starts the firmware without a reset.** It leaves SysTick (with its
  interrupt) and the USB peripheral running. The firmware disables SysTick, masks the
  stale USB interrupt and detaches from the bus before it sets up its own clocks
  (`undo_bootloader`). Without that, the first SysTick goes to the default handler and the
  board hangs.
- **Do not reset the USB peripheral (`CTRLA.SWRST`) at start-up.** Its clock is not
  running yet, and the sync wait never ends. `UsbBus` resets it later.
- **Unmask the USB interrupt as soon as the bus is attached.** The host starts to
  enumerate at once and gives up on a device that does not answer. A delay of a few
  seconds there (an earlier version blinked start-up stages) makes enumeration take
  10 s or fail.
- **The port only works with DTR set.** The firmware waits until a terminal sets DTR.
  `tio`, `screen` and the viewer do that; some serial libraries do not by default.
- **Power the module from `VCC` (3.3 V), and run without a battery.** The firmware does
  not configure the charger IC.

**The module**

- **Loose wires look like a dead module.** Every request ends in `Err(Timeout)`, and on
  I²C the address gets a `Nack`. Check the wires before anything else.
- **`0xFFFF` (65535) is no valid measurement**, for example with a target closer than
  about 4 cm or moving into view. The driver gives `Distance::Invalid`, the stream sends
  `Reading::Invalid`, and the viewer counts it as "no target".
- **The minimum distance is 4 cm.** That is the VL53L1X specification. Below it the
  readings are short and not linear; after calibration at 100 mm the tested module read
  40 → 34, 30 → 21, 20 → 7 and 10 → 1 mm, and 24 mm at 5 mm. No single offset fixes
  that: calibrate at 100 mm or more.
- **The factory offset can be wrong.** The tested module stored −27 mm and read 32 mm
  short; the calibration step (`c`) measured +5 mm.
- **The sensor sees a cone of about 27°**, 5 cm wide at 10 cm and 24 cm wide at 50 cm.
  A table, a cable or a hand in the cone that is nearer than the target wins: the
  reading then stays at that object's distance. Keep the cone clear.
- **The module sets the measurement rate, not the poll rate.** Over the UART a new value
  comes every 200 ms in long-distance mode (up to 4 m) and every 30 ms in
  high-precision mode (up to 1.3 m). The firmware reads as fast as the module answers,
  about 210 times per second, so it sends the same value many times. Faster ranging needs I²C passthrough and the `Vl53l1x` driver.
- **A read of a write-only register gets no reply**, not a Modbus exception. The driver
  times out, and the module answers the next request.
- **Unrequested output frames look exactly like read replies of `0x0010`.** With a
  non-zero output period (`0x0005`), a read of another register can get a distance frame
  instead. Turn the output off before you read settings.
- **The offset correction (`0x0007`) is signed.** `0xFFE5` is −27, not 65509.
- **SDA and SCL are swapped in the vendor's pin table descriptions.** The pin names are
  right.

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

> **Note:** this writes `0x0009 = 1` to the module's flash and restarts the module, then
> writes `0x0009 = 0` and restarts it again. On the tested module the UART still answers
> in I²C mode, so the way back works. If the check is interrupted between the two
> writes, the module stays in I²C mode: run the check again to switch it back.

- The VL53L1X boots, answers with model ID `0xEACC`, takes the ULD init and ranges.
- Ten measurements with status, distance, signal and ambient rates.
- A negative offset (−7 mm) round-trips; `vl53l1x-uld` loses the sign here.
- The module comes back on the UART after `0x0009 = 0` and a restart.

**Offset calibration** (optional: press `c` instead of `i`):

1. Put a flat, light target square to the sensor and type its distance in mm (Enter
   alone: 100 mm). ST calibrates at 100 mm to 140 mm; very close targets are less
   linear.
2. The firmware takes the mean of 16 readings and proposes `new offset = old offset +
   (target − mean)`. Press `y` to write it to the module's flash (`0x0007`, with
   `0x0006 = 1`); any other key leaves the module unchanged.
3. It restarts the module and measures again. If the error is more than 5 mm, it writes
   the old offset back.

It does not use the module's own calibration command (`0x0020`): the manual gives no
unit for its target distance (mm in the register table, cm in the PC tool).

**Not checked** (each one changes a stored setting, and a wrong assumption can cut off
the UART link): the address change (`0x0002`) and which address echoes it, broadcast
(address 0), the baud rate change (`0x0003`), the calibration writes (`0x0020`,
`0x0021`, and the driver's `calibrate_offset` / `calibrate_xtalk`), and restore defaults
(`0xAA55`).

Report the output lines when a check fails, or when an `INFO` line contradicts
`docs/protocol.md`.
