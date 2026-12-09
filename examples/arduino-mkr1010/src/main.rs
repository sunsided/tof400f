//! Hardware check of the `tof400f-ng` drivers on an Arduino `MKR WiFi 1010`.
//!
//! Open the USB serial port of the board and press Enter. The firmware then checks the
//! claims of the drivers against the module and prints one line per check:
//!
//! 1. UART / Modbus RTU: ping, every register, distance, range modes, the unrequested
//!    output, the exception of a write-only register.
//! 2. Optional, after a key press: I²C passthrough. The module hands its I²C pins to the
//!    VL53L1X; the `Vl53l1x` driver initializes and reads it; the module gets the pins
//!    back.
//!
//! Afterwards it prints the distance twice a second. See README.md for the wiring.

#![no_std]
#![no_main]

mod console;
mod uart;

use core::fmt::Debug;

use atsamd_hal::clock::GenericClockController;
use atsamd_hal::delay::Delay;
use atsamd_hal::fugit::RateExtU32;
use atsamd_hal::gpio::{PA08, PA09, Pins};
use atsamd_hal::pac::{CorePeripherals, Peripherals, interrupt};
use atsamd_hal::sercom::uart::{BaudMode, Oversampling};
use atsamd_hal::sercom::{Sercom2, i2c};
use atsamd_hal::usb::UsbBus;
use cortex_m::asm;
use cortex_m::peripheral::NVIC;
use cortex_m_rt::entry;
use panic_halt as _;
use static_cell::StaticCell;
use tof400f_ng::commands::{
    BaudRate, I2cPassthrough, LoadCalibration, OffsetCorrection, OutputPeriod, RangeMode, Readable,
    Register, SlaveAddress, Special, ValueError, XtalkCorrection,
};
use tof400f_ng::serial::Error as SerialError;
use tof400f_ng::vl53l1x::{Config, MODEL_ID};
use tof400f_ng::{Tof400f, Vl53l1x};
use usb_device::bus::UsbBusAllocator;

use crate::uart::BufferedUart;

/// The CPU clock, for busy waits.
const CPU_HZ: u32 = 48_000_000;

/// The I²C bus to the sensor: SDA on D11 (PA08), SCL on D12 (PA09), SERCOM2.
type I2c = i2c::I2c<i2c::Config<i2c::PadsFromIds<Sercom2, PA08, PA09>>>;

/// The UART driver on the buffered port.
type Module = Tof400f<BufferedUart, Delay>;

/// The USB allocator, which must outlive the USB device.
static USB_ALLOCATOR: StaticCell<UsbBusAllocator<UsbBus>> = StaticCell::new();

/// Counts the checks that passed and failed.
#[derive(Default)]
struct Report {
    /// Checks that passed.
    passed: u32,
    /// Checks that failed.
    failed: u32,
}

impl Report {
    /// Prints one check and counts it.
    fn check(&mut self, name: &str, ok: bool, detail: &dyn Debug) {
        if ok {
            self.passed += 1;
            println!("PASS  {name}: {detail:?}");
        } else {
            self.failed += 1;
            println!("FAIL  {name}: {detail:?}");
        }
    }
}

/// Prints an observation that is not a pass or fail.
fn info(name: &str, detail: &dyn Debug) {
    println!("INFO  {name}: {detail:?}");
}

/// Sets up the clocks, USB, UART and I²C, runs the checks, then prints the distance.
#[entry]
fn main() -> ! {
    let mut p = Peripherals::take().expect("first take");
    let core = CorePeripherals::take().expect("first take");
    let mut clocks = GenericClockController::with_external_32kosc(
        p.gclk,
        &mut p.pm,
        &mut p.sysctrl,
        &mut p.nvmctrl,
    );
    let pins = Pins::new(p.port);
    let gclk0 = clocks.gclk0();

    let usb_clock = clocks.usb(&gclk0).expect("USB clock is free");
    let allocator = USB_ALLOCATOR.init(UsbBusAllocator::new(UsbBus::new(
        &usb_clock, &mut p.pm, pins.pa24, pins.pa25, p.usb,
    )));
    console::init(allocator);

    let uart_clock = clocks.sercom5_core(&gclk0).expect("SERCOM5 clock is free");
    let uart_pads = atsamd_hal::sercom::uart::Pads::default()
        .rx(pins.pb23)
        .tx(pins.pb22);
    let uart = uart::Config::new(&p.pm, p.sercom5, uart_pads, uart_clock.freq())
        .baud(115_200.Hz(), BaudMode::Fractional(Oversampling::Bits16))
        .enable();
    let serial = BufferedUart::new(uart);

    // In UART mode the module's MCU masters the I²C bus, and the HAL waits without a limit
    // for a busy bus. So the I²C peripheral starts only after the module releases the bus.
    let i2c_freq = clocks
        .sercom2_core(&gclk0)
        .expect("SERCOM2 clock is free")
        .freq();
    let (pm, sercom2, sda, scl) = (p.pm, p.sercom2, pins.pa08, pins.pa09);
    let start_i2c = move || -> I2c {
        i2c::Config::new(&pm, sercom2, i2c::Pads::new(sda, scl), i2c_freq)
            .baud(100.kHz())
            .enable()
    };
    let delay = Delay::new(core.SYST, &mut clocks);

    // SAFETY: the handler only touches state behind a critical section that
    // `console::init` filled above.
    unsafe { NVIC::unmask(interrupt::USB) };
    // SAFETY: the handler only touches state behind a critical section that
    // `BufferedUart::new` filled above.
    unsafe { NVIC::unmask(interrupt::SERCOM5) };

    wait_for_terminal();

    let mut report = Report::default();
    let mut module = Tof400f::new(serial, delay);
    check_uart(&mut module, &mut report);

    println!();
    println!("Press 'i' to check I2C passthrough (writes register 0x0009 to flash and");
    println!("restarts the module twice, see README.md), any other key to skip.");

    if wait_key() == b'i' {
        let (serial, delay) = module.release();
        let (serial, delay) = check_i2c(serial, delay, start_i2c, &mut report);
        module = Tof400f::new(serial, delay);
    }

    println!();
    println!("{} passed, {} failed.", report.passed, report.failed);
    println!("Live distance (UART), twice a second:");
    live(&mut module)
}

