//! The VL53L1X time-of-flight sensor on I²C: types, errors and conversions.
//!
//! The TOF400F connects its I²C pins to the VL53L1X after
//! [`I2cPassthrough`](tof400f_commands::I2cPassthrough) and a restart. The driver
//! ([`Vl53l1x`](crate::Vl53l1x)) follows ST's VL53L1X Ultra Lite Driver (ULD, STSW-IMG009):
//! the same register sequences and the same default configuration, with these changes:
//!
//! - Every wait for the sensor has a timeout. The ULD loops forever in `SensorInit`,
//!   `StartTemperatureUpdate` and the calibrations.
//! - Arithmetic is checked. The ULD truncates the inter-measurement period, the crosstalk
//!   value and negative crosstalk calibrations without notice.
//! - One 17-byte read returns a full [`Measurement`].
//! - Values outside the register formats are errors, not silent wrap-arounds.

mod convert;
pub(crate) mod driver;
pub(crate) mod registers;

pub(crate) use convert::{
    inter_measurement_ms, inter_measurement_word, offset_mm, offset_word, per_spad,
    xtalk_calibration_word, xtalk_cps, xtalk_word,
};

/// The I²C address of the VL53L1X after power-on (7-bit).
pub const DEFAULT_ADDRESS: u8 = 0x29;

/// The model ID that [`sensor_id`](crate::Vl53l1x::sensor_id) returns for a VL53L1X.
pub const MODEL_ID: u16 = 0xEACC;

/// The number of samples the offset and crosstalk calibrations average, as in the ULD.
pub const CALIBRATION_SAMPLES: u16 = 50;

/// An error of the I²C driver.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<E> {
    /// An I²C bus error.
    I2c(E),
    /// The sensor did not boot, or no measurement became ready, within the timeout.
    Timeout,
    /// A value is outside the range the sensor accepts. Nothing was written.
    InvalidArgument,
    /// The phase calibration register holds neither the short nor the long distance mode.
    UnknownDistanceMode(u8),
    /// The timeout register holds no timing budget of the ULD table.
    UnknownTimingBudget(u16),
}

/// The supply level of the I²C and GPIO pull-ups.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum IoVoltage {
    /// Pull-ups at 1.8 V.
    V1_8,
    /// Pull-ups at AVDD (2.8 V or more). Usual on breakout boards.
    #[default]
    V2_8,
}

/// The distance mode: the trade-off between range and ambient light immunity.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum DistanceMode {
    /// Up to 1.3 m, better in ambient light.
    Short,
    /// Up to 4 m in the dark with a 200 ms timing budget. The default after init.
    #[default]
    Long,
}

/// The time the sensor spends on one measurement. The ULD supports only these values.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TimingBudget {
    /// 15 ms, in [`DistanceMode::Short`] only.
    Ms15,
    /// 20 ms.
    Ms20,
    /// 33 ms.
    Ms33,
    /// 50 ms.
    Ms50,
    /// 100 ms, the default after init.
    #[default]
    Ms100,
    /// 200 ms.
    Ms200,
    /// 500 ms.
    Ms500,
}

impl TimingBudget {
    /// Every timing budget, shortest first.
    pub const ALL: [Self; 7] = [
        Self::Ms15,
        Self::Ms20,
        Self::Ms33,
        Self::Ms50,
        Self::Ms100,
        Self::Ms200,
        Self::Ms500,
    ];

    /// Returns the budget in milliseconds.
    #[must_use]
    pub const fn millis(self) -> u16 {
        match self {
            Self::Ms15 => 15,
            Self::Ms20 => 20,
            Self::Ms33 => 33,
            Self::Ms50 => 50,
            Self::Ms100 => 100,
            Self::Ms200 => 200,
            Self::Ms500 => 500,
        }
    }

    /// Returns the `RANGE_CONFIG__TIMEOUT_MACROP_A` and `_B` words of this budget in
    /// `mode`, or `None` for 15 ms in long distance mode (ULD table).
    #[must_use]
    pub const fn macrop(self, mode: DistanceMode) -> Option<(u16, u16)> {
        match (mode, self) {
            (DistanceMode::Short, Self::Ms15) => Some((0x001D, 0x0027)),
            (DistanceMode::Short, Self::Ms20) => Some((0x0051, 0x006E)),
            (DistanceMode::Short, Self::Ms33) => Some((0x00D6, 0x006E)),
            (DistanceMode::Short, Self::Ms50) => Some((0x01AE, 0x01E8)),
            (DistanceMode::Short, Self::Ms100) => Some((0x02E1, 0x0388)),
            (DistanceMode::Short, Self::Ms200) => Some((0x03E1, 0x0496)),
            (DistanceMode::Short, Self::Ms500) => Some((0x0591, 0x05C1)),
            (DistanceMode::Long, Self::Ms15) => None,
            (DistanceMode::Long, Self::Ms20) => Some((0x001E, 0x0022)),
            (DistanceMode::Long, Self::Ms33) => Some((0x0060, 0x006E)),
            (DistanceMode::Long, Self::Ms50) => Some((0x00AD, 0x00C6)),
            (DistanceMode::Long, Self::Ms100) => Some((0x01CC, 0x01EA)),
            (DistanceMode::Long, Self::Ms200) => Some((0x02D9, 0x02F8)),
            (DistanceMode::Long, Self::Ms500) => Some((0x048F, 0x04A4)),
        }
    }

