//! The module MCU: Modbus RTU registers, replies and the unrequested output.
//!
//! The model follows the vendor manual §3.1. Where the manual is silent, it makes the
//! simplest assumption and says so:
//!
//! - It answers an unknown register, a write-only register read or a read-only register
//!   write with exception `2` (illegal data address), and an undocumented value with
//!   exception `3` (illegal data value), as standard Modbus slaves do.
//! - It does not answer broadcasts (address `0`), as standard Modbus slaves do.
//! - The echo of an address change comes from the old address; see [`EchoAddress`].
//! - A restart applies the pending baud rate and I²C setting and keeps the rest.

use std::collections::VecDeque;

use fake_bus::Clock;

use crate::crc::{crc16, with_crc};

/// The address that the echo of a slave address change comes from. The manual does not
/// say.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub enum EchoAddress {
    /// The old address, the usual Modbus behavior.
    #[default]
    Old,
    /// The new address.
    New,
}

/// The maximum number of bytes the model keeps unread before it drops the oldest.
const OUTPUT_LIMIT: usize = 64 * 1024;

/// The number of nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// Modbus exception `2`: illegal data address.
const ILLEGAL_ADDRESS: u8 = 2;

/// Modbus exception `3`: illegal data value.
const ILLEGAL_VALUE: u8 = 3;

/// A behavioral model of the TOF400F module MCU.
#[derive(Debug, Clone)]
pub struct Tof400fModel {
    /// The slave address, `1` to `247`.
    address: u8,
    /// The address the echo of an address change comes from.
    echo_address: EchoAddress,
    /// The holding registers `0x0002` to `0x0009` as written, index 0 is `0x0002`.
    registers: [u16; 8],
    /// The baud rate word in use since the last restart.
    active_baud: u16,
    /// The I²C passthrough word in use since the last restart.
    active_i2c: u16,
    /// The number of restarts.
    restarts: u32,
    /// The last offset or crosstalk calibration request: register and value.
    calibration: Option<(u16, u16)>,
    /// The last bytes from the host, at most 8.
    window: Vec<u8>,
    /// Bytes waiting for the host to read them.
    output: VecDeque<u8>,
    /// Every request with a valid CRC for this slave: function code and register.
    requests: Vec<(u8, u16)>,
    /// The distance of the simulated target in millimeters.
    distance_mm: u16,
    /// Nanoseconds since the last unrequested output.
    since_output_ns: u64,
}

impl Default for Tof400fModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Tof400fModel {
    /// Creates a model with the factory settings: slave 1, 115200 baud, high precision,
    /// no unrequested output, a target at 1000 mm.
    #[must_use]
    pub fn new() -> Self {
        Self {
            address: 1,
            echo_address: EchoAddress::Old,
            registers: [1, 0, 0, 0, 1, 0, 0, 0],
            active_baud: 0,
            active_i2c: 0,
            restarts: 0,
            calibration: None,
            window: Vec::new(),
            output: VecDeque::new(),
            requests: Vec::new(),
            distance_mm: 1_000,
            since_output_ns: 0,
        }
    }

    /// Sets the distance of the simulated target in millimeters.
    pub const fn set_distance_mm(&mut self, distance_mm: u16) {
        self.distance_mm = distance_mm;
    }

    /// Sets the address that the echo of an address change comes from.
    pub const fn set_echo_address(&mut self, echo_address: EchoAddress) {
        self.echo_address = echo_address;
    }

    /// Returns the slave address.
    #[must_use]
    pub const fn address(&self) -> u8 {
        self.address
    }

    /// Returns the word of holding register `register` (`0x0002` to `0x0009`), as written.
    #[must_use]
    pub fn register(&self, register: u16) -> Option<u16> {
        let index = usize::from(register.checked_sub(2)?);

        self.registers.get(index).copied()
    }

    /// Returns the baud rate word in use since the last restart.
    #[must_use]
    pub const fn active_baud(&self) -> u16 {
        self.active_baud
    }

    /// Returns `true` if the MCU has released the I²C pins since the last restart.
    #[must_use]
    pub const fn i2c_released(&self) -> bool {
        self.active_i2c == 1
    }

    /// Returns the number of restarts.
    #[must_use]
    pub const fn restarts(&self) -> u32 {
        self.restarts
    }

    /// Returns the last calibration request: register and target value.
    #[must_use]
    pub const fn calibration(&self) -> Option<(u16, u16)> {
        self.calibration
    }

    /// Returns every request for this slave with a valid CRC: function code and register.
    #[must_use]
    pub fn requests(&self) -> &[(u8, u16)] {
        &self.requests
    }

    /// Queues raw bytes for the host, for example line noise or a frame of another slave.
    pub fn inject(&mut self, bytes: &[u8]) {
        self.send(bytes);
    }

    /// Returns `true` if bytes wait for the host.
    #[must_use]
    pub fn has_pending_output(&self) -> bool {
        !self.output.is_empty()
    }

    /// Moves waiting bytes into `buf` and returns how many.
    pub fn transmit(&mut self, buf: &mut [u8]) -> usize {
        let count = buf.len().min(self.output.len());

        for (slot, byte) in buf.iter_mut().zip(self.output.drain(..count)) {
            *slot = byte;
        }

        count
    }

