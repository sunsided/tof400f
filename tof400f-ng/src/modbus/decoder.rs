//! A streaming decoder that finds response frames in the byte stream of the module.

use tof400f_commands::{EXCEPTION_BIT, Function};

use super::crc16;

/// The longest frame the module sends: a write echo.
const WINDOW: usize = 8;

/// A response frame with a valid CRC.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Frame {
    /// A read reply with one register, or one unrequested distance output.
    Read {
        /// The slave address of the sender.
        address: u8,
        /// The register word.
        value: u16,
    },
    /// The echo of a write request.
    Written {
        /// The slave address of the sender.
        address: u8,
        /// The register address.
        register: u16,
        /// The register word.
        value: u16,
    },
    /// An exception response.
    Exception {
        /// The slave address of the sender.
        address: u8,
        /// The function that failed, without the exception bit.
        function: Function,
        /// The Modbus exception code, for example `2` for an illegal data address.
        code: u8,
    },
}

/// Finds response frames in a byte stream, one byte at a time.
///
/// The decoder keeps the last eight bytes. After each byte it checks whether they end in
/// a write echo (8 bytes), a read reply (7 bytes) or an exception (5 bytes) with a valid
/// CRC. It uses no buffer beyond the eight bytes and never fails: noise only delays the
/// next frame. A random byte sequence passes the CRC with a chance of 1 in 65536.
#[derive(Debug, Clone)]
pub struct Decoder {
    /// The last bytes received, oldest first.
    window: [u8; WINDOW],
    /// The number of valid bytes at the end of `window`, `0` to [`WINDOW`].
    filled: usize,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    /// Creates an empty decoder.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            window: [0; WINDOW],
            filled: 0,
        }
    }

    /// Forgets the bytes received so far.
    pub const fn reset(&mut self) {
        self.filled = 0;
    }

    /// Adds one byte and returns the frame that it completes, if any.
    ///
    /// After a frame the decoder starts empty, so no byte belongs to two frames.
    ///
    /// # Examples
    ///
    /// ```
    /// use tof400f_ng::modbus::{Decoder, Frame};
    ///
    /// // Vendor manual §3.1.1: the reply `01 03 02 00 15 79 8B` is 21 mm from slave 1.
    /// let mut decoder = Decoder::new();
    /// let frames: Vec<_> = [0xFF, 0x01, 0x03, 0x02, 0x00, 0x15, 0x79, 0x8B]
    ///     .into_iter()
    ///     .filter_map(|byte| decoder.push(byte))
    ///     .collect();
    /// assert_eq!(frames, [Frame::Read { address: 1, value: 21 }]);
    /// ```
    pub fn push(&mut self, byte: u8) -> Option<Frame> {
        self.shift_in(byte);

        let frame = self
            .written()
            .or_else(|| self.read())
            .or_else(|| self.exception());

        if frame.is_some() {
            self.reset();
        }

        frame
    }

    /// Appends `byte` to the window and drops the oldest byte.
    fn shift_in(&mut self, byte: u8) {
        self.window.rotate_left(1);

        if let Some(last) = self.window.last_mut() {
            *last = byte;
        }

        self.filled = self.filled.saturating_add(1).min(WINDOW);
    }

    /// Returns the write echo in the last 8 bytes, if they hold one.
    fn written(&self) -> Option<Frame> {
        let frame = &self.window;
        let [address, function, reg_hi, reg_lo, value_hi, value_lo, ..] = *frame;
        let valid = self.filled >= 8
            && function == Function::WriteSingleRegister.code()
            && crc16(frame) == 0;

        valid.then(|| Frame::Written {
            address,
            register: u16::from_be_bytes([reg_hi, reg_lo]),
            value: u16::from_be_bytes([value_hi, value_lo]),
        })
    }

    /// Returns the one-register read reply in the last 7 bytes, if they hold one.
    fn read(&self) -> Option<Frame> {
        // `last_chunk`, not a `ref frame @ ..` pattern: Kani's codegen crashes on the latter.
        let frame = self.window.last_chunk::<7>()?;
        let [address, function, count, value_hi, value_lo, ..] = *frame;
        let valid = self.filled >= 7
            && function == Function::ReadHoldingRegisters.code()
            && count == 2
            && crc16(frame) == 0;

        valid.then(|| Frame::Read {
            address,
            value: u16::from_be_bytes([value_hi, value_lo]),
        })
    }

    /// Returns the exception response in the last 5 bytes, if they hold one.
    fn exception(&self) -> Option<Frame> {
        let frame = self.window.last_chunk::<5>()?;
        let [address, function, code, ..] = *frame;
        let failed = Function::from_code(function & !EXCEPTION_BIT)
            .filter(|_| function & EXCEPTION_BIT != 0)?;
        let valid = self.filled >= 5 && crc16(frame) == 0;

        valid.then_some(Frame::Exception {
            address,
            function: failed,
            code,
        })
    }
}
