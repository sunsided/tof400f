//! The UART driver body, shared by the blocking and the async driver.
//!
//! [`define_serial_driver!`] expands once with plain functions on
//! [`Interface`](crate::Interface) and once with `async` functions on
//! [`AsyncInterface`](crate::AsyncInterface), inserting `.await` after every port and delay
//! access. Frame matching lives outside the macro, in [`Expect::accept`].

use tof400f_commands::{BaudRate, Function, ValueError};

use crate::modbus::Frame;

/// The default time the driver waits for a response, in milliseconds.
///
/// Longer than one measurement in long-distance mode (200 ms) plus the frames on the line.
pub const DEFAULT_TIMEOUT_MS: u32 = 500;

/// The time the driver sleeps when no byte is ready, in microseconds.
pub(crate) const POLL_INTERVAL_US: u32 = 1_000;

/// An error of the UART driver.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<E> {
    /// A serial port error.
    Io(E),
    /// No response arrived in time: wrong slave address, wrong baud rate, a module in
    /// I²C mode, or no module.
    Timeout,
    /// The module answered with a Modbus exception.
    Exception {
        /// The function that failed.
        function: Function,
        /// The Modbus exception code: `1` illegal function, `2` illegal data address,
        /// `3` illegal data value, `4` device failure.
        code: u8,
    },
    /// The echo of a write carries another value than the request.
    Echo {
        /// The register word the driver sent.
        sent: u16,
        /// The register word the module echoed.
        echoed: u16,
    },
    /// A register holds a word that is not a documented value.
    Value(ValueError),
}

impl<E> From<ValueError> for Error<E> {
    fn from(error: ValueError) -> Self {
        Self::Value(error)
    }
}

/// The response that a request waits for.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Expect {
    /// A read reply from `address`.
    Read {
        /// The slave address of the module.
        address: u8,
    },
    /// The echo of a write of `value` to `register`.
    Echo {
        /// The slave address of the module.
        address: u8,
        /// A second address to accept: the new address after a write to the address
        /// register. The vendor manual does not say which address the echo carries.
        new_address: Option<u8>,
        /// The register address.
        register: u16,
        /// The register word that was sent.
        value: u16,
    },
}

impl Expect {
    /// Returns the result that `frame` gives, or `None` if the frame is not the response.
    ///
    /// Frames of other slaves and unrequested output during a write are skipped.
    pub(crate) fn accept<E>(self, frame: Frame) -> Option<Result<u16, Error<E>>> {
        match (self, frame) {
            (
                Self::Read { address },
                Frame::Read {
                    address: from,
                    value,
                },
            ) if from == address => Some(Ok(value)),
            (
                Self::Echo {
                    register,
                    value: sent,
                    ..
                },
                Frame::Written {
                    address: from,
                    register: echoed_register,
                    value,
                },
            ) if self.is_from(from) && echoed_register == register => Some(if value == sent {
                Ok(value)
            } else {
                Err(Error::Echo {
                    sent,
                    echoed: value,
                })
            }),
            (
                _,
                Frame::Exception {
                    address: from,
                    function,
                    code,
                },
            ) if self.is_from(from) && function == self.function() => {
                Some(Err(Error::Exception { function, code }))
            }
            _ => None,
        }
    }

    /// Returns `true` if a frame from `address` can be the response.
    fn is_from(self, from: u8) -> bool {
        match self {
            Self::Read { address } => from == address,
            Self::Echo {
                address,
                new_address,
                ..
            } => from == address || Some(from) == new_address,
        }
    }

    /// Returns the function of the request.
    const fn function(self) -> Function {
        match self {
            Self::Read { .. } => Function::ReadHoldingRegisters,
            Self::Echo { .. } => Function::WriteSingleRegister,
        }
    }
}

/// Counts the time that a wait for a response has used, against its timeout.
///
/// Only the sleeps between polls count as time: the bytes that arrive during a sleep took
/// that same time on the line. Bytes have their own budget, so a port that is never idle
/// still ends the wait.
#[derive(Debug, Copy, Clone)]
pub(crate) struct Deadline {
    /// The time left, in microseconds, spent by polls without a byte.
    remaining_us: u32,
    /// The bytes still accepted: twice what the line carries within the timeout.
    remaining_bytes: u32,
}

impl Deadline {
    /// Starts a wait of `timeout_ms` milliseconds on a line of `baud`.
    pub(crate) const fn after_ms(timeout_ms: u32, baud: BaudRate) -> Self {
        let remaining_us = timeout_ms.saturating_mul(1_000);
        let line_bytes = match remaining_us.checked_div(byte_time_us(baud)) {
            Some(bytes) => bytes,
            None => 0,
        };

        Self {
            remaining_us,
            remaining_bytes: line_bytes.saturating_mul(2),
        }
    }

    /// Counts one received byte. Returns `false` once the byte budget is used up.
    pub(crate) const fn byte(&mut self) -> bool {
        let left = self.remaining_bytes > 0;
        self.remaining_bytes = self.remaining_bytes.saturating_sub(1);
        left
    }

