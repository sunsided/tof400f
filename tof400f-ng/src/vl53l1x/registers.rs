//! The VL53L1X register addresses the ULD uses, and its default configuration.
//!
//! ST publishes no register map for the VL53L1X. The addresses and the configuration come
//! from the ULD (STSW-IMG009, as in ST's `stm32duino/VL53L1X`), © 2018 `STMicroelectronics`,
//! BSD 3-Clause license. See `docs/protocol.md` for the source.

/// `I2C_SLAVE__DEVICE_ADDRESS`: the 7-bit I²C address.
pub const I2C_SLAVE_DEVICE_ADDRESS: u16 = 0x0001;
/// `VHV_CONFIG__TIMEOUT_MACROP_LOOP_BOUND`.
pub const VHV_CONFIG_TIMEOUT_MACROP_LOOP_BOUND: u16 = 0x0008;
/// `VHV_CONFIG__INIT`: where the VHV search starts.
pub const VHV_CONFIG_INIT: u16 = 0x000B;
/// `ALGO__CROSSTALK_COMPENSATION_PLANE_OFFSET_KCPS`.
pub const XTALK_PLANE_OFFSET_KCPS: u16 = 0x0016;
/// `ALGO__CROSSTALK_COMPENSATION_X_PLANE_GRADIENT_KCPS`.
pub const XTALK_X_PLANE_GRADIENT_KCPS: u16 = 0x0018;
/// `ALGO__CROSSTALK_COMPENSATION_Y_PLANE_GRADIENT_KCPS`.
pub const XTALK_Y_PLANE_GRADIENT_KCPS: u16 = 0x001A;
/// `ALGO__PART_TO_PART_RANGE_OFFSET_MM`.
pub const PART_TO_PART_RANGE_OFFSET_MM: u16 = 0x001E;
/// `MM_CONFIG__INNER_OFFSET_MM`.
pub const MM_CONFIG_INNER_OFFSET_MM: u16 = 0x0020;
/// `MM_CONFIG__OUTER_OFFSET_MM`.
pub const MM_CONFIG_OUTER_OFFSET_MM: u16 = 0x0022;
/// The first register of [`DEFAULT_CONFIGURATION`].
pub const DEFAULT_CONFIGURATION_START: u16 = 0x002D;
/// `GPIO_HV_MUX__CTRL`: bit 4 is the inverted interrupt polarity.
pub const GPIO_HV_MUX_CTRL: u16 = 0x0030;
/// `GPIO__TIO_HV_STATUS`: bit 0 is the interrupt pin level.
pub const GPIO_TIO_HV_STATUS: u16 = 0x0031;
/// `SYSTEM__INTERRUPT_CONFIG_GPIO`.
pub const SYSTEM_INTERRUPT_CONFIG_GPIO: u16 = 0x0046;
/// `PHASECAL_CONFIG__TIMEOUT_MACROP`: `0x14` short, `0x0A` long distance mode.
pub const PHASECAL_CONFIG_TIMEOUT_MACROP: u16 = 0x004B;
/// `RANGE_CONFIG__TIMEOUT_MACROP_A_HI`.
pub const RANGE_CONFIG_TIMEOUT_MACROP_A: u16 = 0x005E;
/// `RANGE_CONFIG__VCSEL_PERIOD_A`.
pub const RANGE_CONFIG_VCSEL_PERIOD_A: u16 = 0x0060;
/// `RANGE_CONFIG__TIMEOUT_MACROP_B_HI`.
pub const RANGE_CONFIG_TIMEOUT_MACROP_B: u16 = 0x0061;
/// `RANGE_CONFIG__VCSEL_PERIOD_B`.
pub const RANGE_CONFIG_VCSEL_PERIOD_B: u16 = 0x0063;
/// `RANGE_CONFIG__SIGMA_THRESH`: millimeters, 2 fractional bits.
pub const RANGE_CONFIG_SIGMA_THRESH: u16 = 0x0064;
/// `RANGE_CONFIG__MIN_COUNT_RATE_RTN_LIMIT_MCPS`: 9.7 fixed point.
pub const RANGE_CONFIG_MIN_COUNT_RATE_RTN_LIMIT_MCPS: u16 = 0x0066;
/// `RANGE_CONFIG__VALID_PHASE_HIGH`.
pub const RANGE_CONFIG_VALID_PHASE_HIGH: u16 = 0x0069;
/// `SYSTEM__INTERMEASUREMENT_PERIOD`: 32 bits.
pub const SYSTEM_INTERMEASUREMENT_PERIOD: u16 = 0x006C;
/// `SYSTEM__THRESH_HIGH`.
pub const SYSTEM_THRESH_HIGH: u16 = 0x0072;
/// `SYSTEM__THRESH_LOW`.
pub const SYSTEM_THRESH_LOW: u16 = 0x0074;
/// `SD_CONFIG__WOI_SD0`.
pub const SD_CONFIG_WOI_SD0: u16 = 0x0078;
/// `SD_CONFIG__INITIAL_PHASE_SD0`.
pub const SD_CONFIG_INITIAL_PHASE_SD0: u16 = 0x007A;
/// `ROI_CONFIG__USER_ROI_CENTRE_SPAD`.
pub const ROI_CONFIG_USER_ROI_CENTRE_SPAD: u16 = 0x007F;
/// `ROI_CONFIG__USER_ROI_REQUESTED_GLOBAL_XY_SIZE`: height − 1 in bits 7:4, width − 1 in
/// bits 3:0.
pub const ROI_CONFIG_USER_ROI_REQUESTED_GLOBAL_XY_SIZE: u16 = 0x0080;
/// `SYSTEM__INTERRUPT_CLEAR`.
pub const SYSTEM_INTERRUPT_CLEAR: u16 = 0x0086;
/// `SYSTEM__MODE_START`: `0x40` continuous ranging, `0x00` stop.
pub const SYSTEM_MODE_START: u16 = 0x0087;
/// `RESULT__RANGE_STATUS`: the first byte of the 17-byte result block.
pub const RESULT_RANGE_STATUS: u16 = 0x0089;
/// `RESULT__OSC_CALIBRATE_VAL`.
pub const RESULT_OSC_CALIBRATE_VAL: u16 = 0x00DE;
/// `FIRMWARE__SYSTEM_STATUS`: bit 0 set once the sensor has booted.
pub const FIRMWARE_SYSTEM_STATUS: u16 = 0x00E5;
/// `IDENTIFICATION__MODEL_ID`: 16 bits, `0xEACC`.
pub const IDENTIFICATION_MODEL_ID: u16 = 0x010F;
/// `ROI_CONFIG__MODE_ROI_CENTRE_SPAD`: the ROI center in use.
pub const ROI_CONFIG_MODE_ROI_CENTRE_SPAD: u16 = 0x013E;

