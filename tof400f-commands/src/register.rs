//! One type per holding register (vendor manual §3.1.2).
//!
//! | Address  | Type                   | Access | Restart needed |
//! |----------|------------------------|--------|----------------|
//! | `0x0001` | [`Special`]            | write  | no             |
//! | `0x0002` | [`SlaveAddress`]       | read, write | no        |
//! | `0x0003` | [`BaudRate`]           | read, write | yes       |
//! | `0x0004` | [`RangeMode`]          | read, write | no        |
//! | `0x0005` | [`OutputPeriod`]       | read, write | no        |
//! | `0x0006` | [`LoadCalibration`]    | read, write | no        |
//! | `0x0007` | [`OffsetCorrection`]   | read, write | no        |
//! | `0x0008` | [`XtalkCorrection`]    | read, write | no        |
//! | `0x0009` | [`I2cPassthrough`]     | read, write | yes       |
//! | `0x0010` | [`Distance`]           | read   | no             |
//! | `0x0020` | [`OffsetCalibration`]  | write  | no             |
//! | `0x0021` | [`XtalkCalibration`]   | write  | no             |
//!
//! The vendor table shades the baud rate and the I²C register gray: the module uses a new
//! value only after a restart ([`Special::Reboot`] or a power cycle). The module stores
//! every setting in flash at once.

use hardware_commands::{ToBits, TryFromBits};

use crate::{Readable, Register, Writable};

/// A register word that is not a documented value of its register.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ValueError {
    /// The register address.
    pub register: u16,
    /// The word the module sent.
    pub value: u16,
}

impl core::fmt::Display for ValueError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "register 0x{:04X} holds 0x{:04X}, which is not a documented value",
            self.register, self.value
        )
    }
}

impl core::error::Error for ValueError {}

/// Implements [`Register`] for `$type` at `$address`.
macro_rules! register {
    ($type:ty, $address:expr) => {
        impl Register for $type {
            const ADDRESS: u16 = $address;
        }
    };
}

/// Defines a register that holds a plain 16-bit number, readable and writable.
macro_rules! word_register {
    ($(#[$meta:meta])* $type:ident, $address:expr) => {
        $(#[$meta])*
        #[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $type(pub u16);

        register!($type, $address);

        impl ToBits for $type {
            type Target = u16;

            #[inline]
            fn to_bits(&self) -> u16 {
                self.0
            }
        }

        impl TryFromBits<u16> for $type {
            type Error = ValueError;

            #[inline]
            fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
                Ok(Self(*value))
            }
        }

        impl Readable for $type {}
        impl Writable for $type {}
    };
}

/// Defines a register that holds `0` or `1`, readable and writable.
macro_rules! flag_register {
    ($(#[$meta:meta])* $type:ident, $address:expr) => {
        $(#[$meta])*
        #[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $type(pub bool);

        register!($type, $address);

        impl ToBits for $type {
            type Target = u16;

            #[inline]
            fn to_bits(&self) -> u16 {
                u16::from(self.0)
            }
        }

        impl TryFromBits<u16> for $type {
            type Error = ValueError;

            fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
                match *value {
                    0 => Ok(Self(false)),
                    1 => Ok(Self(true)),
                    value => Err(ValueError { register: $address, value }),
                }
            }
        }

        impl Readable for $type {}
        impl Writable for $type {}
    };
}

/// `0x0001`: the special register. A write runs a one-shot action.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Special {
    /// `0x0000`: tests the communication. The module only echoes the request.
    Ping,
    /// `0x1000`: restarts the module. Settings marked "restart needed" take effect.
    Reboot,
    /// `0xAA55`: restores the factory settings.
    RestoreDefaults,
}

register!(Special, 0x0001);

impl ToBits for Special {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        match self {
            Self::Ping => 0x0000,
            Self::Reboot => 0x1000,
            Self::RestoreDefaults => 0xAA55,
        }
    }
}

impl Writable for Special {}

/// `0x0002`: the Modbus slave address of the module, `1` to `247`.
///
/// Address `0` is the broadcast address: every module acts on it and none answers. The
/// module reads it as "broadcast" (vendor table), so this type does not accept it. Modbus
/// reserves `248` to `255`.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct SlaveAddress(u8);

