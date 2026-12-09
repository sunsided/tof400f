//! The VL53L1X sensor on I²C: a register file with auto-increment, boot, ranging and the
//! data-ready interrupt.
//!
//! The model knows the registers the ULD uses (ST `stm32duino/VL53L1X`). It measures
//! every `max(timing budget, inter-measurement period)` while ranging, sets the interrupt,
//! and fills the result block. Simplifications:
//!
//! - Every measurement is valid (status 9), unless [`Vl53l1xModel::set_range_status`]
//!   says otherwise.
//! - The distance is the target plus the bias plus the offset register. Crosstalk and the
//!   ROI do not change it.

use fake_bus::{Clock, I2cTarget};

/// The register file size: up to `ROI_CONFIG__MODE_ROI_CENTRE_SPAD` (`0x013E`).
const REGISTERS: usize = 0x0140;

/// The number of nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// The oscillator calibration value the model reports (`RESULT__OSC_CALIBRATE_VAL`).
const OSC_CALIBRATE: u16 = 0x01B0;

/// A behavioral model of the VL53L1X.
#[derive(Debug, Clone)]
pub struct Vl53l1xModel {
    /// The register file.
    registers: Vec<u8>,
    /// The register pointer of the current transfer.
    pointer: u16,
    /// The number of index bytes received in the current write, `0` to `2`.
    index_bytes: u8,
    /// Nanoseconds until the firmware has booted.
    boot_remaining_ns: u64,
    /// `true` while continuous ranging runs.
    ranging: bool,
    /// `true` while a measurement waits to be cleared.
    ready: bool,
    /// Nanoseconds since the last measurement.
    since_measurement_ns: u64,
    /// The distance of the simulated target in millimeters.
    target_mm: u16,
    /// The error of the uncalibrated sensor in millimeters.
    bias_mm: i16,
    /// The device range status of the next measurements.
    range_status: u8,
    /// The number of completed measurements.
    measurements: u32,
}

impl Default for Vl53l1xModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Vl53l1xModel {
    /// Creates a sensor right after power-on: address `0x29`, booted after 1.2 ms, a target
    /// at 1000 mm, no bias.
    #[must_use]
    pub fn new() -> Self {
        let mut model = Self {
            registers: vec![0; REGISTERS],
            pointer: 0,
            index_bytes: 0,
            boot_remaining_ns: 1_200_000,
            ranging: false,
            ready: false,
            since_measurement_ns: 0,
            target_mm: 1_000,
            bias_mm: 0,
            range_status: 9,
            measurements: 0,
        };

        model.set(0x0001, &[0x29]);
        model.set(0x00DE, &OSC_CALIBRATE.to_be_bytes());
        model.set(0x010F, &[0xEA, 0xCC]);
        model.set(0x013E, &[0xC7]);
        model
    }

    /// Sets the distance of the simulated target in millimeters.
    pub const fn set_target_mm(&mut self, target_mm: u16) {
        self.target_mm = target_mm;
    }

    /// Sets the error of the uncalibrated sensor in millimeters.
    pub const fn set_bias_mm(&mut self, bias_mm: i16) {
        self.bias_mm = bias_mm;
    }

    /// Sets the device range status (`RESULT__RANGE_STATUS`) of the next measurements.
    pub const fn set_range_status(&mut self, status: u8) {
        self.range_status = status;
    }

    /// Returns `true` while continuous ranging runs.
    #[must_use]
    pub const fn is_ranging(&self) -> bool {
        self.ranging
    }

    /// Returns the number of completed measurements.
    #[must_use]
    pub const fn measurements(&self) -> u32 {
        self.measurements
    }

    /// Returns `len` register bytes from `register` on.
    #[must_use]
    pub fn get(&self, register: u16, len: usize) -> Vec<u8> {
        let start = usize::from(register);

        self.registers
            .get(start..start.saturating_add(len))
            .unwrap_or_default()
            .to_vec()
    }

    /// Returns the big-endian `u16` at `register`.
    #[must_use]
    pub fn get_u16(&self, register: u16) -> u16 {
        let bytes = self.get(register, 2);

        <[u8; 2]>::try_from(bytes.as_slice()).map_or(0, u16::from_be_bytes)
    }

    /// Writes register bytes from `register` on, without side effects.
    fn set(&mut self, register: u16, bytes: &[u8]) {
        let start = usize::from(register);

        if let Some(slots) = self
            .registers
            .get_mut(start..start.saturating_add(bytes.len()))
        {
            slots.copy_from_slice(bytes);
        }
    }

