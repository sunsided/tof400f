//! The blocking I²C driver against the VL53L1X model.

use core::cell::RefCell;

use tof400f_ng::Vl53l1x;
use tof400f_ng::vl53l1x::{
    Config, DistanceMode, Error, MODEL_ID, Polarity, RangeStatus, Roi, Threshold, TimingBudget,
    Window,
};
use tof400f_sim::{FakeI2c, Vl53l1xDelay, Vl53l1xModel};

/// A driver on `model`.
type Sensor<'a> = Vl53l1x<FakeI2c<'a>, Vl53l1xDelay<'a>>;

/// Creates a driver on `model`.
fn sensor(model: &RefCell<Vl53l1xModel>) -> Sensor<'_> {
    Vl53l1x::new(FakeI2c::new(model), Vl53l1xDelay::new(model))
}

/// Creates an initialized driver on `model`.
#[expect(
    clippy::unwrap_used,
    reason = "a failed init fails the test that needs it"
)]
fn initialized(model: &RefCell<Vl53l1xModel>) -> Sensor<'_> {
    let mut sensor = sensor(model);
    sensor.init(&Config::default()).unwrap();
    sensor
}

/// Test: init writes the ULD configuration and leaves the sensor stopped, configured.
#[test]
fn init_configures_the_sensor() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = sensor(&model);

    assert_eq!(sensor.sensor_id(), Ok(MODEL_ID), "model ID");
    sensor.init(&Config::default()).unwrap();

    assert!(!model.borrow().is_ranging(), "stopped");
    assert_eq!(model.borrow().measurements(), 1, "one VHV measurement");
    assert_eq!(
        model.borrow().get(0x002E, 2),
        [0x01, 0x01],
        "2.8 V pull-ups"
    );
    assert_eq!(model.borrow().get(0x0008, 1), [0x09], "VHV loop bound");
    assert_eq!(sensor.distance_mode(), Ok(DistanceMode::Long), "mode");
    assert_eq!(sensor.timing_budget(), Ok(TimingBudget::Ms100), "budget");
    assert_eq!(sensor.inter_measurement_ms(), Ok(100), "period");
    assert_eq!(
        sensor.interrupt_polarity(),
        Ok(Polarity::ActiveHigh),
        "polarity"
    );
}

/// Test: an invalid config writes nothing.
#[test]
fn rejects_an_invalid_config() {
    let model = RefCell::new(Vl53l1xModel::new());
    let config = Config {
        timing_budget: TimingBudget::Ms15,
        ..Config::default()
    };

    assert_eq!(
        sensor(&model).init(&config),
        Err(Error::InvalidArgument),
        "15 ms long"
    );
    assert_eq!(model.borrow().get(0x0030, 1), [0x00], "nothing written");
}

/// Test: continuous ranging returns the target distance.
#[test]
fn measures_the_target() {
    let model = RefCell::new(Vl53l1xModel::new());
    model.borrow_mut().set_target_mm(1234);
    let mut sensor = initialized(&model);

    sensor.start_ranging().unwrap();
    let first = sensor.read_measurement().unwrap();
    let second = sensor.read_measurement().unwrap();
    sensor.stop_ranging().unwrap();

    assert_eq!(first.status, RangeStatus::Valid, "status");
    assert_eq!(
        (first.distance_mm, second.distance_mm),
        (1234, 1234),
        "distance"
    );
    assert_eq!(first.spad_count, 12, "SPADs");
    assert_eq!(first.signal_rate_kcps, 0x0400 * 8, "signal rate");
}

/// Test: the device status maps as in the ULD.
#[test]
fn maps_the_range_status() {
    let model = RefCell::new(Vl53l1xModel::new());
    model.borrow_mut().set_range_status(4);
    let mut sensor = initialized(&model);

    sensor.start_ranging().unwrap();

    assert_eq!(
        sensor.read_measurement().map(|m| m.status),
        Ok(RangeStatus::SignalFailure),
        "status 4 is a signal failure"
    );
}

/// Test: without ranging, the wait ends with a timeout.
#[test]
fn times_out_without_ranging() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = initialized(&model);
    sensor.set_timeout_ms(50);

    assert_eq!(sensor.read_measurement(), Err(Error::Timeout), "timeout");
}

