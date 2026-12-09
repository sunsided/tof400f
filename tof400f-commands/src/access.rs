//! Register traits and the [`Read`] and [`Write`] commands built on them.
//!
//! A register type is the value of one holding register. [`Readable`] and [`Writable`]
//! say which function codes the vendor table allows on it. [`Read<R>`](Read) and
//! [`Write<R>`](Write) are the commands. Both have two parameter bytes: the register count
//! (always 1) for a read, the new value for a write.

use core::marker::PhantomData;

use hardware_commands::{Command, Query, ToBits, TryFromBits};

use crate::{Function, Request, ValueError};

/// A holding register of the module.
pub trait Register: Copy {
    /// The register address.
    const ADDRESS: u16;
}

/// A register that function `0x03` reads. The value decodes from the 16-bit register word.
pub trait Readable: Register + TryFromBits<u16, Error = ValueError> {}

/// A register that function `0x06` writes. The value encodes to the 16-bit register word.
pub trait Writable: Register + ToBits<Target = u16> {}

/// Reads the register `R` (function `0x03`, one register).
///
/// The response is the register word, decoded to `R`.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Read<R>(PhantomData<R>);

impl<R> Read<R> {
    /// Creates the command.
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R> Default for Read<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Readable> Command for Read<R> {
    type Opcode = Request;
    const OPCODE: Request = Request::new(Function::ReadHoldingRegisters, R::ADDRESS);
}

impl<R: Readable> ToBits for Read<R> {
    type Target = [u8; 2];

    /// Returns the register count: one register.
    #[inline]
    fn to_bits(&self) -> [u8; 2] {
        1_u16.to_be_bytes()
    }
}

impl<R: Readable> Query for Read<R> {
    type Raw = u16;
    type Response = R;
}

/// Writes the value `R` to its register (function `0x06`).
///
/// The module answers with an echo of the request. The driver checks the echo.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Write<R>(pub R);

impl<R: Writable> Command for Write<R> {
    type Opcode = Request;
    const OPCODE: Request = Request::new(Function::WriteSingleRegister, R::ADDRESS);
}

impl<R: Writable> ToBits for Write<R> {
    type Target = [u8; 2];

    /// Returns the register word, big-endian as Modbus sends it.
    #[inline]
    fn to_bits(&self) -> [u8; 2] {
        self.0.to_bits().to_be_bytes()
    }
}
