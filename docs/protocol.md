# TOF400F protocol

Sources:

- **UM**: TOF400F user manual (English, undated), §2.4, §3. Download link and hash:
  [datasheets/README.md](datasheets/README.md).
- **ULD**: ST's VL53L1X Ultra Lite Driver (STSW-IMG009), as published in
  [`stm32duino/VL53L1X`](https://github.com/stm32duino/VL53L1X), BSD 3-Clause.

Status tags: **CONFIRMED** means the manual states it and its examples agree.
**CONFLICT** means the manual contradicts itself; the entry says which reading the driver
follows. **ASSUMED** means the manual says nothing; the entry says what the driver
assumes. **OBSERVED** means a module showed it (one TOF400F, checked with
[`examples/arduino-mkr1010`](../examples/arduino-mkr1010)); its README lists what the
check does not cover.

## Pins (UM §2.4)

| Pin | Name | Function |
|---|---|---|
| 1 | VIN | Supply, 3.0 V to 5 V (typical 3.3 V), at most 40 mA |
| 2 | GND | Ground |
| 3 | SDA | I²C data. CONFLICT: the table says "IIC clock port". |
| 4 | SCL | I²C clock. CONFLICT: the table says "IIC data port". |
| 5 | RX | UART input, TTL level |
| 6 | TX | UART output, TTL level |

In I²C mode, SDA and SCL connect directly to the VL53L1X, with 10 kΩ pull-ups on the
module (UM §3.2).

## UART link

| Item | Value | Status |
|---|---|---|
| Format | 115200 baud, 8 data bits, no parity, 1 stop bit | CONFIRMED |
| Framing | Modbus RTU, CRC-16/MODBUS, CRC low byte first | CONFIRMED (examples) |
| Default slave address | 1 | CONFIRMED (examples) |

## Frames

```text
Read request:   addr 03 regH regL 00 01 crcL crcH
Read reply:     addr 03 02 valH valL crcL crcH
Write request:  addr 06 regH regL valH valL crcL crcH
Write reply:    the request, byte for byte
```

- Read and write replies: CONFIRMED (examples `01 03 00 10 00 01 85 CF` →
  `01 03 02 00 15 79 8B`, and `01 06 00 04 00 01 09 CB` echoed).
- Error replies: OBSERVED: none. A read of the write-only register `0x0020` gets no
  reply; the driver times out, and the module answers the next request. The driver
  still decodes a standard Modbus exception (`addr 0x83|0x86 code crcL crcH`) in case
  other firmware sends one.
- Broadcast (address 0): ASSUMED to get no reply, as in Modbus.

## Holding registers (UM §3.1.2)

| Address | Name | Values | Access |
|---|---|---|---|
| `0x0001` | Special | `0xAA55` restore defaults, `0x1000` reboot, `0x0000` ping | write |
| `0x0002` | Slave address | 1 to 247; 0 is broadcast | read, write |
| `0x0003` | Baud rate | 1 = 38400, 2 = 9600, others = 115200 | read, write, restart |
| `0x0004` | Range mode | 0 = 1.3 m, 30 ms (default); 1 = 4 m, 200 ms | read, write |
| `0x0005` | Output period | 0 = off, else period in ms | read, write |
| `0x0006` | Load calibration | 0 = no, 1 = yes | read, write |
| `0x0007` | Offset correction | raw value | read, write |
| `0x0008` | Xtalk correction | raw value | read, write |
| `0x0009` | I²C passthrough | 0 = UART (default), 1 = the MCU releases I²C | read, write, restart |
| `0x0010` | Distance | mm; `0xFFFF` = no valid measurement (observed, not in the manual) | read |
| `0x0020` | Offset calibration | target distance in mm (50 mm recommended) | write |
| `0x0021` | Xtalk calibration | target distance in mm | write |

"Restart" marks the gray rows of the manual: the value applies after a reboot. The
manual says that the settings stay when the power is off (§4.1).

- **Range mode**: CONFLICT. The register table and §2.2 call 0 the 1.3 m mode and 1
  long distance. The example captions call `01 06 00 04 00 01` (value 1) "high
  precision". The driver follows the table: `RangeMode::HighPrecision` = 0,
  `RangeMode::LongDistance` = 1.
- **Baud rate**: the driver writes 0 for 115200 ("others").
- **Output period**: OBSERVED. The unrequested frames are read replies of `0x0010`
  (`01 03 02 hi lo crc`), byte for byte. A reply to a read and an unrequested frame
  cannot be told apart. The driver discards pending input before each request.
- **Address change**: ASSUMED. The manual does not say from which address the module
  echoes the write to `0x0002`. The driver accepts the echo from the old or the new
  address.
- **I²C passthrough**: OBSERVED. After `0x0009` = 1 and a restart, the UART still
  answers pings, and the VL53L1X answers at `0x29` (model ID `0xEACC`). The `Vl53l1x`
  driver of `tof400f-ng` ranges normally. `0x0009` = 0 over the UART, then a restart,
  gives UART mode back.

## VL53L1X over I²C (ULD)

ST publishes no register map. The driver follows the ULD:

- 7-bit address `0x29`; model ID `0xEACC` at `0x010F`.
- Boot: `0x00E5` reads 1. Init writes the 91-byte default configuration to
  `0x002D`..`0x0087`, runs one measurement for the VHV calibration, then stops.
- Results: one 17-byte read from `0x0089`.
- Offset (`0x001E`): 13-bit signed, 2 fractional bits; mm = (raw << 3 as i16) / 32.
- Inter-measurement period (`0x006C`): raw = (`0x00DE` & 0x3FF) × ms × 1.075.
- Crosstalk calibration: raw = 512 × signal rate × (1 − distance / target) / SPADs.