/// Test: mode and budget changes keep each other, and 15 ms needs short mode.
#[test]
fn switches_mode_and_budget() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = initialized(&model);

    sensor.set_timing_budget(TimingBudget::Ms200).unwrap();
    sensor.set_distance_mode(DistanceMode::Short).unwrap();
    assert_eq!(
        sensor.timing_budget(),
        Ok(TimingBudget::Ms200),
        "budget kept"
    );

    sensor.set_timing_budget(TimingBudget::Ms15).unwrap();
    assert_eq!(
        sensor.set_distance_mode(DistanceMode::Long),
        Err(Error::InvalidArgument),
        "15 ms is short only"
    );
    assert_eq!(sensor.distance_mode(), Ok(DistanceMode::Short), "mode kept");
}

/// Test: offsets round-trip, negative ones included.
#[test]
fn offset_round_trips() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = initialized(&model);

    for mm in [-200, -1, 0, 75] {
        sensor.set_offset_mm(mm).unwrap();
        assert_eq!(sensor.offset_mm(), Ok(mm), "offset {mm}");
    }

    assert_eq!(
        sensor.set_offset_mm(2000),
        Err(Error::InvalidArgument),
        "too large"
    );
}

/// Test: the offset calibration cancels the bias of the sensor.
#[test]
fn calibrates_the_offset() {
    let model = RefCell::new(Vl53l1xModel::new());
    model.borrow_mut().set_target_mm(140);
    model.borrow_mut().set_bias_mm(17);
    let mut sensor = initialized(&model);

    let offset = sensor.calibrate_offset(140).unwrap();
    sensor.start_ranging().unwrap();
    let measurement = sensor.read_measurement().unwrap();

    assert_eq!(offset, -17, "offset");
    assert_eq!(measurement.distance_mm, 140, "corrected distance");
    assert!(sensor.stop_ranging().is_ok(), "stop");
}

/// Test: the crosstalk calibration of an accurate sensor stores no crosstalk.
#[test]
fn calibrates_crosstalk() {
    let model = RefCell::new(Vl53l1xModel::new());
    model.borrow_mut().set_target_mm(600);
    let mut sensor = initialized(&model);

    assert_eq!(sensor.calibrate_xtalk(600), Ok(0), "no shortfall");
    assert!(!model.borrow().is_ranging(), "stopped");

    sensor.set_xtalk_cps(1000).unwrap();
    assert_eq!(sensor.xtalk_cps(), Ok(1000), "round trip");
}

/// Test: thresholds, ROI and the signal and sigma limits round-trip.
#[test]
fn settings_round_trip() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = initialized(&model);
    let threshold = Threshold {
        low_mm: 100,
        high_mm: 300,
        window: Window::In,
        on_no_target: false,
    };
    let small = Roi {
        width: 8,
        height: 4,
    };

    assert_eq!(sensor.distance_threshold(), Ok(None), "every sample");
    sensor.set_distance_threshold(threshold).unwrap();
    assert_eq!(
        sensor.distance_threshold(),
        Ok(Some(threshold)),
        "threshold"
    );
    sensor
        .set_distance_threshold(Threshold {
            window: Window::Above,
            ..threshold
        })
        .unwrap();
    assert_eq!(
        model.borrow().get(0x0046, 1),
        [0x01],
        "window replaced, not ORed"
    );

    sensor.set_roi(small, 150).unwrap();
    assert_eq!(sensor.roi(), Ok(small), "ROI");
    assert_eq!(model.borrow().get(0x007F, 1), [150], "center");
    assert_eq!(
        sensor.set_roi(
            Roi {
                width: 3,
                height: 4
            },
            0
        ),
        Err(Error::InvalidArgument),
        "too small"
    );

    sensor.set_signal_threshold_kcps(2048).unwrap();
    sensor.set_sigma_threshold_mm(45).unwrap();
    assert_eq!(sensor.signal_threshold_kcps(), Ok(2048), "signal");
    assert_eq!(sensor.sigma_threshold_mm(), Ok(45), "sigma");
    assert_eq!(
        sensor.set_sigma_threshold_mm(16_384),
        Err(Error::InvalidArgument),
        "sigma limit"
    );
}

/// Test: the sensor moves to a new I²C address and answers there.
#[test]
fn changes_the_address() {
    let model = RefCell::new(Vl53l1xModel::new());
    let mut sensor = sensor(&model);

    sensor.set_address(0x30).unwrap();

    assert_eq!(sensor.sensor_id(), Ok(MODEL_ID), "answers at 0x30");
    assert_eq!(
        sensor.set_address(0x78),
        Err(Error::InvalidArgument),
        "reserved"
    );
}
