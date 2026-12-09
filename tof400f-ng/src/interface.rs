//! The serial port the driver talks to.
//!
//! `embedded-hal` 1.0 has no UART trait, so the driver builds on `embedded-io`. It needs
//! [`ReadReady`](embedded_io::ReadReady) to wait for bytes with a timeout: it polls the port
//! and sleeps 1 ms on the delay when no byte is ready. A buffered UART driver (for example
//! `BufferedUart` in Embassy, or `Uart` in `esp-hal`) provides all three traits.
//!
//! [`Interface`] and [`AsyncInterface`] are implemented for every port with the right traits,
//! so the driver takes the port itself.

/// A blocking serial port: [`embedded_io::Read`], [`embedded_io::Write`] and
/// [`embedded_io::ReadReady`].
pub trait Interface {
    /// The error of the port.
    type Error;

    /// Writes all bytes and flushes the port.
    ///
    /// # Errors
    ///
    /// Returns the port error.
    fn send(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Reads one byte if one is ready, without blocking.
    ///
    /// # Errors
    ///
    /// Returns the port error.
    fn try_receive(&mut self) -> Result<Option<u8>, Self::Error>;
}

impl<S> Interface for S
where
    S: embedded_io::Read + embedded_io::Write + embedded_io::ReadReady,
{
    type Error = S::Error;

    fn send(&mut self, bytes: &[u8]) -> Result<(), S::Error> {
        self.write_all(bytes)?;
        self.flush()
    }

    fn try_receive(&mut self) -> Result<Option<u8>, S::Error> {
        if !self.read_ready()? {
            return Ok(None);
        }

        let mut byte = [0];
        let count = self.read(&mut byte)?;

        Ok((count == 1).then_some(byte[0]))
    }
}

/// An async serial port: [`embedded_io_async::Read`], [`embedded_io_async::Write`] and the
/// blocking [`embedded_io::ReadReady`].
#[cfg(feature = "async")]
#[expect(
    async_fn_in_trait,
    reason = "the driver is generic over the port; callers need no Send bound"
)]
pub trait AsyncInterface {
    /// The error of the port.
    type Error;

    /// Writes all bytes and flushes the port.
    ///
    /// # Errors
    ///
    /// Returns the port error.
    async fn send(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Reads one byte if one is ready. Does not wait for a byte that is not ready.
    ///
    /// # Errors
    ///
    /// Returns the port error.
    async fn try_receive(&mut self) -> Result<Option<u8>, Self::Error>;
}

#[cfg(feature = "async")]
impl<S> AsyncInterface for S
where
    S: embedded_io_async::Read + embedded_io_async::Write + embedded_io::ReadReady,
{
    type Error = S::Error;

    async fn send(&mut self, bytes: &[u8]) -> Result<(), S::Error> {
        self.write_all(bytes).await?;
        self.flush().await
    }

    async fn try_receive(&mut self) -> Result<Option<u8>, S::Error> {
        if !self.read_ready()? {
            return Ok(None);
        }

        let mut byte = [0];
        let count = self.read(&mut byte).await?;

        Ok((count == 1).then_some(byte[0]))
    }
}