    /// Returns the budget whose `MACROP_A` word is `word` in either mode, or `None`.
    #[must_use]
    pub fn from_macrop_a(word: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|budget| {
            [DistanceMode::Short, DistanceMode::Long]
                .into_iter()
                .any(|mode| matches!(budget.macrop(mode), Some((a, _)) if a == word))
        })
    }
}

/// The level of the GPIO1 interrupt pin while a measurement is ready.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Polarity {
    /// High while a measurement is ready. The default after init.
    #[default]
    ActiveHigh,
    /// Low while a measurement is ready.
    ActiveLow,
}

/// The validity of a measurement, numbered as in the ULD `GetRangeStatus`.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum RangeStatus {
    /// 0: the distance is valid.
    Valid,
    /// 1: the standard deviation is above the sigma threshold. The distance may be valid.
    SigmaFailure,
    /// 2: the signal is below the signal threshold. The distance may be valid.
    SignalFailure,
    /// 3: the target is below the minimum range; the distance is clipped.
    MinRangeClipped,
    /// 4: the phase is out of bounds, usually a target beyond the range.
    OutOfBounds,
    /// 5: a hardware or VCSEL failure.
    HardwareFailure,
    /// 6: the distance is valid, but the wrap-around check did not run.
    WrapCheckFail,
    /// 7: a wrapped target, from non-matching phases.
    Wraparound,
    /// 9: crosstalk signal.
    CrosstalkSignal,
    /// 10: the first measurement after a start of ranging. Ignore it.
    Synchronization,
    /// 11: the distance is valid, but merges several pulses.
    MergedPulse,
    /// 12: lack of signal.
    LackOfSignal,
    /// 13: the target is below the minimum detection threshold.
    MinRangeFail,
    /// A device status the ULD does not map (ULD 255). Holds the raw status.
    Other(u8),
}

impl RangeStatus {
    /// Maps the device status (`RESULT__RANGE_STATUS & 0x1F`) as the ULD does.
    #[must_use]
    pub const fn from_device(status: u8) -> Self {
        match status {
            9 => Self::Valid,
            6 => Self::SigmaFailure,
            4 => Self::SignalFailure,
            8 => Self::MinRangeClipped,
            5 => Self::OutOfBounds,
            3 => Self::HardwareFailure,
            19 => Self::WrapCheckFail,
            7 => Self::Wraparound,
            12 => Self::CrosstalkSignal,
            18 => Self::Synchronization,
            22 => Self::MergedPulse,
            23 => Self::LackOfSignal,
            13 => Self::MinRangeFail,
            other => Self::Other(other),
        }
    }

    /// Returns the ULD status number, or `255` for [`Other`](Self::Other).
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Valid => 0,
            Self::SigmaFailure => 1,
            Self::SignalFailure => 2,
            Self::MinRangeClipped => 3,
            Self::OutOfBounds => 4,
            Self::HardwareFailure => 5,
            Self::WrapCheckFail => 6,
            Self::Wraparound => 7,
            Self::CrosstalkSignal => 9,
            Self::Synchronization => 10,
            Self::MergedPulse => 11,
            Self::LackOfSignal => 12,
            Self::MinRangeFail => 13,
            Self::Other(_) => 255,
        }
    }

    /// Returns `true` if the distance is valid.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        matches!(self, Self::Valid)
    }
}

/// One measurement, read in one 17-byte transfer from `RESULT__RANGE_STATUS` on.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Measurement {
    /// The validity of the measurement. Check it before you use the distance.
    pub status: RangeStatus,
    /// The crosstalk-corrected distance in millimeters.
    pub distance_mm: u16,
    /// The returned signal rate in kilo counts per second (kcps).
    pub signal_rate_kcps: u16,
    /// The ambient rate in kcps.
    pub ambient_rate_kcps: u16,
    /// The signal rate per SPAD in kcps, as the ULD `GetSignalPerSpad`.
    pub signal_per_spad_kcps: u16,
    /// The ambient rate per SPAD in kcps, as the ULD `GetAmbientPerSpad`.
    pub ambient_per_spad_kcps: u16,
    /// The number of enabled SPADs.
    pub spad_count: u8,
}

