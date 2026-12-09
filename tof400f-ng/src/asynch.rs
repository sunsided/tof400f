//! Async drivers on `embedded-io-async`, `embedded-hal-async` and their delay.
//!
//! Mirror the blocking [`Tof400f`](crate::Tof400f) and [`Vl53l1x`](crate::Vl53l1x): both
//! flavors are generated from the same source.

/// The async UART driver.
mod serial {
    crate::serial::define_serial_driver!(
        crate::AsyncInterface,
        embedded_hal_async::delay::DelayNs,
        [async],
        [.await]
    );
}

/// The async I²C driver.
mod i2c {
    crate::vl53l1x::driver::define_vl53l1x_driver!(
        embedded_hal_async::i2c::I2c,
        embedded_hal_async::delay::DelayNs,
        [async],
        [.await]
    );
}

pub use i2c::Vl53l1x;
pub use serial::Tof400f;
