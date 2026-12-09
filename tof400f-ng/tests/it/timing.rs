//! The UART driver on a port that never goes idle.

use core::convert::Infallible;

use tof400f_ng::Tof400f;
use tof400f_ng::serial::Error;

/// A port that always has a zero byte ready and accepts every write.
struct Babbler;

impl embedded_io::ErrorType for Babbler {
    type Error = Infallible;
}

impl embedded_io::Read for Babbler {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Infallible> {
        buf.fill(0);
        Ok(buf.len().min(1))
    }
}

impl embedded_io::ReadReady for Babbler {
    fn read_ready(&mut self) -> Result<bool, Infallible> {
        Ok(true)
    }
}

impl embedded_io::Write for Babbler {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Infallible> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

/// A delay that does not wait.
struct NoDelay;

impl embedded_hal::delay::DelayNs for NoDelay {
    fn delay_ns(&mut self, _ns: u32) {}
}

/// Test: a port that never goes idle still ends the wait.
#[test]
fn endless_bytes_time_out() {
    let mut sensor = Tof400f::new(Babbler, NoDelay);

    assert_eq!(sensor.distance(), Err(Error::Timeout), "byte budget");
}
