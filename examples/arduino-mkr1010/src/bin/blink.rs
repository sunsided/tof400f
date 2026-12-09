//! Boot test: blinks the LED on D6 (PA20) at about 2 Hz, with no clock setup.
//!
//! If this does not blink after a flash, the image does not start from the bootloader.

#![no_std]
#![no_main]

use atsamd_hal::ehal::digital::StatefulOutputPin;
use atsamd_hal::gpio::Pins;
use atsamd_hal::pac::Peripherals;
use cortex_m_rt::{entry, exception};
use panic_halt as _;

/// Ignores the `SysTick` exception the bootloader leaves enabled.
#[exception]
fn SysTick() {}

/// Toggles the LED forever; the CPU runs at the bootloader's clock.
#[entry]
fn main() -> ! {
    let p = Peripherals::take().expect("first take");
    let pins = Pins::new(p.port);
    let mut led = pins.pa20.into_push_pull_output();

    loop {
        let _ = led.toggle();
        cortex_m::asm::delay(4_000_000);
    }
}
