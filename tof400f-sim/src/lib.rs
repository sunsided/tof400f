//! # TOF400F behavioral models
//!
//! Host-side models of the TOF400F laser ranging module for the driver tests and doctests.
//! They parse what the driver sends on their own (they share no code with the driver),
//! answer as the vendor manual and ST's ULD describe, and measure while time passes.
//!
//! - [`Tof400fModel`]: the module MCU, Modbus RTU over the UART. [`FakeSerial`] is the host
//!   side of the UART, [`FakeDelay`] advances the model's clock.
//! - [`Vl53l1xModel`]: the VL53L1X sensor on I²C, for `fake_bus::FakeI2c`.
//!   [`Vl53l1xDelay`] advances its clock.
//!
//! ```
//! use core::cell::RefCell;
//! use embedded_io::{Read, Write};
//! use tof400f_sim::{FakeSerial, Tof400fModel};
//!
//! let model = RefCell::new(Tof400fModel::new());
//! model.borrow_mut().set_distance_mm(21);
//! let mut serial = FakeSerial::new(&model);
//!
//! // Vendor manual §3.1.1: read the distance of slave 1.
//! serial.write_all(&[0x01, 0x03, 0x00, 0x10, 0x00, 0x01, 0x85, 0xCF]).unwrap();
//! let mut reply = [0; 7];
//! serial.read_exact(&mut reply).unwrap();
//! assert_eq!(reply, [0x01, 0x03, 0x02, 0x00, 0x15, 0x79, 0x8B]);
//! ```

mod crc;
mod modbus;
mod serial;
mod vl53l1x;

pub use modbus::{EchoAddress, Tof400fModel};
pub use serial::FakeSerial;
pub use vl53l1x::Vl53l1xModel;

/// A delay that advances the clock of a [`Tof400fModel`].
pub type FakeDelay<'a> = fake_bus::FakeDelay<'a, Tof400fModel>;

/// A delay that advances the clock of a [`Vl53l1xModel`].
pub type Vl53l1xDelay<'a> = fake_bus::FakeDelay<'a, Vl53l1xModel>;

/// An I²C bus with one [`Vl53l1xModel`] on it.
pub type FakeI2c<'a> = fake_bus::FakeI2c<&'a core::cell::RefCell<Vl53l1xModel>>;