    /// Returns the register byte at `register`, or `0` beyond the file.
    fn byte(&self, register: u16) -> u8 {
        self.registers
            .get(usize::from(register))
            .copied()
            .unwrap_or_default()
    }

    /// Handles a host write of one byte to `register`, with its side effects.
    fn write_register(&mut self, register: u16, byte: u8) {
        self.set(register, &[byte]);

        match (register, byte) {
            (0x0086, _) if byte & 0x01 != 0 => self.ready = false,
            (0x0087, 0x40) => {
                self.ranging = true;
                self.since_measurement_ns = 0;
            }
            (0x0087, 0x00) => self.ranging = false,
            _ => {}
        }
    }

    /// Returns `GPIO__TIO_HV_STATUS`: bit 0 at the active level while a measurement is ready.
    fn interrupt_status(&self) -> u8 {
        let active_high = self.byte(0x0030) & 0x10 == 0;

        u8::from(self.ready == active_high)
    }

    /// Returns the time of one measurement: the timing budget or the inter-measurement
    /// period, whichever is longer, in nanoseconds.
    fn period_ns(&self) -> u64 {
        let budget_ms: u64 = match self.get_u16(0x005E) {
            0x001D => 15,
            0x0051 | 0x001E => 20,
            0x00D6 | 0x0060 => 33,
            0x01AE | 0x00AD => 50,
            0x03E1 | 0x02D9 => 200,
            0x0591 | 0x048F => 500,
            _ => 100,
        };
        let period_word =
            <[u8; 4]>::try_from(self.get(0x006C, 4).as_slice()).map_or(0, u32::from_be_bytes);
        let pll = u64::from(OSC_CALIBRATE & 0x03FF);
        let period_ms = u64::from(period_word)
            .saturating_mul(1000)
            .checked_div(pll.saturating_mul(1065))
            .unwrap_or_default();

        budget_ms.max(period_ms).saturating_mul(NS_PER_MS)
    }

    /// Completes one measurement: fills the result block and sets the interrupt.
    fn measure(&mut self) {
        let offset_word = self.get_u16(0x001E);
        let offset_mm = i16::from_be_bytes(offset_word.wrapping_shl(3).to_be_bytes()) / 32;
        let distance = i32::from(self.target_mm)
            .saturating_add(i32::from(self.bias_mm))
            .saturating_add(i32::from(offset_mm))
            .clamp(0_i32, i32::from(u16::MAX));
        let distance = u16::try_from(distance).unwrap_or_default();

        self.set(0x0089, &[self.range_status]);
        self.set(0x008C, &[0x0C, 0x00]);
        self.set(0x0090, &[0x00, 0x10]);
        self.set(0x0096, &distance.to_be_bytes());
        self.set(0x0098, &[0x04, 0x00]);
        self.ready = true;
        self.measurements = self.measurements.saturating_add(1);
    }
}

impl I2cTarget for Vl53l1xModel {
    fn address(&self) -> u8 {
        self.byte(0x0001) & 0x7F
    }

    fn start(&mut self, is_read: bool) -> bool {
        if !is_read {
            self.index_bytes = 0;
        }

        true
    }

    fn write(&mut self, byte: u8) -> bool {
        if self.index_bytes < 2 {
            self.pointer = self.pointer.wrapping_shl(8) | u16::from(byte);
            self.index_bytes = self.index_bytes.saturating_add(1);
            return true;
        }

        self.write_register(self.pointer, byte);
        self.pointer = self.pointer.wrapping_add(1);
        true
    }

    fn read(&mut self) -> u8 {
        let value = match self.pointer {
            0x0031 => self.interrupt_status(),
            0x00E5 => u8::from(self.boot_remaining_ns == 0),
            register => self.byte(register),
        };

        self.pointer = self.pointer.wrapping_add(1);
        value
    }
}

impl Clock for Vl53l1xModel {
    fn advance_ns(&mut self, ns: u64) {
        self.boot_remaining_ns = self.boot_remaining_ns.saturating_sub(ns);

        if !self.ranging {
            return;
        }

        let period_ns = self.period_ns();
        self.since_measurement_ns = self.since_measurement_ns.saturating_add(ns);

        while self.since_measurement_ns >= period_ns {
            self.since_measurement_ns = self.since_measurement_ns.saturating_sub(period_ns);
            self.measure();
        }
    }
}