    /// Takes bytes from the host and answers every complete request.
    pub fn receive(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.window.push(byte);

            let excess = self.window.len().saturating_sub(8);
            self.window.drain(..excess);

            if let Ok(frame) = <[u8; 8]>::try_from(self.window.as_slice()) {
                if crc16(&frame) == 0 {
                    self.window.clear();
                    self.handle(frame);
                }
            }
        }
    }

    /// Answers one request frame with a valid CRC.
    fn handle(&mut self, frame: [u8; 8]) {
        let [address, function, reg_hi, reg_lo, value_hi, value_lo, _, _] = frame;
        let broadcast = address == 0;

        if address != self.address && !broadcast {
            return;
        }

        let register = u16::from_be_bytes([reg_hi, reg_lo]);
        let value = u16::from_be_bytes([value_hi, value_lo]);
        let old_address = self.address;
        self.requests.push((function, register));

        let reply = match function {
            0x03 => self.read(register, value).map(|word| {
                let [hi, lo] = word.to_be_bytes();
                with_crc(&[old_address, 0x03, 0x02, hi, lo])
            }),
            0x06 => self.write(register, value).map(|()| {
                let from = self.echo_from(old_address);
                with_crc(&[from, 0x06, reg_hi, reg_lo, value_hi, value_lo])
            }),
            _ => Err(1),
        }
        .unwrap_or_else(|code| with_crc(&[old_address, function | 0x80, code]));

        if !broadcast {
            self.send(&reply);
        }
    }

    /// Returns the sender address of a write echo.
    const fn echo_from(&self, old_address: u8) -> u8 {
        match self.echo_address {
            EchoAddress::Old => old_address,
            EchoAddress::New => self.address,
        }
    }

    /// Reads `count` registers from `register`. Returns the word or an exception code.
    fn read(&self, register: u16, count: u16) -> Result<u16, u8> {
        if count != 1 {
            return Err(ILLEGAL_VALUE);
        }

        match register {
            0x0010 => Ok(self.distance_mm),
            _ => self.register(register).ok_or(ILLEGAL_ADDRESS),
        }
    }

    /// Writes `value` to `register`. Returns an exception code on failure.
    fn write(&mut self, register: u16, value: u16) -> Result<(), u8> {
        check_value(register, value)?;

        match register {
            0x0001 => self.special(value),
            0x0002 => self.address = u8::try_from(value).map_err(|_| ILLEGAL_VALUE)?,
            0x0020 | 0x0021 => self.calibration = Some((register, value)),
            _ => {}
        }

        if let Some(index) = register.checked_sub(2).map(usize::from) {
            if let Some(slot) = self.registers.get_mut(index) {
                *slot = value;
            }
        }

        Ok(())
    }

    /// Runs a write to the special register.
    fn special(&mut self, value: u16) {
        match value {
            0x1000 => self.restart(),
            0xAA55 => {
                let restarts = self.restarts;
                *self = Self {
                    restarts,
                    ..Self::new()
                };
            }
            _ => {}
        }
    }

    /// Restarts: the pending baud rate and I²C setting take effect.
    fn restart(&mut self) {
        self.active_baud = self.register(0x0003).unwrap_or_default();
        self.active_i2c = self.register(0x0009).unwrap_or_default();
        self.restarts = self.restarts.saturating_add(1);
    }

    /// Sends one unrequested distance output.
    fn output_distance(&mut self) {
        let [hi, lo] = self.distance_mm.to_be_bytes();
        let frame = with_crc(&[self.address, 0x03, 0x02, hi, lo]);
        self.send(&frame);
    }

    /// Queues bytes for the host, dropping the oldest beyond [`OUTPUT_LIMIT`].
    fn send(&mut self, bytes: &[u8]) {
        self.output.extend(bytes);

        let excess = self.output.len().saturating_sub(OUTPUT_LIMIT);
        self.output.drain(..excess);
    }
}

/// Checks that `value` is a documented value of `register`. Returns an exception code if
/// not.
fn check_value(register: u16, value: u16) -> Result<(), u8> {
    let valid = match register {
        0x0001 => matches!(value, 0x0000 | 0x1000 | 0xAA55),
        0x0002 => (1..=247).contains(&value),
        0x0003 | 0x0005 | 0x0007 | 0x0008 | 0x0020 | 0x0021 => true,
        0x0004 | 0x0006 | 0x0009 => value <= 1,
        _ => return Err(ILLEGAL_ADDRESS),
    };

    if valid { Ok(()) } else { Err(ILLEGAL_VALUE) }
}

impl Clock for Tof400fModel {
    fn advance_ns(&mut self, ns: u64) {
        let output_ms = self.register(0x0005).unwrap_or_default();

        if output_ms == 0 {
            self.since_output_ns = 0;
            return;
        }

        let period_ns = u64::from(output_ms).saturating_mul(NS_PER_MS);
        self.since_output_ns = self.since_output_ns.saturating_add(ns);

        while self.since_output_ns >= period_ns {
            self.since_output_ns = self.since_output_ns.saturating_sub(period_ns);
            self.output_distance();
        }
    }
}
