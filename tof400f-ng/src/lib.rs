//! # TOF400F laser ranging module driver
//!
//! A `no_std` driver for the TOF400F: an MCU in front of an ST VL53L1X time-of-flight
//! sensor, 4 cm to 4 m. Both interfaces of the module, blocking and (feature `async`) async:
//!
//! - [`Tof400f`]: the factory interface, Modbus RTU over the UART, on `embedded-io`. Reads
//!   the distance, writes every register of the module, receives the unrequested output.
//! - [`Vl53l1x`]: the sensor itself over I²C, on `embedded-hal`, after
//!   [`I2cPassthrough`](commands::I2cPassthrough). A port of ST's Ultra Lite Driver with
//!   timeouts and checked arithmetic.
//!
//! ```mermaid
//! flowchart LR
//!     host["host MCU"] -- "UART, Modbus RTU<br/>Tof400f" --> mcu["module MCU"]
//!     mcu -- I²C --> sensor["VL53L1X"]
//!     host -. "I²C after I2cPassthrough + reboot<br/>Vl53l1x" .-> sensor
//! ```
//!
//! ```
//! # use core::cell::RefCell;
//! # use tof400f_sim::{FakeDelay, FakeSerial, Tof400fModel};
//! use tof400f_ng::Tof400f;
//! use tof400f_ng::commands::RangeMode;
//!
//! # let model = RefCell::new(Tof400fModel::new());
//! # model.borrow_mut().set_distance_mm(1234);
//! # let (serial, delay) = (FakeSerial::new(&model), FakeDelay::new(&model));
//! let mut sensor = Tof400f::new(serial, delay);
//!
//! sensor.write(RangeMode::LongDistance)?;
//! let distance = sensor.distance()?;
//! assert_eq!(distance.millimeters(), Some(1234));
//! # Ok::<(), tof400f_ng::serial::Error<core::convert::Infallible>>(())
//! ```
//!
//! ## Hardware validation
//!
//! The UART protocol follows the vendor manual, the I²C driver ST's ULD. Both are tested
//! against byte examples and behavioral models. `examples/arduino-mkr1010` checks them on
//! a module.

#![deny(missing_docs)]
#![no_std]
#![forbid(unsafe_code)]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Doctests for the code examples in README.md (not part of the API).
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

#[cfg(feature = "async")]
pub mod asynch;
mod interface;
pub mod modbus;
pub mod serial;
#[cfg(kani)]
mod verification;
pub mod vl53l1x;

/// The blocking drivers, generated from the shared driver bodies.
mod blocking {
    /// The blocking UART driver.
    pub mod serial {
        crate::serial::define_serial_driver!(
            crate::Interface,
            embedded_hal::delay::DelayNs,
            [],
            []
        );
    }

    /// The blocking I²C driver.
    pub mod i2c {
        crate::vl53l1x::driver::define_vl53l1x_driver!(
            embedded_hal::i2c::I2c,
            embedded_hal::delay::DelayNs,
            [],
            []
        );
    }
}

pub use blocking::i2c::Vl53l1x;
pub use blocking::serial::Tof400f;
#[cfg(feature = "async")]
pub use interface::AsyncInterface;
pub use interface::Interface;
pub use tof400f_commands as commands;
