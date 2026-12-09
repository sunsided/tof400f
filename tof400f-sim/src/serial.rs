//! The serial port to a [`Tof400fModel`].

use core::cell::RefCell;
use core::convert::Infallible;

use crate::Tof400fModel;

/// A serial port connected to a [`Tof400fModel`]: the host side of the UART.
///
/// Writes go to the model's receiver. Reads return what the model has sent. A read never
/// waits: it returns `Ok(0)` when nothing is pending, so check
/// [`ReadReady`](embedded_io::ReadReady) first.
#[derive(Debug, Clone, Copy)]
pub struct FakeSerial<'a> {
    /// The model at the other end of the line.
    model: &'a RefCell<Tof400fModel>,
}

impl<'a> FakeSerial<'a> {
    /// Connects a port to `model`.
    #[must_use]
    pub const fn new(model: &'a RefCell<Tof400fModel>) -> Self {
        Self { model }
    }

    /// Moves pending bytes from the model into `buf` and returns how many.
    fn take(self, buf: &mut [u8]) -> usize {
        self.model.borrow_mut().transmit(buf)
    }

    /// Hands `bytes` to the model's receiver.
    fn give(self, bytes: &[u8]) -> usize {
        self.model.borrow_mut().receive(bytes);
        bytes.len()
    }
}

impl embedded_io::ErrorType for FakeSerial<'_> {
    type Error = Infallible;
}

impl embedded_io::Read for FakeSerial<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Infallible> {
        Ok(self.take(buf))
    }
}

impl embedded_io::ReadReady for FakeSerial<'_> {
    fn read_ready(&mut self) -> Result<bool, Infallible> {
        Ok(self.model.borrow().has_pending_output())
    }
}

impl embedded_io::Write for FakeSerial<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Infallible> {
        Ok(self.give(buf))
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

impl embedded_io_async::Read for FakeSerial<'_> {
    /// Answers at once: the model never makes the host wait.
    fn read(&mut self, buf: &mut [u8]) -> impl Future<Output = Result<usize, Infallible>> {
        core::future::ready(Ok(self.take(buf)))
    }
}

impl embedded_io_async::Write for FakeSerial<'_> {
    /// Answers at once: the model never makes the host wait.
    fn write(&mut self, buf: &[u8]) -> impl Future<Output = Result<usize, Infallible>> {
        core::future::ready(Ok(self.give(buf)))
    }

    /// Answers at once: nothing is buffered.
    fn flush(&mut self) -> impl Future<Output = Result<(), Infallible>> {
        core::future::ready(Ok(()))
    }
}
