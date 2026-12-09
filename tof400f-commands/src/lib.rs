//! # TOF400F Modbus commands
//!
//! Typed register commands of the TOF400F laser ranging module. The module puts an MCU in
//! front of an ST VL53L1X time-of-flight sensor. The MCU talks Modbus RTU over a UART
//! (115200 baud, 8N1 by default) and keeps its settings in 16-bit holding registers.
//!
//! - [`Function`] lists the two Modbus function codes the module implements.
//! - [`Request`] is the opcode of a command: a function code and a register address.
//! - One type per register ([`RangeMode`], [`OutputPeriod`], [`Distance`], ...) holds its
//!   value. The types implement [`Readable`] and [`Writable`] as the vendor table allows.
//! - [`Read`] and [`Write`] turn a register type into a command:
//!   [`Command`](prelude::Command), [`ToBits`](prelude::ToBits) for the two parameter bytes
//!   and, for [`Read`], [`Query`](prelude::Query) for the register value.
//!
//! The frame around a command (slave address, CRC) belongs to the transport. The
//! `tof400f-ng` driver crate adds it.
//!
//! ```
//! use tof400f_commands::prelude::*;
//! use tof400f_commands::{Distance, Function, RangeMode, Read, Request, Write};
//!
//! // Vendor manual §3.1.1: `01 06 00 04 00 01 09 CB` writes 1 to the range register.
//! let command = Write(RangeMode::LongDistance);
//! assert_eq!(Write::<RangeMode>::OPCODE, Request::new(Function::WriteSingleRegister, 0x0004));
//! assert_eq!(command.to_bits(), [0x00, 0x01]);
//!
//! // `01 03 00 10 00 01 85 CF` reads one register at 0x0010; `00 15` in the reply is 21 mm.
//! assert_eq!(Read::<Distance>::OPCODE.register, 0x0010);
//! assert_eq!(Read::<Distance>::new().to_bits(), [0x00, 0x01]);
//! assert_eq!(Read::<Distance>::decode(&0x0015), Ok(Distance { millimeters: 21 }));
//! ```

#![deny(missing_docs)]
#![no_std]
#![forbid(unsafe_code)]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Doctests for the code examples in README.md (not part of the API).
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

mod access;
mod function;
mod register;

pub use access::{Read, Readable, Register, Writable, Write};
pub use function::{EXCEPTION_BIT, Function, Request};
pub use hardware_commands;
pub use register::{
    BaudRate, Distance, I2cPassthrough, LoadCalibration, OffsetCalibration, OffsetCorrection,
    OutputPeriod, RangeMode, SlaveAddress, Special, ValueError, XtalkCalibration, XtalkCorrection,
};

/// Exports the command traits.
pub mod prelude {
    pub use crate::{Readable, Register, Writable};
    pub use hardware_commands::{Command, Parameters, Query, ToBits, TryFromBits};
}
