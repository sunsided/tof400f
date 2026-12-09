//! The I²C driver body, shared by the blocking and the async driver.
//!
//! [`define_vl53l1x_driver!`] expands once with plain functions on `embedded-hal` and once
//! with `async` functions on `embedded-hal-async`, inserting `.await` after every bus and
//! delay access. Conversions live outside the macro, in [`super::convert`].

/// The default time the driver waits for the sensor, in milliseconds.
///
/// Longer than the longest timing budget (500 ms) plus the boot time.
pub const DEFAULT_TIMEOUT_MS: u32 = 1_000;

/// The time between two polls of the sensor, in microseconds.
pub(crate) const POLL_INTERVAL_US: u32 = 1_000;

/// Defines the I²C driver struct and its methods.
///
/// `$i2c` is the I²C trait, `$delay` the delay trait, `$($async)?` is empty or `async`,
/// and `$($await)*` is empty or `.await`.
macro_rules! define_vl53l1x_driver {
    ($i2c:path, $delay:path, [$($async:tt)?], [$($await:tt)*]) => {
        use $crate::vl53l1x::driver::{DEFAULT_TIMEOUT_MS, POLL_INTERVAL_US};
        use $crate::vl53l1x::registers as reg;
        use $crate::vl53l1x::{
            self as v, Config, DistanceMode, Error, IoVoltage, Measurement, Polarity, Roi,
            Threshold, TimingBudget, Window, CALIBRATION_SAMPLES, DEFAULT_ADDRESS,
            OPTICAL_CENTER,
        };

        /// VL53L1X driver on I²C bus `I` with delay `D`, after ST's Ultra Lite Driver.
        ///
        /// On the TOF400F, write [`I2cPassthrough`](tof400f_commands::I2cPassthrough) over
        /// the UART and restart the module first; then the I²C pins reach the sensor.
        ///
        /// ```mermaid
        /// stateDiagram-v2
        ///     [*] --> Booted: wait_booted
        ///     Booted --> Idle: init(config)
        ///     Idle --> Ranging: start_ranging
        ///     Ranging --> Ranging: read_measurement
        ///     Ranging --> Idle: stop_ranging
        ///     Idle --> Idle: calibrate_offset / calibrate_xtalk
        /// ```
        ///
        /// Every wait for the sensor ends after the timeout with [`Error::Timeout`].
        #[derive(Debug)]
        pub struct Vl53l1x<I, D> {
            /// The I²C bus.
            i2c: I,
            /// The delay the driver sleeps on between polls.
            delay: D,
            /// The 7-bit I²C address of the sensor.
            address: u8,
            /// The time to wait for the sensor, in milliseconds.
            timeout_ms: u32,
        }

        impl<I, D> Vl53l1x<I, D>
        where
            I: $i2c,
            D: $delay,
        {
            /// Creates the driver for the power-on address `0x29`. Performs no bus access.
            pub const fn new(i2c: I, delay: D) -> Self {
                Self::with_address(i2c, delay, DEFAULT_ADDRESS)
            }

            /// Creates the driver for the sensor at the 7-bit `address`. Performs no bus
            /// access.
            pub const fn with_address(i2c: I, delay: D, address: u8) -> Self {
                Self {
                    i2c,
                    delay,
                    address,
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                }
            }

            /// Consumes the driver and returns the bus and the delay.
            pub fn release(self) -> (I, D) {
                (self.i2c, self.delay)
            }

            /// Returns the 7-bit I²C address the driver talks to.
            pub const fn address(&self) -> u8 {
                self.address
            }

            /// Sets the time to wait for the sensor, in milliseconds.
            pub const fn set_timeout_ms(&mut self, timeout_ms: u32) {
                self.timeout_ms = timeout_ms;
            }

            /// Reads the model ID; [`MODEL_ID`](v::MODEL_ID) for a VL53L1X.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn sensor_id(&mut self) -> Result<u16, Error<I::Error>> {
                self.read_u16(reg::IDENTIFICATION_MODEL_ID)$($await)*
            }

            /// Returns `true` once the sensor firmware has booted.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn is_booted(&mut self) -> Result<bool, Error<I::Error>> {
                Ok(self.read_u8(reg::FIRMWARE_SYSTEM_STATUS)$($await)*? & 0x01 != 0)
            }

            /// Waits until the sensor firmware has booted.
            ///
            /// The sensor does not acknowledge its address during boot, so bus errors in
            /// that time count as "not booted".
            ///
            /// # Errors
            ///
            /// [`Error::Timeout`] if the sensor does not boot in time; then the last bus
            /// error is lost.
            pub $($async)? fn wait_booted(&mut self) -> Result<(), Error<I::Error>> {
                let mut polls = self.poll_budget();

                loop {
                    if let Ok(true) = self.is_booted()$($await)* {
                        return Ok(());
                    }

                    self.sleep(&mut polls)$($await)*?;
                }
            }

            /// Initializes the sensor as the ULD `SensorInit`, then applies `config`.
            ///
            /// Writes the default configuration, runs one measurement for the VHV
            /// calibration, and sets the distance mode, timing budget and inter-measurement
            /// period. Ranging is stopped afterwards.
            ///
            /// # Errors
            ///
            /// - [`Error::InvalidArgument`] if `config` is not
            ///   [`valid`](Config::is_valid). Nothing is written.
            /// - [`Error::Timeout`] if the sensor does not boot or measure in time.
            /// - [`Error::I2c`] on a bus error.
            pub $($async)? fn init(&mut self, config: &Config) -> Result<(), Error<I::Error>> {
                if !config.is_valid() {
                    return Err(Error::InvalidArgument);
                }

                self.wait_booted()$($await)*?;
                self.write_default_configuration(config.io_voltage)$($await)*?;
                self.run_vhv_measurement()$($await)*?;
                self.set_distance_mode(config.distance_mode)$($await)*?;
                self.set_timing_budget(config.timing_budget)$($await)*?;
                self.set_inter_measurement_ms(config.inter_measurement_ms)$($await)*
            }

            /// Starts continuous ranging.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn start_ranging(&mut self) -> Result<(), Error<I::Error>> {
                self.clear_interrupt()$($await)*?;
                self.write_u8(reg::SYSTEM_MODE_START, reg::MODE_START_CONTINUOUS)$($await)*
            }

            /// Stops ranging.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn stop_ranging(&mut self) -> Result<(), Error<I::Error>> {
                self.write_u8(reg::SYSTEM_MODE_START, 0x00)$($await)*
            }

            /// Returns `true` if a measurement is ready.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn is_data_ready(&mut self) -> Result<bool, Error<I::Error>> {
                let active_level = match self.interrupt_polarity()$($await)*? {
                    Polarity::ActiveHigh => 1,
                    Polarity::ActiveLow => 0,
                };
                let level = self.read_u8(reg::GPIO_TIO_HV_STATUS)$($await)*? & 0x01;

                Ok(level == active_level)
            }

            /// Waits until a measurement is ready.
            ///
            /// # Errors
            ///
            /// [`Error::Timeout`] if none is ready in time, [`Error::I2c`] on a bus error.
            pub $($async)? fn wait_data_ready(&mut self) -> Result<(), Error<I::Error>> {
                let mut polls = self.poll_budget();

                while !self.is_data_ready()$($await)*? {
                    self.sleep(&mut polls)$($await)*?;
                }

                Ok(())
            }

            /// Clears the interrupt, so the sensor reports the next measurement.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn clear_interrupt(&mut self) -> Result<(), Error<I::Error>> {
                self.write_u8(reg::SYSTEM_INTERRUPT_CLEAR, 0x01)$($await)*
            }

            /// Reads the current measurement in one transfer. Does not wait and does not
            /// clear the interrupt.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn measurement(&mut self) -> Result<Measurement, Error<I::Error>> {
                let mut block = [0; 17];
                self.read_bytes(reg::RESULT_RANGE_STATUS, &mut block)$($await)*?;

                Ok(Measurement::from_result_block(&block))
            }

            /// Waits for the next measurement, reads it and clears the interrupt.
            ///
            /// Needs [`start_ranging`](Self::start_ranging) first. Check
            /// [`Measurement::status`] before you use the distance.
            ///
            /// # Errors
            ///
            /// As [`wait_data_ready`](Self::wait_data_ready).
            pub $($async)? fn read_measurement(&mut self) -> Result<Measurement, Error<I::Error>> {
                self.wait_data_ready()$($await)*?;
                let measurement = self.measurement()$($await)*?;
                self.clear_interrupt()$($await)*?;

                Ok(measurement)
            }

            /// Reads the distance mode.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error, [`Error::UnknownDistanceMode`] if the sensor
            /// is not initialized.
            pub $($async)? fn distance_mode(&mut self) -> Result<DistanceMode, Error<I::Error>> {
                match self.read_u8(reg::PHASECAL_CONFIG_TIMEOUT_MACROP)$($await)*? {
                    0x14 => Ok(DistanceMode::Short),
                    0x0A => Ok(DistanceMode::Long),
                    other => Err(Error::UnknownDistanceMode(other)),
                }
            }

            /// Sets the distance mode and keeps the timing budget.
            ///
            /// # Errors
            ///
            /// - [`Error::InvalidArgument`] for [`DistanceMode::Long`] with a 15 ms budget.
            ///   Nothing is written.
            /// - As [`timing_budget`](Self::timing_budget).
            pub $($async)? fn set_distance_mode(&mut self, mode: DistanceMode) -> Result<(), Error<I::Error>> {
                let budget = self.timing_budget()$($await)*?;
                let (macrop_a, macrop_b) = budget.macrop(mode).ok_or(Error::InvalidArgument)?;
                let (phasecal, vcsel_a, vcsel_b, phase_high, woi, initial_phase) = match mode {
                    DistanceMode::Short => (0x14, 0x07, 0x05, 0x38, 0x0705, 0x0606),
                    DistanceMode::Long => (0x0A, 0x0F, 0x0D, 0xB8, 0x0F0D, 0x0E0E),
                };

                self.write_u8(reg::PHASECAL_CONFIG_TIMEOUT_MACROP, phasecal)$($await)*?;
                self.write_u8(reg::RANGE_CONFIG_VCSEL_PERIOD_A, vcsel_a)$($await)*?;
                self.write_u8(reg::RANGE_CONFIG_VCSEL_PERIOD_B, vcsel_b)$($await)*?;
                self.write_u8(reg::RANGE_CONFIG_VALID_PHASE_HIGH, phase_high)$($await)*?;
                self.write_u16(reg::SD_CONFIG_WOI_SD0, woi)$($await)*?;
                self.write_u16(reg::SD_CONFIG_INITIAL_PHASE_SD0, initial_phase)$($await)*?;
                self.write_u16(reg::RANGE_CONFIG_TIMEOUT_MACROP_A, macrop_a)$($await)*?;
                self.write_u16(reg::RANGE_CONFIG_TIMEOUT_MACROP_B, macrop_b)$($await)*
            }

            /// Reads the timing budget.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error, [`Error::UnknownTimingBudget`] if the register
            /// holds no ULD value.
            pub $($async)? fn timing_budget(&mut self) -> Result<TimingBudget, Error<I::Error>> {
                let word = self.read_u16(reg::RANGE_CONFIG_TIMEOUT_MACROP_A)$($await)*?;

                TimingBudget::from_macrop_a(word).ok_or(Error::UnknownTimingBudget(word))
            }

            /// Sets the timing budget for the current distance mode.
            ///
            /// # Errors
            ///
            /// - [`Error::InvalidArgument`] for 15 ms in long distance mode.
            /// - As [`distance_mode`](Self::distance_mode).
            pub $($async)? fn set_timing_budget(&mut self, budget: TimingBudget) -> Result<(), Error<I::Error>> {
                let mode = self.distance_mode()$($await)*?;
                let (macrop_a, macrop_b) = budget.macrop(mode).ok_or(Error::InvalidArgument)?;

                self.write_u16(reg::RANGE_CONFIG_TIMEOUT_MACROP_A, macrop_a)$($await)*?;
                self.write_u16(reg::RANGE_CONFIG_TIMEOUT_MACROP_B, macrop_b)$($await)*
            }

            /// Reads the time between two measurements in milliseconds.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn inter_measurement_ms(&mut self) -> Result<u16, Error<I::Error>> {
                let word = self.read_u32(reg::SYSTEM_INTERMEASUREMENT_PERIOD)$($await)*?;
                let osc = self.read_u16(reg::RESULT_OSC_CALIBRATE_VAL)$($await)*?;

                Ok(v::inter_measurement_ms(osc, word))
            }

            /// Sets the time between two measurements in milliseconds. Use at least the
            /// timing budget.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_inter_measurement_ms(&mut self, millis: u16) -> Result<(), Error<I::Error>> {
                let osc = self.read_u16(reg::RESULT_OSC_CALIBRATE_VAL)$($await)*?;
                let word = v::inter_measurement_word(osc, millis);

                self.write_bytes(reg::SYSTEM_INTERMEASUREMENT_PERIOD, &word.to_be_bytes())$($await)*
            }

            /// Reads the interrupt polarity.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn interrupt_polarity(&mut self) -> Result<Polarity, Error<I::Error>> {
                let mux = self.read_u8(reg::GPIO_HV_MUX_CTRL)$($await)*?;

                Ok(if mux & 0x10 == 0 { Polarity::ActiveHigh } else { Polarity::ActiveLow })
            }

            /// Sets the interrupt polarity.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_interrupt_polarity(&mut self, polarity: Polarity) -> Result<(), Error<I::Error>> {
                let mux = self.read_u8(reg::GPIO_HV_MUX_CTRL)$($await)*? & 0xEF;
                let bit = match polarity {
                    Polarity::ActiveHigh => 0x00,
                    Polarity::ActiveLow => 0x10,
                };

                self.write_u8(reg::GPIO_HV_MUX_CTRL, mux | bit)$($await)*
            }

            /// Reads the offset correction in millimeters.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn offset_mm(&mut self) -> Result<i16, Error<I::Error>> {
                let word = self.read_u16(reg::PART_TO_PART_RANGE_OFFSET_MM)$($await)*?;

                Ok(v::offset_mm(word))
            }

            /// Sets the offset correction in millimeters, −1024 to 1023.
            ///
            /// # Errors
            ///
            /// [`Error::InvalidArgument`] outside the range (nothing is written),
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_offset_mm(&mut self, offset_mm: i16) -> Result<(), Error<I::Error>> {
                let word = v::offset_word(offset_mm).ok_or(Error::InvalidArgument)?;

                self.write_u16(reg::PART_TO_PART_RANGE_OFFSET_MM, word)$($await)*?;
                self.write_u16(reg::MM_CONFIG_INNER_OFFSET_MM, 0)$($await)*?;
                self.write_u16(reg::MM_CONFIG_OUTER_OFFSET_MM, 0)$($await)*
            }

            /// Reads the crosstalk correction in counts per second.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn xtalk_cps(&mut self) -> Result<u16, Error<I::Error>> {
                let word = self.read_u16(reg::XTALK_PLANE_OFFSET_KCPS)$($await)*?;

                Ok(v::xtalk_cps(word))
            }

            /// Sets the crosstalk correction in counts per second.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_xtalk_cps(&mut self, cps: u16) -> Result<(), Error<I::Error>> {
                self.write_u16(reg::XTALK_X_PLANE_GRADIENT_KCPS, 0)$($await)*?;
                self.write_u16(reg::XTALK_Y_PLANE_GRADIENT_KCPS, 0)$($await)*?;
                self.write_u16(reg::XTALK_PLANE_OFFSET_KCPS, v::xtalk_word(cps))$($await)*
            }

            /// Reads the distance threshold, or `None` if the interrupt fires on every
            /// measurement.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn distance_threshold(&mut self) -> Result<Option<Threshold>, Error<I::Error>> {
                let config = self.read_u8(reg::SYSTEM_INTERRUPT_CONFIG_GPIO)$($await)*?;
                let high_mm = self.read_u16(reg::SYSTEM_THRESH_HIGH)$($await)*?;
                let low_mm = self.read_u16(reg::SYSTEM_THRESH_LOW)$($await)*?;
                let window = Window::from_bits(config).filter(|_| config & 0x20 == 0);

                Ok(window.map(|window| Threshold {
                    low_mm,
                    high_mm,
                    window,
                    on_no_target: config & 0x40 != 0,
                }))
            }

            /// Makes the interrupt fire only for distances in the window of `threshold`.
            ///
            /// The ULD keeps the old window bits and ORs the new ones in; this driver
            /// replaces them.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_distance_threshold(&mut self, threshold: Threshold) -> Result<(), Error<I::Error>> {
                let no_target = if threshold.on_no_target { 0x40 } else { 0x00 };

                self.write_u8(reg::SYSTEM_INTERRUPT_CONFIG_GPIO, threshold.window.bits() | no_target)$($await)*?;
                self.write_u16(reg::SYSTEM_THRESH_HIGH, threshold.high_mm)$($await)*?;
                self.write_u16(reg::SYSTEM_THRESH_LOW, threshold.low_mm)$($await)*
            }

            /// Makes the interrupt fire on every measurement again, as after init.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn clear_distance_threshold(&mut self) -> Result<(), Error<I::Error>> {
                self.write_u8(reg::SYSTEM_INTERRUPT_CONFIG_GPIO, 0x20)$($await)*
            }

            /// Reads the region of interest.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn roi(&mut self) -> Result<Roi, Error<I::Error>> {
                let size = self.read_u8(reg::ROI_CONFIG_USER_ROI_REQUESTED_GLOBAL_XY_SIZE)$($await)*?;

                Ok(Roi {
                    width: (size & 0x0F).saturating_add(1),
                    height: (size >> 4).saturating_add(1),
                })
            }

            /// Sets the region of interest around the SPAD `center`.
            ///
            /// A side above 10 SPADs moves the center to the optical center (199), as in
            /// the ULD.
            ///
            /// # Errors
            ///
            /// [`Error::InvalidArgument`] for a side outside 4 to 16 (nothing is written),
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_roi(&mut self, roi: Roi, center: u8) -> Result<(), Error<I::Error>> {
                if !roi.is_valid() {
                    return Err(Error::InvalidArgument);
                }

                let center = if roi.width > 10 || roi.height > 10 { OPTICAL_CENTER } else { center };
                let size = (roi.height.saturating_sub(1) << 4_u32) | roi.width.saturating_sub(1);

                self.write_u8(reg::ROI_CONFIG_USER_ROI_CENTRE_SPAD, center)$($await)*?;
                self.write_u8(reg::ROI_CONFIG_USER_ROI_REQUESTED_GLOBAL_XY_SIZE, size)$($await)*
            }

            /// Reads the SPAD at the center of the region of interest in use.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn roi_center(&mut self) -> Result<u8, Error<I::Error>> {
                self.read_u8(reg::ROI_CONFIG_MODE_ROI_CENTRE_SPAD)$($await)*
            }

            /// Reads the minimum signal rate of a valid measurement, in kcps.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn signal_threshold_kcps(&mut self) -> Result<u16, Error<I::Error>> {
                let word = self.read_u16(reg::RANGE_CONFIG_MIN_COUNT_RATE_RTN_LIMIT_MCPS)$($await)*?;

                Ok(word.saturating_mul(8))
            }

            /// Sets the minimum signal rate of a valid measurement, in kcps (default 1024).
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn set_signal_threshold_kcps(&mut self, kcps: u16) -> Result<(), Error<I::Error>> {
                self.write_u16(reg::RANGE_CONFIG_MIN_COUNT_RATE_RTN_LIMIT_MCPS, kcps >> 3)$($await)*
            }

            /// Reads the maximum standard deviation of a valid measurement, in millimeters.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            pub $($async)? fn sigma_threshold_mm(&mut self) -> Result<u16, Error<I::Error>> {
                Ok(self.read_u16(reg::RANGE_CONFIG_SIGMA_THRESH)$($await)*? >> 2_u32)
            }

            /// Sets the maximum standard deviation of a valid measurement, in millimeters
            /// (default 90, at most 16383).
            ///
            /// # Errors
            ///
            /// [`Error::InvalidArgument`] above 16383 (nothing is written), [`Error::I2c`]
            /// on a bus error.
            pub $($async)? fn set_sigma_threshold_mm(&mut self, mm: u16) -> Result<(), Error<I::Error>> {
                let word = mm.checked_mul(4).ok_or(Error::InvalidArgument)?;

                self.write_u16(reg::RANGE_CONFIG_SIGMA_THRESH, word)$($await)*
            }

            /// Runs the VHV calibration again after a temperature change of more than
            /// 8 °C. Stop ranging first; ranging is stopped afterwards.
            ///
            /// # Errors
            ///
            /// As [`wait_data_ready`](Self::wait_data_ready).
            pub $($async)? fn update_temperature(&mut self) -> Result<(), Error<I::Error>> {
                self.write_u8(reg::VHV_CONFIG_TIMEOUT_MACROP_LOOP_BOUND, 0x81)$($await)*?;
                self.write_u8(reg::VHV_CONFIG_INIT, 0x92)$($await)*?;

                self.run_vhv_measurement()$($await)*
            }

            /// Measures a target at `target_mm` 50 times and stores the offset that
            /// corrects the average. Returns the offset in millimeters.
            ///
            /// Use a white target (88 % reflectance) in the dark; ST recommends 140 mm.
            /// Ranging is stopped afterwards, also after an error.
            ///
            /// # Errors
            ///
            /// - [`Error::InvalidArgument`] if the offset exceeds the register range.
            /// - As [`wait_data_ready`](Self::wait_data_ready).
            pub $($async)? fn calibrate_offset(&mut self, target_mm: u16) -> Result<i16, Error<I::Error>> {
                self.write_u16(reg::PART_TO_PART_RANGE_OFFSET_MM, 0)$($await)*?;
                self.write_u16(reg::MM_CONFIG_INNER_OFFSET_MM, 0)$($await)*?;
                self.write_u16(reg::MM_CONFIG_OUTER_OFFSET_MM, 0)$($await)*?;

                let average = self.average_samples()$($await)*?;
                let offset = i32::from(target_mm).saturating_sub(i32::try_from(average.distance_mm).unwrap_or(i32::MAX));
                let offset = i16::try_from(offset).map_err(|_| Error::InvalidArgument)?;
                let word = v::offset_word(offset).ok_or(Error::InvalidArgument)?;

                self.write_u16(reg::PART_TO_PART_RANGE_OFFSET_MM, word)$($await)*?;

                Ok(offset)
            }

            /// Measures a target at `target_mm` 50 times and stores the crosstalk that
            /// explains the shortfall. Returns the crosstalk in counts per second.
            ///
            /// Use a gray target (17 % reflectance) behind the cover window, at the distance
            /// where the measurements start to fall short. Ranging is stopped afterwards,
            /// also after an error.
            ///
            /// # Errors
            ///
            /// - [`Error::InvalidArgument`] for a target of 0 mm.
            /// - As [`wait_data_ready`](Self::wait_data_ready).
            pub $($async)? fn calibrate_xtalk(&mut self, target_mm: u16) -> Result<u16, Error<I::Error>> {
                if target_mm == 0 {
                    return Err(Error::InvalidArgument);
                }

                self.write_u16(reg::XTALK_PLANE_OFFSET_KCPS, 0)$($await)*?;

                let average = self.average_samples()$($await)*?;
                let word = v::xtalk_calibration_word(average.signal_rate_kcps, average.distance_mm, target_mm, average.spad_count);

                self.write_u16(reg::XTALK_PLANE_OFFSET_KCPS, word)$($await)*?;

                Ok(v::xtalk_cps(word))
            }

            /// Changes the I²C address of the sensor to the 7-bit `address`, `0x08` to
            /// `0x77`. The sensor forgets it on power-off.
            ///
            /// # Errors
            ///
            /// [`Error::InvalidArgument`] for a reserved address, [`Error::I2c`] on a bus
            /// error.
            pub $($async)? fn set_address(&mut self, address: u8) -> Result<(), Error<I::Error>> {
                if !(0x08..=0x77).contains(&address) {
                    return Err(Error::InvalidArgument);
                }

                self.write_u8(reg::I2C_SLAVE_DEVICE_ADDRESS, address)$($await)*?;
                self.address = address;

                Ok(())
            }

            /// Writes the ULD default configuration with the pull-up bits of `io`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn write_default_configuration(&mut self, io: IoVoltage) -> Result<(), Error<I::Error>> {
                let mut configuration = reg::DEFAULT_CONFIGURATION;
                let pull_up = match io {
                    IoVoltage::V1_8 => 0x00,
                    IoVoltage::V2_8 => 0x01,
                };

                let [_, i2c_pads, gpio_pads, ..] = &mut configuration;
                *i2c_pads = pull_up;
                *gpio_pads = pull_up;

                self.write_bytes(reg::DEFAULT_CONFIGURATION_START, &configuration)$($await)*
            }

            /// Runs one measurement for the VHV calibration and sets the VHV loop for
            /// ranging, as the end of the ULD `SensorInit`.
            ///
            /// # Errors
            ///
            /// As [`wait_data_ready`](Self::wait_data_ready).
            $($async)? fn run_vhv_measurement(&mut self) -> Result<(), Error<I::Error>> {
                self.start_ranging()$($await)*?;

                let waited = self.wait_data_ready()$($await)*;
                let finished = self.finish_ranging(waited)$($await)*;

                finished?;
                self.write_u8(reg::VHV_CONFIG_TIMEOUT_MACROP_LOOP_BOUND, 0x09)$($await)*?;
                self.write_u8(reg::VHV_CONFIG_INIT, 0x00)$($await)*
            }

            /// Starts ranging, sums [`CALIBRATION_SAMPLES`] measurements and stops ranging.
            ///
            /// # Errors
            ///
            /// As [`wait_data_ready`](Self::wait_data_ready).
            $($async)? fn average_samples(&mut self) -> Result<v::driver::Average, Error<I::Error>> {
                self.start_ranging()$($await)*?;

                let mut sum = v::driver::Average::default();
                let mut result = Ok(());

                for _ in 0..CALIBRATION_SAMPLES {
                    match self.read_measurement()$($await)* {
                        Ok(measurement) => sum.add(&measurement),
                        Err(error) => {
                            result = Err(error);
                            break;
                        }
                    }
                }

                self.finish_ranging(result)$($await)*?;

                Ok(sum.mean(CALIBRATION_SAMPLES))
            }

            /// Clears the interrupt, stops ranging and returns `result`, or the error of
            /// stopping if `result` is `Ok`.
            ///
            /// # Errors
            ///
            /// The error in `result`, else the bus error of stopping.
            $($async)? fn finish_ranging(&mut self, result: Result<(), Error<I::Error>>) -> Result<(), Error<I::Error>> {
                let cleared = self.clear_interrupt()$($await)*;
                let stopped = self.stop_ranging()$($await)*;

                result.and(cleared).and(stopped)
            }

            /// Returns the number of polls that fit into the timeout.
            const fn poll_budget(&self) -> u32 {
                self.timeout_ms.saturating_mul(1_000).div_ceil(POLL_INTERVAL_US)
            }

            /// Sleeps one poll interval and counts it.
            ///
            /// # Errors
            ///
            /// [`Error::Timeout`] once `polls` is used up.
            $($async)? fn sleep(&mut self, polls: &mut u32) -> Result<(), Error<I::Error>> {
                *polls = polls.checked_sub(1).ok_or(Error::Timeout)?;
                self.delay.delay_us(POLL_INTERVAL_US)$($await)*;

                Ok(())
            }

            /// Reads one byte at `register`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn read_u8(&mut self, register: u16) -> Result<u8, Error<I::Error>> {
                let mut value = [0];
                self.read_bytes(register, &mut value)$($await)*?;

                Ok(u8::from_be_bytes(value))
            }

            /// Reads a big-endian `u16` at `register`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn read_u16(&mut self, register: u16) -> Result<u16, Error<I::Error>> {
                let mut value = [0; 2];
                self.read_bytes(register, &mut value)$($await)*?;

                Ok(u16::from_be_bytes(value))
            }

            /// Reads a big-endian `u32` at `register`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn read_u32(&mut self, register: u16) -> Result<u32, Error<I::Error>> {
                let mut value = [0; 4];
                self.read_bytes(register, &mut value)$($await)*?;

                Ok(u32::from_be_bytes(value))
            }

            /// Writes one byte at `register`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn write_u8(&mut self, register: u16, value: u8) -> Result<(), Error<I::Error>> {
                self.write_bytes(register, &[value])$($await)*
            }

            /// Writes a big-endian `u16` at `register`.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn write_u16(&mut self, register: u16, value: u16) -> Result<(), Error<I::Error>> {
                self.write_bytes(register, &value.to_be_bytes())$($await)*
            }

            /// Reads `buffer.len()` bytes from `register` on, in one transfer.
            ///
            /// # Errors
            ///
            /// [`Error::I2c`] on a bus error.
            $($async)? fn read_bytes(&mut self, register: u16, buffer: &mut [u8]) -> Result<(), Error<I::Error>> {
                self.i2c
                    .write_read(self.address, &register.to_be_bytes(), buffer)$($await)*
                    .map_err(Error::I2c)
            }

            /// Writes `data` from `register` on, in one transfer. The sensor increments the
            /// register address after each byte.
            ///
            /// # Errors
            ///
            /// [`Error::InvalidArgument`] for more data than the default configuration,
            /// [`Error::I2c`] on a bus error.
            $($async)? fn write_bytes(&mut self, register: u16, data: &[u8]) -> Result<(), Error<I::Error>> {
                let mut frame = [0; v::driver::MAX_WRITE];
                let len = data.len().saturating_add(2);
                let frame = frame.get_mut(..len).ok_or(Error::InvalidArgument)?;
                let (index, payload) = frame.split_first_chunk_mut::<2>().ok_or(Error::InvalidArgument)?;

                *index = register.to_be_bytes();
                payload.copy_from_slice(data);

                self.i2c.write(self.address, frame)$($await)*.map_err(Error::I2c)
            }
        }
    };
}

