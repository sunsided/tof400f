//! Offset calibration over the UART, against a target at a distance the user types.
//!
//! The module's own calibration command (`0x0020`) has no documented unit, so this step
//! does not use it. It measures the target instead, and corrects the stored offset
//! (`0x0007`) by the mean error. The module adds the offset to every distance (as the
//! VL53L1X does), so `new offset = old offset + (target - mean)`. The step checks the
//! result after a restart, and writes the old offset back if the error is still too large.
//!
//! ```mermaid
//! flowchart TD
//!     ask[read target distance] --> measure[mean of the readings]
//!     measure --> confirm{user confirms?}
//!     confirm -- no --> done[unchanged]
//!     confirm -- yes --> write[write offset, load calibration, restart]
//!     write --> verify{error within the tolerance?}
//!     verify -- yes --> kept[keep]
//!     verify -- no --> restore[write old offset, restart]
//! ```

use tof400f_ng::commands::{Distance, LoadCalibration, OffsetCorrection, Special};

use crate::{Module, Report, console, info, println, sleep_ms, wait_key};

/// The target distance when the user only presses Enter, in millimeters.
const DEFAULT_TARGET_MM: u16 = 100;

/// The number of valid readings that make one mean.
const SAMPLES: u16 = 16;

/// The time between two readings, in milliseconds. Longer than the 200 ms the module
/// takes per measurement in long distance mode, so each reading is a new measurement.
const SAMPLE_INTERVAL_MS: u32 = 250;

/// The largest error after the calibration that keeps the new offset, in millimeters.
const TOLERANCE_MM: i32 = 5;

/// The offset range of the VL53L1X, in millimeters.
const OFFSET_RANGE: core::ops::RangeInclusive<i32> = -1024..=1023;

/// Asks for the target distance, measures, and writes a corrected offset after the user
/// confirms. Restores the old offset if the result does not hold.
pub fn run(module: &mut Module, report: &mut Report) {
    println!("Offset calibration");
    println!("Put a flat, light target square to the sensor, in the dark if you can.");
    let target = read_target();

    let Ok(OffsetCorrection(old)) = module.read::<OffsetCorrection>() else {
        report.check("read offset correction", false, &"no answer");
        return;
    };

    let Some(mean) = mean_distance(module) else {
        report.check("measure the target", false, &"too few valid readings");
        return;
    };

    let error = i32::from(target) - mean;
    let new = i32::from(old) + error;
    info("target, mean, error (mm)", &(target, mean, error));

    let Some(new) = i16::try_from(new)
        .ok()
        .filter(|_| OFFSET_RANGE.contains(&new))
    else {
        report.check("new offset in range", false, &new);
        return;
    };

    println!("Write offset {new} mm (now {old} mm) to the module's flash? y/n");

    if wait_key() != b'y' {
        println!("Unchanged.");
        return;
    }

    apply(module, new);
    verify(module, report, target, old);
}

/// Reads the target distance in millimeters from the terminal, with echo. Enter alone
/// gives [`DEFAULT_TARGET_MM`].
fn read_target() -> u16 {
    console::print(format_args!(
        "Target distance in mm (Enter = {DEFAULT_TARGET_MM}): "
    ));
    let mut value: u16 = 0;
    let mut digits = 0;

    loop {
        match wait_key() {
            b'\r' | b'\n' => break,
            key @ b'0'..=b'9' if digits < 4 => {
                value = value * 10 + u16::from(key - b'0');
                digits += 1;
                console::print(format_args!("{}", char::from(key)));
            }
            _ => {}
        }
    }

    println!();

    if digits == 0 {
        DEFAULT_TARGET_MM
    } else {
        value
    }
}

/// Returns the mean of [`SAMPLES`] valid distances, or `None` if too many reads fail.
fn mean_distance(module: &mut Module) -> Option<i32> {
    let mut sum = 0_i32;
    let mut valid = 0_u16;

    for _ in 0..SAMPLES * 2 {
        if let Ok(Distance::Millimeters(millimeters)) = module.distance() {
            sum += i32::from(millimeters);
            valid += 1;
        }

        if valid == SAMPLES {
            return Some(sum / i32::from(SAMPLES));
        }

        sleep_ms(SAMPLE_INTERVAL_MS);
    }

    None
}

/// Writes the offset, turns on loading it, and restarts the module so it applies.
fn apply(module: &mut Module, offset: i16) {
    info("write offset", &module.write(OffsetCorrection(offset)));
    info("load calibration", &module.write(LoadCalibration(true)));
    restart(module);
}

/// Restarts the module and waits until it measures again.
fn restart(module: &mut Module) {
    info("reboot", &module.write(Special::Reboot));
    sleep_ms(1_000);
}

/// Measures again and keeps the new offset only if the error is within [`TOLERANCE_MM`];
/// writes `old` back otherwise.
fn verify(module: &mut Module, report: &mut Report, target: u16, old: i16) {
    let mean = mean_distance(module);
    let error = mean.map(|mean| i32::from(target) - mean);
    let holds = error.is_some_and(|error| error.abs() <= TOLERANCE_MM);
    report.check(
        "distance after calibration (mean, error)",
        holds,
        &(mean, error),
    );

    if !holds {
        apply(module, old);
        info("old offset restored", &module.read::<OffsetCorrection>());
    }
}
