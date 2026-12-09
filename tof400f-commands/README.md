# tof400f-commands

Typed Modbus RTU register commands of the TOF400F laser ranging module (an MCU in front of an
ST VL53L1X), on [`hardware-commands`](https://crates.io/crates/hardware-commands). `no_std`,
no allocation.

The [`tof400f-ng`](https://crates.io/crates/tof400f-ng) driver adds the Modbus framing (slave
address, CRC-16/MODBUS) and talks to the module.

```rust
use tof400f_commands::prelude::*;
use tof400f_commands::{OutputPeriod, Write};

// Vendor manual: `01 06 00 05 01 F4 99 DC` makes the module send a distance every 500 ms.
let command = Write(OutputPeriod { millis: 500 });
assert_eq!(Write::<OutputPeriod>::OPCODE.register, 0x0005);
assert_eq!(command.to_bits(), [0x01, 0xF4]);
```

## License

Licensed under the European Union Public Licence 1.2
([LICENSE-EUPL](https://github.com/sunsided/tof400f/blob/main/LICENSE-EUPL)), the MIT license
([LICENSE-MIT](https://github.com/sunsided/tof400f/blob/main/LICENSE-MIT)) or the Apache License
2.0 ([LICENSE-APACHE](https://github.com/sunsided/tof400f/blob/main/LICENSE-APACHE)), at your
option.