pub(crate) use define_vl53l1x_driver;

/// The longest write: the register index and the default configuration.
pub(crate) const MAX_WRITE: usize = 2 + super::registers::DEFAULT_CONFIGURATION.len();

/// The sums of calibration samples, and after [`mean`](Self::mean) their averages.
#[derive(Debug, Copy, Clone, Default)]
pub(crate) struct Average {
    /// The distance in millimeters.
    pub distance_mm: u32,
    /// The signal rate in kcps.
    pub signal_rate_kcps: u32,
    /// The number of SPADs.
    pub spad_count: u32,
}

impl Average {
    /// Adds one measurement to the sums.
    pub(crate) fn add(&mut self, measurement: &super::Measurement) {
        self.distance_mm = self
            .distance_mm
            .saturating_add(u32::from(measurement.distance_mm));
        self.signal_rate_kcps = self
            .signal_rate_kcps
            .saturating_add(u32::from(measurement.signal_rate_kcps));
        self.spad_count = self
            .spad_count
            .saturating_add(u32::from(measurement.spad_count));
    }

    /// Returns the averages of `samples` summed measurements.
    pub(crate) fn mean(self, samples: u16) -> Self {
        let samples = u32::from(samples);

        Self {
            distance_mm: self.distance_mm.checked_div(samples).unwrap_or_default(),
            signal_rate_kcps: self
                .signal_rate_kcps
                .checked_div(samples)
                .unwrap_or_default(),
            spad_count: self.spad_count.checked_div(samples).unwrap_or_default(),
        }
    }
}