/// Waits until a terminal opens the USB port and the user presses a key.
fn wait_for_terminal() {
    while !console::is_open() {
        asm::delay(CPU_HZ / 100);
    }

    println!("TOF400F hardware check (tof400f-ng). Press Enter to start.");
    wait_key();
}

/// Waits for a key on the USB terminal and returns it.
fn wait_key() -> u8 {
    loop {
        if let Some(key) = console::read_byte() {
            return key;
        }

        asm::delay(CPU_HZ / 1000);
    }
}

/// Busy-waits `millis` milliseconds.
fn sleep_ms(millis: u32) {
    for _ in 0..millis {
        asm::delay(CPU_HZ / 1000);
    }
}

/// Checks the Modbus protocol over the UART. Restores every setting it changes.
fn check_uart(module: &mut Module, report: &mut Report) {
    println!("UART / Modbus RTU, slave 1, 115200 8N1");

    let ping = module.ping();
    report.check("ping (0x0001 = 0x0000, echo)", ping.is_ok(), &ping);

    if ping.is_err() {
        println!("No answer. Check the wiring: module TX to D13, module RX to D14.");
        return;
    }

    dump_registers(module, report);
    check_distance(module, report);
    check_range_modes(module, report);
    check_output(module, report);
    check_exception(module, report);

    let lost = uart::lost();
    report.check("no bytes lost in the UART buffer", lost == 0, &lost);
}

/// Reads and prints every readable register.
fn dump_registers(module: &mut Module, report: &mut Report) {
    read_register::<SlaveAddress>(module, report, "slave address (0x0002)");
    read_register::<BaudRate>(module, report, "baud rate (0x0003)");
    read_register::<RangeMode>(module, report, "range mode (0x0004)");
    read_register::<OutputPeriod>(module, report, "output period (0x0005)");
    read_register::<LoadCalibration>(module, report, "load calibration (0x0006)");
    read_register::<OffsetCorrection>(module, report, "offset correction (0x0007)");
    read_register::<XtalkCorrection>(module, report, "xtalk correction (0x0008)");
    read_register::<I2cPassthrough>(module, report, "I2C passthrough (0x0009)");
}

/// Reads one register and reports whether it decodes.
fn read_register<R: Readable + Debug>(module: &mut Module, report: &mut Report, name: &str) {
    let value = module.read::<R>();
    report.check(name, value.is_ok(), &value);
}

/// Reads the distance five times.
fn check_distance(module: &mut Module, report: &mut Report) {
    for _ in 0..5 {
        let distance = module.distance();
        report.check("distance (0x0010)", distance.is_ok(), &distance);
        sleep_ms(100);
    }
}

/// Switches both range modes, reads distances in each and restores the original mode.
///
/// The vendor manual contradicts itself on which word is which mode. Point the sensor at
/// a target 1.5 m to 3 m away: the long distance mode still measures it, the high
/// precision mode (1.3 m) does not.
fn check_range_modes(module: &mut Module, report: &mut Report) {
    let Ok(original) = module.read::<RangeMode>() else {
        return;
    };

    for mode in [RangeMode::HighPrecision, RangeMode::LongDistance] {
        let written = module.write(mode);
        let read_back = module.read::<RangeMode>();
        report.check("write range mode", written.is_ok(), &(mode, written));
        report.check("read range mode back", read_back == Ok(mode), &read_back);
        sleep_ms(500);

        for _ in 0..3 {
            info("  distance in this mode", &module.distance());
            sleep_ms(250);
        }
    }

    let restored = module.write(original);
    report.check("restore range mode", restored.is_ok(), &original);
}

