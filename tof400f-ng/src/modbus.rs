//! Modbus RTU framing of the module's UART protocol: request encoder and response decoder.
//!
//! ```text
//! read request:   addr | 03 | reg: u16 BE | count: 00 01   | crc: u16 LE
//! read reply:     addr | 03 | 02          | value: u16 BE  | crc: u16 LE
//! write request:  addr | 06 | reg: u16 BE | value: u16 BE  | crc: u16 LE
//! write reply:    the request, echoed
//! exception:      addr | 83 or 86 | code  | crc: u16 LE
//! ```
//!
//! The CRC is CRC-16/MODBUS over every byte before it. Modbus RTU marks frame ends with
//! line silence, which a byte stream does not show. The [`Decoder`] instead checks each
//! possible frame length for a valid CRC, so it needs no timer and resynchronizes after
//! noise.
//!
//! The unrequested distance output ([`OutputPeriod`](tof400f_commands::OutputPeriod)) has
//! the form of a read reply. The vendor capture shows `01 03 02 00 33 F8 51` every 500 ms.

mod crc;
mod decoder;

pub use crc::crc16;
pub use decoder::{Decoder, Frame};

use hardware_commands::{Command, ToBits};
use tof400f_commands::{Request, SlaveAddress};

/// The length of every request this crate sends, in bytes.
pub const REQUEST_LEN: usize = 8;

/// Returns the request frame of `command` for the slave at `address`.
///
/// # Examples
///
/// ```
/// use tof400f_ng::modbus::encode;
/// use tof400f_ng::commands::{Distance, Read, SlaveAddress};
///
/// // Vendor manual §3.1.1: read the distance of slave 1.
/// let frame = encode(SlaveAddress::DEFAULT, &Read::<Distance>::new());
/// assert_eq!(frame, [0x01, 0x03, 0x00, 0x10, 0x00, 0x01, 0x85, 0xCF]);
/// ```
#[must_use]
pub fn encode<C>(address: SlaveAddress, command: &C) -> [u8; REQUEST_LEN]
where
    C: Command<Opcode = Request> + ToBits<Target = [u8; 2]>,
{
    let [register_hi, register_lo] = C::OPCODE.register.to_be_bytes();
    let [param_hi, param_lo] = command.to_bits();
    let body = [
        address.get(),
        C::OPCODE.function.code(),
        register_hi,
        register_lo,
        param_hi,
        param_lo,
    ];
    let [crc_lo, crc_hi] = crc16(&body).to_le_bytes();
    let [slave, function, reg_hi, reg_lo, value_hi, value_lo] = body;

    [
        slave, function, reg_hi, reg_lo, value_hi, value_lo, crc_lo, crc_hi,
    ]
}
