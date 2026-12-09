//! The blocking UART driver against the module model.

use core::cell::RefCell;

use tof400f_ng::Tof400f;
use tof400f_ng::commands::{
    BaudRate, Distance, Function, I2cPassthrough, OffsetCalibration, OutputPeriod, RangeMode,
    SlaveAddress, Special,
};
use tof400f_ng::serial::Error;
use tof400f_sim::{EchoAddress, FakeDelay, FakeSerial, Tof400fModel};

/// A driver on `model`.
type Sensor<'a> = Tof400f<FakeSerial<'a>, FakeDelay<'a>>;

/// Creates a driver on `model` for slave 1.
fn sensor(model: &RefCell<Tof400fModel>) -> Sensor<'_> {
    Tof400f::new(FakeSerial::new(model), FakeDelay::new(model))
}

/// Test: the distance query returns the model's distance.
#[test]
fn reads_the_distance() {
    let model = RefCell::new(Tof400fModel::new());
    model.borrow_mut().set_distance_mm(812);

    let distance = sensor(&model).distance().unwrap();

    assert_eq!(distance, Distance { millimeters: 812 }, "distance");
    assert_eq!(model.borrow().requests(), [(0x03, 0x0010)], "one read");
}

/// Test: a write lands in the register, and a read returns it.
#[test]
fn writes_and_reads_a_register() {
    let model = RefCell::new(Tof400fModel::new());
    let mut sensor = sensor(&model);

    sensor.write(RangeMode::LongDistance).unwrap();

    assert_eq!(model.borrow().register(0x0004), Some(1), "register");
    assert_eq!(
        sensor.read::<RangeMode>(),
        Ok(RangeMode::LongDistance),
        "read back"
    );
}

/// Test: ping, reboot and calibration requests reach the model.
#[test]
fn runs_special_commands() {
    let model = RefCell::new(Tof400fModel::new());
    let mut sensor = sensor(&model);

    sensor.ping().unwrap();
    sensor.write(BaudRate::Baud38400).unwrap();
    sensor.write(I2cPassthrough(true)).unwrap();
    assert_eq!(model.borrow().active_baud(), 0, "baud before restart");

    sensor.write(Special::Reboot).unwrap();
    sensor.write(OffsetCalibration(10)).unwrap();

    let model = model.borrow();
    assert_eq!(model.restarts(), 1, "restarted");
    assert_eq!(model.active_baud(), 1, "baud after restart");
    assert!(model.i2c_released(), "I2C released");
    assert_eq!(model.calibration(), Some((0x0020, 10)), "calibration");
}

/// Test: after an address change the driver talks to the new address, whichever address
/// the echo comes from.
#[test]
fn follows_an_address_change() {
    for echo in [EchoAddress::Old, EchoAddress::New] {
        let model = RefCell::new(Tof400fModel::new());
        model.borrow_mut().set_echo_address(echo);
        let mut sensor = sensor(&model);
        let new = SlaveAddress::new(4).unwrap();

        sensor.write(new).unwrap();

        assert_eq!(sensor.address(), new, "driver address, {echo:?}");
        assert_eq!(model.borrow().address(), 4, "model address, {echo:?}");
        assert!(
            sensor.distance().is_ok(),
            "reads at the new address, {echo:?}"
        );
    }
}

/// Test: a register the module does not have gives the Modbus exception.
#[test]
fn reports_exceptions() {
    let model = RefCell::new(Tof400fModel::new());
    let mut sensor = sensor(&model);

    assert_eq!(
        sensor.read::<OffsetCalibrationProbe>(),
        Err(Error::Exception {
            function: Function::ReadHoldingRegisters,
            code: 2
        }),
        "write-only register"
    );
}

/// Test: a module at another address does not answer.
#[test]
fn times_out_on_a_wrong_address() {
    let model = RefCell::new(Tof400fModel::new());
    let (serial, delay) = (FakeSerial::new(&model), FakeDelay::new(&model));
    let mut sensor = Tof400f::with_address(serial, delay, SlaveAddress::new(9).unwrap());

    assert_eq!(sensor.distance(), Err(Error::Timeout), "no reply");
}

/// Test: noise, frames of other slaves and stale input do not disturb a read.
#[test]
fn skips_noise_and_other_slaves() {
    let model = RefCell::new(Tof400fModel::new());
    model.borrow_mut().set_distance_mm(42);
    model
        .borrow_mut()
        .inject(&[0x00, 0xFF, 0x01, 0x03, 0x02, 0x12, 0x34, 0x00, 0x00]);
    let mut sensor = sensor(&model);

    assert_eq!(
        sensor.distance(),
        Ok(Distance { millimeters: 42 }),
        "distance"
    );
}

/// Test: the unrequested output arrives without a request.
#[test]
fn receives_the_unrequested_output() {
    let model = RefCell::new(Tof400fModel::new());
    model.borrow_mut().set_distance_mm(321);
    let mut sensor = sensor(&model);

    sensor.write(OutputPeriod { millis: 100 }).unwrap();
    let first = sensor.next_output().unwrap();
    let second = sensor.next_output().unwrap();
    sensor.write(OutputPeriod::OFF).unwrap();

    assert_eq!(
        (first.millimeters, second.millimeters),
        (321, 321),
        "outputs"
    );
    assert_eq!(model.borrow().requests().len(), 2, "no read requests");
}

/// A probe that reads the write-only calibration register `0x0020`, to provoke an
/// exception.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct OffsetCalibrationProbe;

impl tof400f_ng::commands::Register for OffsetCalibrationProbe {
    const ADDRESS: u16 = 0x0020;
}

impl tof400f_ng::commands::prelude::TryFromBits<u16> for OffsetCalibrationProbe {
    type Error = tof400f_ng::commands::ValueError;

    fn try_from_bits_ref(_: &u16) -> Result<Self, Self::Error> {
        Ok(Self)
    }
}

impl tof400f_ng::commands::Readable for OffsetCalibrationProbe {}