/// Checks the unrequested output: it arrives, `distance` still works, and it stops.
fn check_output(module: &mut Module, report: &mut Report) {
    let on = module.write(OutputPeriod { millis: 200 });
    report.check("output period 200 ms", on.is_ok(), &on);

    for _ in 0..5 {
        let output = module.next_output();
        report.check("unrequested output", output.is_ok(), &output);
    }

    let polled = module.distance();
    report.check("distance while output is on", polled.is_ok(), &polled);

    let off = module.write(OutputPeriod::OFF);
    report.check("output off", off.is_ok(), &off);
    sleep_ms(300);

    let silent = module.next_output();
    report.check(
        "no output after off",
        silent == Err(SerialError::Timeout),
        &silent,
    );
}

/// Reads the write-only register `0x0020`. The driver assumes a Modbus exception reply.
///
/// A timeout or a value means the assumption is wrong; then `docs/protocol.md` needs a fix.
fn check_exception(module: &mut Module, report: &mut Report) {
    let probe = module.read::<WriteOnlyProbe>();
    let is_exception = matches!(probe, Err(SerialError::Exception { .. }));
    report.check(
        "read of write-only 0x0020 gives an exception",
        is_exception,
        &probe,
    );

    let ping = module.ping();
    report.check("ping after the rejected read", ping.is_ok(), &ping);
}

/// Checks I²C passthrough and the VL53L1X driver, then gives the pins back to the module.
///
/// `start_i2c` enables the I²C peripheral. It runs only after the module has released the
/// bus, and the peripheral is disabled again before the module takes the bus back.
fn check_i2c(
    serial: BufferedUart,
    delay: Delay,
    start_i2c: impl FnOnce() -> I2c,
    report: &mut Report,
) -> (BufferedUart, Delay) {
    println!("I2C passthrough");

    let mut module = Tof400f::new(serial, delay);
    let passthrough = module.write(I2cPassthrough(true));
    report.check("write I2C passthrough", passthrough.is_ok(), &passthrough);
    info("reboot", &module.write(Special::Reboot));
    sleep_ms(1_000);
    info("ping while in I2C mode", &module.ping());

    let (serial, delay) = module.release();
    let mut sensor = Vl53l1x::new(start_i2c(), delay);
    check_vl53l1x(&mut sensor, report);
    let (i2c, delay) = sensor.release();
    let _released = i2c.disable();

    let mut module = Tof400f::new(serial, delay);
    let back = module.write(I2cPassthrough(false));
    report.check("write I2C passthrough off", back.is_ok(), &back);
    info("reboot", &module.write(Special::Reboot));
    sleep_ms(1_000);
    let ping = module.ping();
    report.check("ping after leaving I2C mode", ping.is_ok(), &ping);

    module.release()
}

/// Initializes the VL53L1X and reads ten measurements.
fn check_vl53l1x(sensor: &mut Vl53l1x<I2c, Delay>, report: &mut Report) {
    let booted = sensor.wait_booted();
    report.check("VL53L1X booted (0x00E5)", booted.is_ok(), &booted);

    let id = sensor.sensor_id();
    report.check("model ID 0xEACC (0x010F)", id == Ok(MODEL_ID), &id);

    if id != Ok(MODEL_ID) {
        println!("No VL53L1X on I2C. Check SDA to D11 and SCL to D12.");
        return;
    }

    let init = sensor.init(&Config::default());
    report.check("ULD init, long mode, 100 ms", init.is_ok(), &init);

    let started = sensor.start_ranging();
    report.check("start ranging", started.is_ok(), &started);

    let mut valid = 0;
    for _ in 0..10 {
        let measurement = sensor.read_measurement();
        if measurement.is_ok_and(|m| m.status.is_valid()) {
            valid += 1;
        }
        info("  measurement", &measurement);
    }
    report.check("valid measurements", valid > 0, &valid);

    check_offset(sensor, report);

    let stopped = sensor.stop_ranging();
    report.check("stop ranging", stopped.is_ok(), &stopped);
}

/// Writes a negative offset, reads it back, and restores the original.
fn check_offset(sensor: &mut Vl53l1x<I2c, Delay>, report: &mut Report) {
    let Ok(original) = sensor.offset_mm() else {
        return;
    };

    let written = sensor.set_offset_mm(-7);
    let read_back = sensor.offset_mm();
    report.check(
        "negative offset round trip",
        read_back == Ok(-7),
        &(written, read_back),
    );
    info(
        "restore offset",
        &(original, sensor.set_offset_mm(original)),
    );
}

/// Prints the distance twice a second, forever.
fn live(module: &mut Module) -> ! {
    loop {
        match module.distance() {
            Ok(distance) => println!("{} mm", distance.millimeters),
            Err(error) => println!("error: {error:?}"),
        }

        sleep_ms(500);
    }
}

/// A probe that reads the write-only calibration register `0x0020`.
#[derive(Debug, Copy, Clone)]
struct WriteOnlyProbe(#[expect(dead_code, reason = "printed through Debug")] u16);

impl Register for WriteOnlyProbe {
    const ADDRESS: u16 = 0x0020;
}

impl tof400f_ng::commands::prelude::TryFromBits<u16> for WriteOnlyProbe {
    type Error = ValueError;

    fn try_from_bits_ref(value: &u16) -> Result<Self, ValueError> {
        Ok(Self(*value))
    }
}

impl Readable for WriteOnlyProbe {}
