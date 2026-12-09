//! The Modbus function codes of the module and the opcode of a request.

/// The bit that a Modbus slave sets in the function code of an exception response.
///
/// The exception response to function `0x06` carries the code `0x86`.
pub const EXCEPTION_BIT: u8 = 0x80;

/// A Modbus function code that the module implements (vendor manual §3.1.1).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Function {
    /// `0x03`: reads holding registers. The module documents reads of one register only.
    ReadHoldingRegisters = 0x03,
    /// `0x06`: writes one holding register. The module echoes the request.
    WriteSingleRegister = 0x06,
}

impl Function {
    /// Returns the function code on the wire.
    #[must_use]
    #[expect(
        clippy::as_conversions,
        reason = "reads the discriminant of a fieldless #[repr(u8)] enum; lossless"
    )]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Returns the function code of an exception response to this function.
    #[must_use]
    pub const fn exception_code(self) -> u8 {
        self.code() | EXCEPTION_BIT
    }

    /// Returns the function for a function code, or `None` for an unknown code.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0x03 => Some(Self::ReadHoldingRegisters),
            0x06 => Some(Self::WriteSingleRegister),
            _ => None,
        }
    }
}

/// The opcode of a command: a function code and the address of the register it acts on.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Request {
    /// The function code.
    pub function: Function,
    /// The holding register address, `0x0001` to `0x0021`.
    pub register: u16,
}

impl Request {
    /// Creates the opcode of `function` on `register`.
    #[must_use]
    pub const fn new(function: Function, register: u16) -> Self {
        Self { function, register }
    }
}