impl SlaveAddress {
    /// The factory address, `1`.
    pub const DEFAULT: Self = Self(1);
    /// The smallest unicast address.
    pub const MIN: u8 = 1;
    /// The largest unicast address.
    pub const MAX: u8 = 247;

    /// Creates the address, or returns `None` outside [`MIN`](Self::MIN)..=[`MAX`](Self::MAX).
    #[must_use]
    pub const fn new(address: u8) -> Option<Self> {
        if address >= Self::MIN && address <= Self::MAX {
            Some(Self(address))
        } else {
            None
        }
    }

    /// Returns the address byte.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for SlaveAddress {
    fn default() -> Self {
        Self::DEFAULT
    }
}

register!(SlaveAddress, 0x0002);

impl ToBits for SlaveAddress {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        u16::from(self.0)
    }
}

impl TryFromBits<u16> for SlaveAddress {
    type Error = ValueError;

    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        u8::try_from(*value)
            .ok()
            .and_then(Self::new)
            .ok_or(ValueError {
                register: Self::ADDRESS,
                value: *value,
            })
    }
}

impl Readable for SlaveAddress {}
impl Writable for SlaveAddress {}

/// `0x0003`: the UART baud rate. Takes effect after a restart.
///
/// The module reads `1` as 38400, `2` as 9600 and every other word as 115200. This type
/// writes `0` for 115200: the vendor PC tool documents "baud rate 0" as the default.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BaudRate {
    /// 115200 baud, the factory setting.
    #[default]
    Baud115200,
    /// 38400 baud.
    Baud38400,
    /// 9600 baud.
    Baud9600,
}

impl BaudRate {
    /// Returns the rate in bits per second.
    #[must_use]
    pub const fn bits_per_second(self) -> u32 {
        match self {
            Self::Baud115200 => 115_200,
            Self::Baud38400 => 38_400,
            Self::Baud9600 => 9_600,
        }
    }
}

register!(BaudRate, 0x0003);

impl ToBits for BaudRate {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        match self {
            Self::Baud115200 => 0,
            Self::Baud38400 => 1,
            Self::Baud9600 => 2,
        }
    }
}

impl TryFromBits<u16> for BaudRate {
    type Error = ValueError;

    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        Ok(match *value {
            1 => Self::Baud38400,
            2 => Self::Baud9600,
            _ => Self::Baud115200,
        })
    }
}

impl Readable for BaudRate {}
impl Writable for BaudRate {}

/// `0x0004`: the ranging mode.
///
/// The vendor tables (§1 and §3.1.2) give `0` as high precision and `1` as long distance.
/// The captions of the example `01 06 00 04 00 01` call `1` "high precision". This type
/// follows the tables; see `docs/protocol.md`.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum RangeMode {
    /// `0`: high precision, about 30 ms per measurement, up to 1.3 m. The factory setting.
    #[default]
    HighPrecision,
    /// `1`: long distance, about 200 ms per measurement, up to 4 m.
    LongDistance,
}

register!(RangeMode, 0x0004);

impl ToBits for RangeMode {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        match self {
            Self::HighPrecision => 0,
            Self::LongDistance => 1,
        }
    }
}

impl TryFromBits<u16> for RangeMode {
    type Error = ValueError;

    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        match *value {
            0 => Ok(Self::HighPrecision),
            1 => Ok(Self::LongDistance),
            value => Err(ValueError {
                register: Self::ADDRESS,
                value,
            }),
        }
    }
}

impl Readable for RangeMode {}
impl Writable for RangeMode {}

/// `0x0005`: the period of the unrequested distance output, in milliseconds.
///
/// `0` turns the output off (the factory setting). Otherwise the module sends a frame like
/// a reply to a read of [`Distance`] every period, without a request.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OutputPeriod {
    /// The period in milliseconds; `0` is off.
    pub millis: u16,
}

impl OutputPeriod {
    /// No unrequested output.
    pub const OFF: Self = Self { millis: 0 };

    /// Returns `true` if the module sends unrequested output.
    #[must_use]
    pub const fn is_on(self) -> bool {
        self.millis != 0
    }
}