impl Measurement {
    /// Decodes the 17 bytes at `RESULT__RANGE_STATUS` (`0x0089`).
    #[must_use]
    pub fn from_result_block(block: &[u8; 17]) -> Self {
        let [
            status,
            _,
            _,
            spads_hi,
            spads_lo,
            _,
            _,
            ambient_hi,
            ambient_lo,
            _,
            _,
            _,
            _,
            distance_hi,
            distance_lo,
            signal_hi,
            signal_lo,
        ] = *block;
        let spads = u16::from_be_bytes([spads_hi, spads_lo]);
        let signal = u16::from_be_bytes([signal_hi, signal_lo]);
        let ambient = u16::from_be_bytes([ambient_hi, ambient_lo]);

        Self {
            status: RangeStatus::from_device(status & 0x1F),
            distance_mm: u16::from_be_bytes([distance_hi, distance_lo]),
            signal_rate_kcps: signal.saturating_mul(8),
            ambient_rate_kcps: ambient.saturating_mul(8),
            signal_per_spad_kcps: per_spad(signal, spads),
            ambient_per_spad_kcps: per_spad(ambient, spads),
            spad_count: spads_hi,
        }
    }
}

/// The region of interest: the part of the 16 × 16 SPAD array that the sensor uses.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Roi {
    /// The width in SPADs, 4 to 16.
    pub width: u8,
    /// The height in SPADs, 4 to 16.
    pub height: u8,
}

impl Roi {
    /// The full array, the default after init.
    pub const FULL: Self = Self {
        width: 16,
        height: 16,
    };

    /// Returns `true` if both sides are 4 to 16 SPADs.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.width >= 4 && self.width <= 16 && self.height >= 4 && self.height <= 16
    }
}

/// The optical center of the SPAD array, the ROI center the ULD uses for a large ROI.
pub const OPTICAL_CENTER: u8 = 199;

/// When the interrupt fires, relative to the distance thresholds.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Window {
    /// The distance is below the low threshold.
    Below,
    /// The distance is above the high threshold.
    Above,
    /// The distance is outside the thresholds.
    Out,
    /// The distance is inside the thresholds.
    In,
}

impl Window {
    /// Returns the window bits of `SYSTEM__INTERRUPT_CONFIG_GPIO`.
    #[must_use]
    pub const fn bits(self) -> u8 {
        match self {
            Self::Below => 0,
            Self::Above => 1,
            Self::Out => 2,
            Self::In => 3,
        }
    }

    /// Returns the window of the low three bits, or `None` for "new sample ready" and the
    /// undocumented values.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0x07 {
            0 => Some(Self::Below),
            1 => Some(Self::Above),
            2 => Some(Self::Out),
            3 => Some(Self::In),
            _ => None,
        }
    }
}

/// An interrupt on a distance window instead of on every measurement.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Threshold {
    /// The low threshold in millimeters.
    pub low_mm: u16,
    /// The high threshold in millimeters.
    pub high_mm: u16,
    /// The window that fires the interrupt.
    pub window: Window,
    /// `true` to fire also when no target is found.
    pub on_no_target: bool,
}

/// The settings that [`init`](crate::Vl53l1x::init) writes after the default configuration.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// The pull-up level of the I²C and GPIO pins.
    pub io_voltage: IoVoltage,
    /// The distance mode.
    pub distance_mode: DistanceMode,
    /// The timing budget. [`TimingBudget::Ms15`] needs [`DistanceMode::Short`].
    pub timing_budget: TimingBudget,
    /// The time between two measurements in milliseconds. At least the timing budget.
    pub inter_measurement_ms: u16,
}

impl Default for Config {
    /// Long distance, 100 ms budget, a measurement every 100 ms, pull-ups at 2.8 V.
    fn default() -> Self {
        Self {
            io_voltage: IoVoltage::V2_8,
            distance_mode: DistanceMode::Long,
            timing_budget: TimingBudget::Ms100,
            inter_measurement_ms: 100,
        }
    }
}

impl Config {
    /// Returns `true` if the budget exists in the mode and fits into the period.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.timing_budget.macrop(self.distance_mode).is_some()
            && self.inter_measurement_ms >= self.timing_budget.millis()
    }
}
