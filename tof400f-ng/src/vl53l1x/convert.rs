//! Conversions between register words and physical units, from the ULD, with checked
//! arithmetic.

/// The smallest offset the part-to-part offset register holds, in millimeters.
pub const MIN_OFFSET_MM: i16 = -1024;

/// The largest offset the part-to-part offset register holds, in millimeters.
pub const MAX_OFFSET_MM: i16 = 1023;

/// Returns the `ALGO__PART_TO_PART_RANGE_OFFSET_MM` word of `offset_mm` (signed, 2
/// fractional bits), or `None` outside [`MIN_OFFSET_MM`]..=[`MAX_OFFSET_MM`].
#[must_use]
pub fn offset_word(offset_mm: i16) -> Option<u16> {
    if !(MIN_OFFSET_MM..=MAX_OFFSET_MM).contains(&offset_mm) {
        return None;
    }

    offset_mm
        .checked_mul(4)
        .map(|quarters| u16::from_be_bytes(quarters.to_be_bytes()))
}

/// Returns the offset in millimeters of an `ALGO__PART_TO_PART_RANGE_OFFSET_MM` word.
///
/// The word is a 13-bit signed value with 2 fractional bits. Like the ULD, this shifts the
/// sign bit to bit 15 and divides by 32, so negative offsets keep their sign.
#[must_use]
pub fn offset_mm(word: u16) -> i16 {
    let aligned = i16::from_be_bytes(word.wrapping_shl(3).to_be_bytes());

    aligned.checked_div(32).unwrap_or_default()
}

/// Returns the `ALGO__CROSSTALK_COMPENSATION_PLANE_OFFSET_KCPS` word (kcps, 9 fractional
/// bits) of a crosstalk in counts per second.
#[must_use]
pub fn xtalk_word(cps: u16) -> u16 {
    let word = u32::from(cps).saturating_mul(512).checked_div(1000);

    word.and_then(|word| u16::try_from(word).ok())
        .unwrap_or(u16::MAX)
}

/// Returns the crosstalk in counts per second of a plane offset word, saturated at
/// `u16::MAX`. The ULD truncates large values instead.
#[must_use]
pub fn xtalk_cps(word: u16) -> u16 {
    let cps = u32::from(word).saturating_mul(1000).checked_shr(9);

    cps.and_then(|cps| u16::try_from(cps).ok())
        .unwrap_or(u16::MAX)
}

/// Returns the `SYSTEM__INTERMEASUREMENT_PERIOD` word of a period of `millis`.
///
/// `osc_calibrate` is `RESULT__OSC_CALIBRATE_VAL`; the ULD uses its low 10 bits and a
/// factor of 1.075. The arithmetic is 64-bit: the ULD multiplies in 16 bits.
#[must_use]
pub fn inter_measurement_word(osc_calibrate: u16, millis: u16) -> u32 {
    let pll = u64::from(osc_calibrate & 0x03FF);
    let word = pll
        .saturating_mul(u64::from(millis))
        .saturating_mul(1075)
        .checked_div(1000)
        .unwrap_or_default();

    u32::try_from(word).unwrap_or(u32::MAX)
}

/// Returns the period in milliseconds of a `SYSTEM__INTERMEASUREMENT_PERIOD` word, with
/// the ULD factor of 1.065. Returns `0` if the oscillator value is `0`.
#[must_use]
pub fn inter_measurement_ms(osc_calibrate: u16, word: u32) -> u16 {
    let pll = u64::from(osc_calibrate & 0x03FF);
    let millis = u64::from(word)
        .saturating_mul(1000)
        .checked_div(pll.saturating_mul(1065))
        .unwrap_or_default();

    u16::try_from(millis).unwrap_or(u16::MAX)
}

/// Returns a rate per SPAD in kcps: `2000 × rate / spads`, as the ULD.
///
/// `rate` is the raw rate word, `spads` the raw `RESULT__DSS_ACTUAL_EFFECTIVE_SPADS_SD0`
/// word (8.8 fixed point). Returns `0` for zero SPADs; the ULD divides by zero.
#[must_use]
pub fn per_spad(rate: u16, spads: u16) -> u16 {
    let value = u32::from(rate)
        .saturating_mul(2000)
        .checked_div(u32::from(spads))
        .unwrap_or_default();

    u16::try_from(value).unwrap_or(u16::MAX)
}

/// Returns the crosstalk plane offset word of a crosstalk calibration.
///
/// The ULD formula is `512 × rate × (1 − distance / target) / spads`, with the averages
/// of the calibration samples: `rate` in kcps, `distance` and `target` in millimeters.
/// A measured distance beyond the target gives `0`; the ULD casts the negative float to
/// an integer, which C leaves undefined. Zero SPADs or a zero target give `0`.
#[must_use]
pub fn xtalk_calibration_word(rate_kcps: u32, distance_mm: u32, target_mm: u16, spads: u32) -> u16 {
    let target = u64::from(target_mm);
    let shortfall = target.saturating_sub(u64::from(distance_mm));
    let word = 512_u64
        .saturating_mul(u64::from(rate_kcps))
        .saturating_mul(shortfall)
        .checked_div(target.saturating_mul(u64::from(spads)))
        .unwrap_or_default();

    u16::try_from(word).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test: offsets round-trip, negative ones included; the ULD port `vl53l1x-uld` loses
    /// the sign.
    #[test]
    fn offset_round_trips() {
        for mm in [MIN_OFFSET_MM, -100, -1, 0, 1, 37, MAX_OFFSET_MM] {
            let word = offset_word(mm).unwrap();
            assert_eq!(offset_mm(word), mm, "offset {mm} mm");
        }

        assert_eq!(offset_word(MAX_OFFSET_MM + 1), None, "too large");
        assert_eq!(offset_word(MIN_OFFSET_MM - 1), None, "too small");
    }

    /// Test: the inter-measurement period does not overflow where the ULD's 16-bit product
    /// does, and converts back within rounding.
    #[test]
    fn inter_measurement_is_wide() {
        let word = inter_measurement_word(0x03FF, 10_000);
        assert_eq!(word, 10_997_250, "1023 × 10000 × 1.075");
        assert_eq!(
            inter_measurement_ms(0x03FF, word),
            10_093,
            "back with 1.065"
        );
        assert_eq!(inter_measurement_ms(0, word), 0, "no oscillator value");
    }

    /// Test: crosstalk words saturate instead of wrapping.
    #[test]
    fn xtalk_saturates() {
        assert_eq!(xtalk_word(1000), 512, "1000 cps");
        assert_eq!(xtalk_cps(512), 1000, "back");
        assert_eq!(xtalk_cps(u16::MAX), u16::MAX, "saturates");
        assert_eq!(
            xtalk_calibration_word(100, 200, 100, 10),
            0,
            "beyond the target"
        );
        assert_eq!(xtalk_calibration_word(100, 50, 100, 0), 0, "no SPADs");
        assert_eq!(xtalk_calibration_word(160, 50, 100, 8), 5120, "ULD formula");
    }

    /// Test: the per-SPAD rate divides by the 8.8 SPAD word and survives zero SPADs.
    #[test]
    fn per_spad_rate() {
        assert_eq!(per_spad(100, 0x1000), 48, "2000 × 100 / 4096");
        assert_eq!(per_spad(100, 0), 0, "no SPADs");
    }
}