/// `SYSTEM__MODE_START` value for continuous ranging.
pub const MODE_START_CONTINUOUS: u8 = 0x40;

/// The ULD default configuration, written from `0x002D` to `0x0087` by `SensorInit`.
///
/// `0x002E` and `0x002F` select 1.8 V pull-ups here; the driver sets them from the
/// [`IoVoltage`](super::IoVoltage) of the config.
pub const DEFAULT_CONFIGURATION: [u8; 91] = [
    0x00, // 0x2D: fast mode plus off
    0x00, // 0x2E: I2C pull-ups at 1.8 V
    0x00, // 0x2F: GPIO pull-ups at 1.8 V
    0x01, // 0x30: interrupt active high
    0x02, // 0x31
    0x00, 0x02, 0x08, 0x00, 0x08, 0x10, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x0F, 0x00,
    0x00, 0x00, 0x00, 0x00, // 0x32 to 0x45
    0x20, // 0x46: interrupt on new sample ready
    0x0B, 0x00, 0x00, 0x02, 0x0A, 0x21, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0xC8, 0x00, 0x00,
    0x38, 0xFF, 0x01, 0x00, 0x08, 0x00, 0x00, 0x01, 0xCC, 0x0F, 0x01, 0xF1,
    0x0D, // 0x47 to 0x63
    0x01, 0x68, // 0x64: sigma threshold, 90 mm in 14.2
    0x00, 0x80, // 0x66: minimum count rate, 9.7
    0x08, 0xB8, 0x00, 0x00, // 0x68 to 0x6B
    0x00, 0x00, 0x0F, 0x89, // 0x6C: inter-measurement period
    0x00, 0x00, // 0x70
    0x00, 0x00, 0x00, 0x00, // 0x72: distance thresholds high and low
    0x00, 0x01, 0x0F, 0x0D, 0x0E, 0x0E, 0x00, 0x00, 0x02, // 0x76 to 0x7E
    0xC7, // 0x7F: ROI center
    0xFF, // 0x80: ROI 16 × 16
    0x9B, 0x00, 0x00, 0x00, 0x01, // 0x81 to 0x85
    0x00, // 0x86: clear interrupt
    0x00, // 0x87: ranging stopped
];