register!(OutputPeriod, 0x0005);

impl ToBits for OutputPeriod {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        self.millis
    }
}

impl TryFromBits<u16> for OutputPeriod {
    type Error = ValueError;

    #[inline]
    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        Ok(Self { millis: *value })
    }
}

impl Readable for OutputPeriod {}
impl Writable for OutputPeriod {}

flag_register!(
    /// `0x0006`: `true` makes the module load the stored offset and crosstalk corrections.
    LoadCalibration,
    0x0006
);

/// `0x0007`: the stored offset correction, a signed word.
///
/// The vendor manual gives no unit or format. A calibrated module read `0xFFE5`, −27;
/// the unit is probably millimeters, as for the VL53L1X offset.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OffsetCorrection(pub i16);

register!(OffsetCorrection, 0x0007);

impl ToBits for OffsetCorrection {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        u16::from_be_bytes(self.0.to_be_bytes())
    }
}

impl TryFromBits<u16> for OffsetCorrection {
    type Error = ValueError;

    #[inline]
    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        Ok(Self(i16::from_be_bytes(value.to_be_bytes())))
    }
}

impl Readable for OffsetCorrection {}
impl Writable for OffsetCorrection {}

word_register!(
    /// `0x0008`: the stored crosstalk correction.
    ///
    /// The vendor manual gives no unit or format.
    XtalkCorrection,
    0x0008
);

flag_register!(
    /// `0x0009`: `true` makes the MCU release the I²C pins after a restart.
    ///
    /// SDA and SCL then connect directly to the VL53L1X (10 kΩ pull-ups on the module).
    /// Drive the sensor with the `Vl53l1x` driver of the `tof400f-ng` crate. Write `false`
    /// over the UART and restart to give the pins back to the MCU.
    I2cPassthrough,
    0x0009
);

/// `0x0010`: the last measured distance. Read only.
///
/// The module reports `0xFFFF` when it has no valid measurement, for example when a target
/// is too close or moves into view. Seen on a module; the manual does not document it.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Distance {
    /// A valid measurement, in millimeters.
    Millimeters(u16),
    /// No valid measurement (`0xFFFF`).
    Invalid,
}

impl Distance {
    /// The word the module reports for [`Distance::Invalid`].
    pub const INVALID_WORD: u16 = 0xFFFF;

    /// Returns the distance in millimeters, or `None` for [`Distance::Invalid`].
    #[must_use]
    pub const fn millimeters(self) -> Option<u16> {
        match self {
            Self::Millimeters(millimeters) => Some(millimeters),
            Self::Invalid => None,
        }
    }

    /// Decodes a word of register `0x0010`.
    #[must_use]
    pub const fn from_word(word: u16) -> Self {
        match word {
            Self::INVALID_WORD => Self::Invalid,
            millimeters => Self::Millimeters(millimeters),
        }
    }
}

register!(Distance, 0x0010);

impl TryFromBits<u16> for Distance {
    type Error = ValueError;

    #[inline]
    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        Ok(Self::from_word(*value))
    }
}

impl Readable for Distance {}

/// `0x0020`: starts an offset calibration against a target at a known distance. Write only.
///
/// Place a white target (88 % reflectance) in the dark at the distance, then write it. The
/// vendor recommends 5 cm in the register table and 10 cm in the PC tool section. The
/// manual does not give the unit; the PC tool takes centimeters. The module is calibrated
/// at the factory.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OffsetCalibration(pub u16);

register!(OffsetCalibration, 0x0020);

impl ToBits for OffsetCalibration {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        self.0
    }
}

impl Writable for OffsetCalibration {}

/// `0x0021`: starts a crosstalk calibration against a target at a known distance. Write
/// only.
///
/// Use it after a change of the cover window. The vendor recommends a gray target (17 %
/// reflectance). The unit is the same as for [`OffsetCalibration`].
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct XtalkCalibration(pub u16);

register!(XtalkCalibration, 0x0021);

impl ToBits for XtalkCalibration {
    type Target = u16;

    #[inline]
    fn to_bits(&self) -> u16 {
        self.0
    }
}

impl Writable for XtalkCalibration {}