    /// Counts one poll interval without a byte. Returns `false` once the time is up.
    pub(crate) const fn idle(&mut self) -> bool {
        let left = self.remaining_us > 0;
        self.remaining_us = self.remaining_us.saturating_sub(POLL_INTERVAL_US);
        left
    }
}

/// Returns the time one byte takes on the line at `baud`, 8N1 (10 bits), in microseconds,
/// rounded up.
const fn byte_time_us(baud: BaudRate) -> u32 {
    match baud {
        BaudRate::Baud115200 => 87,
        BaudRate::Baud38400 => 261,
        BaudRate::Baud9600 => 1_042,
    }
}

/// Defines the UART driver struct and its methods.
///
/// `$iface` is the interface trait, `$delay` the delay trait, `$($async)?` is empty or
/// `async`, and `$($await)*` is empty or `.await`.
macro_rules! define_serial_driver {
    ($iface:path, $delay:path, [$($async:tt)?], [$($await:tt)*]) => {
        use $crate::modbus::{self, Decoder};
        use $crate::serial::{Deadline, Error, Expect, DEFAULT_TIMEOUT_MS};
        use hardware_commands::{Command, Query};
        use tof400f_commands::{
            BaudRate, Distance, Read, Readable, Register, SlaveAddress, Special, Writable, Write,
        };

        /// TOF400F driver for the Modbus RTU protocol on the UART, on serial port `S` with
        /// delay `D`.
        ///
        /// Each call sends one request and waits for its response. Frames of other slaves
        /// on a shared RS-485 bus are skipped.
        ///
        /// ```mermaid
        /// sequenceDiagram
        ///     participant Host
        ///     participant TOF400F
        ///     Host->>TOF400F: addr 03 0010 0001 CRC (read distance)
        ///     TOF400F-->>Host: addr 03 02 value CRC
        ///     Host->>TOF400F: addr 06 0004 0001 CRC (write range mode)
        ///     TOF400F-->>Host: addr 06 0004 0001 CRC (echo)
        ///     Note over TOF400F: with OutputPeriod set
        ///     TOF400F-->>Host: addr 03 02 value CRC, every period
        /// ```
        ///
        /// While [`OutputPeriod`](tof400f_commands::OutputPeriod) is on, the unrequested
        /// output looks like a read reply. [`distance`](Self::distance) and
        /// [`next_output`](Self::next_output) are still correct. To read another register,
        /// turn the output off first.
        #[derive(Debug)]
        pub struct Tof400f<S, D> {
            /// The serial port: 115200 baud, 8N1 by default.
            serial: S,
            /// The delay the driver sleeps on while no byte is ready.
            delay: D,
            /// Finds response frames in the received bytes.
            decoder: Decoder,
            /// The slave address of the module.
            address: SlaveAddress,
            /// The time to wait for a response, in milliseconds.
            timeout_ms: u32,
            /// The baud rate of the port; sets the byte budget of a wait.
            baud: BaudRate,
        }

        impl<S, D> Tof400f<S, D>
        where
            S: $iface,
            D: $delay,
        {
            /// Creates the driver for the factory slave address `1`. Performs no port
            /// access.
            pub const fn new(serial: S, delay: D) -> Self {
                Self::with_address(serial, delay, SlaveAddress::DEFAULT)
            }

            /// Creates the driver for the slave at `address`. Performs no port access.
            pub const fn with_address(serial: S, delay: D, address: SlaveAddress) -> Self {
                Self {
                    serial,
                    delay,
                    decoder: Decoder::new(),
                    address,
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                    baud: BaudRate::Baud115200,
                }
            }

            /// Consumes the driver and returns the serial port and the delay.
            pub fn release(self) -> (S, D) {
                (self.serial, self.delay)
            }

            /// Returns the slave address the driver talks to.
            pub const fn address(&self) -> SlaveAddress {
                self.address
            }

            /// Sets the time to wait for a response, in milliseconds.
            pub const fn set_timeout_ms(&mut self, timeout_ms: u32) {
                self.timeout_ms = timeout_ms;
            }

            /// Tells the driver the baud rate of the port. Changes no module setting.
            ///
            /// The driver uses it to bound a wait on a port that is never idle.
            pub const fn set_line_baud(&mut self, baud: BaudRate) {
                self.baud = baud;
            }

            /// Reads the last measured distance.
            ///
            /// # Errors
            ///
            /// As [`read`](Self::read).
            pub $($async)? fn distance(&mut self) -> Result<Distance, Error<S::Error>> {
                self.read::<Distance>()$($await)*
            }

            /// Waits for the next unrequested distance output and returns it. Sends nothing.
            ///
            /// Needs a non-zero [`OutputPeriod`](tof400f_commands::OutputPeriod); set the
            /// timeout longer than the period.
            ///
            /// # Errors
            ///
            /// - [`Error::Io`] on a port error.
            /// - [`Error::Timeout`] if no output arrives in time.
            pub $($async)? fn next_output(&mut self) -> Result<Distance, Error<S::Error>> {
                let expect = Expect::Read { address: self.address.get() };
                let value = self.await_response(expect)$($await)*?;

                Ok(Distance { millimeters: value })
            }

            /// Reads the register `R`.
            ///
            /// # Errors
            ///
            /// - [`Error::Io`] on a port error.
            /// - [`Error::Timeout`] if no reply arrives in time.
            /// - [`Error::Exception`] if the module rejects the request.
            /// - [`Error::Value`] if the register holds an undocumented word.
            pub $($async)? fn read<R: Readable>(&mut self) -> Result<R, Error<S::Error>> {
                let request = modbus::encode(self.address, &Read::<R>::new());
                let expect = Expect::Read { address: self.address.get() };
                let word = self.transact(&request, expect)$($await)*?;

                Ok(Read::<R>::decode(&word)?)
            }

            /// Writes `value` to its register and checks the echo.
            ///
            /// The module stores the value in flash at once. After a write of
            /// [`SlaveAddress`] the driver talks to the new address. A
            /// [`BaudRate`] or [`I2cPassthrough`](tof400f_commands::I2cPassthrough) takes
            /// effect only after [`Special::Reboot`].
            ///
            /// # Errors
            ///
            /// - [`Error::Io`] on a port error.
            /// - [`Error::Timeout`] if no echo arrives in time.
            /// - [`Error::Exception`] if the module rejects the request.
            /// - [`Error::Echo`] if the echo carries another value.
            pub $($async)? fn write<R: Writable>(&mut self, value: R) -> Result<(), Error<S::Error>> {
                let command = Write(value);
                let request = modbus::encode(self.address, &command);
                let word = value.to_bits();
                let new_address = Self::new_address::<R>(word);
                let expect = Expect::Echo {
                    address: self.address.get(),
                    new_address: new_address.map(SlaveAddress::get),
                    register: Write::<R>::OPCODE.register,
                    value: word,
                };

                self.transact(&request, expect)$($await)*?;

                if let Some(address) = new_address {
                    self.address = address;
                }

                Ok(())
            }

            /// Tests the communication ([`Special::Ping`]).
            ///
            /// # Errors
            ///
            /// As [`write`](Self::write).
            pub $($async)? fn ping(&mut self) -> Result<(), Error<S::Error>> {
                self.write(Special::Ping)$($await)*
            }

            /// Returns the new slave address if `R` is the address register.
            fn new_address<R: Register>(word: u16) -> Option<SlaveAddress> {
                if R::ADDRESS != SlaveAddress::ADDRESS {
                    return None;
                }

                u8::try_from(word).ok().and_then(SlaveAddress::new)
            }

            /// Drops stale input, sends `request` and waits for the response `expect`.
            ///
            /// # Errors
            ///
            /// As [`await_response`](Self::await_response), plus [`Error::Io`] on a send
            /// error.
            $($async)? fn transact(&mut self, request: &[u8], expect: Expect) -> Result<u16, Error<S::Error>> {
                self.discard_input()$($await)*?;
                self.serial.send(request)$($await)*.map_err(Error::Io)?;

                self.await_response(expect)$($await)*
            }

            /// Reads and drops the bytes that wait in the port, so an old frame cannot pass
            /// for the response.
            ///
            /// # Errors
            ///
            /// [`Error::Io`] on a port error, [`Error::Timeout`] if the port never runs
            /// empty.
            $($async)? fn discard_input(&mut self) -> Result<(), Error<S::Error>> {
                let mut deadline = Deadline::after_ms(self.timeout_ms, self.baud);

                while self.serial.try_receive()$($await)*.map_err(Error::Io)?.is_some() {
                    if !deadline.byte() {
                        return Err(Error::Timeout);
                    }
                }

                self.decoder.reset();
                Ok(())
            }

            /// Feeds received bytes to the decoder until the response `expect` arrives.
            ///
            /// # Errors
            ///
            /// - [`Error::Io`] on a port error.
            /// - [`Error::Timeout`] if the response does not arrive within the timeout.
            /// - [`Error::Exception`] or [`Error::Echo`] from the response.
            $($async)? fn await_response(&mut self, expect: Expect) -> Result<u16, Error<S::Error>> {
                let mut deadline = Deadline::after_ms(self.timeout_ms, self.baud);

                loop {
                    match self.serial.try_receive()$($await)*.map_err(Error::Io)? {
                        Some(byte) => {
                            if let Some(result) = self.decoder.push(byte).and_then(|frame| expect.accept(frame)) {
                                return result;
                            }

                            if !deadline.byte() {
                                return Err(Error::Timeout);
                            }
                        }
                        None => {
                            if !deadline.idle() {
                                return Err(Error::Timeout);
                            }

                            self.delay.delay_us($crate::serial::POLL_INTERVAL_US)$($await)*;
                        }
                    }
                }
            }
        }
    };
}

pub(crate) use define_serial_driver;
