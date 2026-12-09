//! The async drivers against the models.

use core::cell::RefCell;

use embassy_futures::block_on;
use tof400f_ng::asynch::{Tof400f, Vl53l1x};
use tof400f_ng::commands::{Distance, RangeMode};
use tof400f_ng::vl53l1x::Config;
use tof400f_sim::{FakeDelay, FakeI2c, FakeSerial, Tof400fModel, Vl53l1xDelay, Vl53l1xModel};

/// Test: the async UART driver writes a register and reads the distance.
#[test]
fn async_serial_round_trip() {
    let model = RefCell::new(Tof400fModel::new());
    model.borrow_mut().set_distance_mm(640);
    let mut sensor = Tof400f::new(FakeSerial::new(&model), FakeDelay::new(&model));

    block_on(sensor.write(RangeMode::LongDistance)).unwrap();
    let distance = block_on(sensor.distance()).unwrap();

    assert_eq!(model.borrow().register(0x0004), Some(1), "mode");
    assert_eq!(distance, Distance { millimeters: 640 }, "distance");
}

/// Test: the async I²C driver initializes the sensor and measures.
#[test]
fn async_i2c_round_trip() {
    let model = RefCell::new(Vl53l1xModel::new());
    model.borrow_mut().set_target_mm(777);
    let mut sensor = Vl53l1x::new(FakeI2c::new(&model), Vl53l1xDelay::new(&model));

    block_on(sensor.init(&Config::default())).unwrap();
    block_on(sensor.start_ranging()).unwrap();
    let measurement = block_on(sensor.read_measurement()).unwrap();

    assert_eq!(measurement.distance_mm, 777, "distance");
}
