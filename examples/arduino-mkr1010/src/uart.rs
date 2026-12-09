//! An interrupt-buffered UART on `embedded-io` 0.7, as the TOF400F driver needs it.
//!
//! The SAMD21 UART holds two received bytes. The driver sleeps 1 ms between polls, while a
//! byte takes 87 µs at 115200 baud. The `SERCOM5` interrupt moves each byte into a ring
//! buffer, so nothing overruns.

use core::cell::RefCell;
use core::convert::Infallible;

use atsamd_hal::ehal_nb::serial::{Read as _, Write as _};
use atsamd_hal::gpio::{PB22, PB23};
use atsamd_hal::nb;
use atsamd_hal::pac::interrupt;
use atsamd_hal::sercom::Sercom5;
use atsamd_hal::sercom::uart::{self, Flags, RxDuplex, TxDuplex};
use critical_section::Mutex;
use heapless::Deque;

/// The pads of the MKR `Serial1` pins: RX on D13 (PB23), TX on D14 (PB22).
pub type Pads = uart::PadsFromIds<Sercom5, PB23, PB22>;

/// The UART configuration.
pub type Config = uart::Config<Pads>;

/// The receive half of the UART, owned by the interrupt.
type Rx = uart::Uart<Config, RxDuplex>;

/// The transmit half of the UART.
pub type Tx = uart::Uart<Config, TxDuplex>;

/// The receive half and the bytes it has received.
struct Receiver {
    /// The receive half of the UART.
    rx: Rx,
    /// Received bytes, oldest first.
    buffer: Deque<u8, 256>,
    /// The number of bytes lost to a full buffer or a UART error.
    lost: u32,
}

/// The receiver, `None` until [`BufferedUart::new`].
static RECEIVER: Mutex<RefCell<Option<Receiver>>> = Mutex::new(RefCell::new(None));

/// The host side of the UART to the TOF400F.
pub struct BufferedUart {
    /// The transmit half.
    tx: Tx,
}

impl BufferedUart {
    /// Splits `uart`, hands the receive half to the interrupt and enables the RX interrupt.
    /// Unmask `SERCOM5` in the NVIC afterwards.
    pub fn new(mut uart: uart::Uart<Config, uart::Duplex>) -> Self {
        uart.enable_interrupts(Flags::RXC);
        let (rx, tx) = uart.split();
        let receiver = Receiver {
            rx,
            buffer: Deque::new(),
            lost: 0,
        };

        critical_section::with(|cs| RECEIVER.borrow_ref_mut(cs).replace(receiver));
        Self { tx }
    }
}

/// Returns the number of receive errors and bytes dropped from a full buffer so far.
pub fn lost() -> u32 {
    critical_section::with(|cs| RECEIVER.borrow_ref(cs).as_ref().map_or(0, |r| r.lost))
}

impl embedded_io::ErrorType for BufferedUart {
    type Error = Infallible;
}

impl embedded_io::Read for BufferedUart {
    /// Returns the buffered bytes; `Ok(0)` if there are none. Check `read_ready` first.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Infallible> {
        critical_section::with(|cs| {
            let mut receiver = RECEIVER.borrow_ref_mut(cs);
            let Some(receiver) = receiver.as_mut() else {
                return Ok(0);
            };
            let mut count = 0;

            for slot in buf.iter_mut() {
                let Some(byte) = receiver.buffer.pop_front() else {
                    break;
                };
                *slot = byte;
                count += 1;
            }

            Ok(count)
        })
    }
}

impl embedded_io::ReadReady for BufferedUart {
    fn read_ready(&mut self) -> Result<bool, Infallible> {
        Ok(critical_section::with(|cs| {
            RECEIVER
                .borrow_ref(cs)
                .as_ref()
                .is_some_and(|r| !r.buffer.is_empty())
        }))
    }
}

impl embedded_io::Write for BufferedUart {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Infallible> {
        for &byte in buf {
            let _ = nb::block!(self.tx.write(byte));
        }

        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        let _ = nb::block!(self.tx.flush());
        Ok(())
    }
}

/// Moves every received byte into the buffer.
#[interrupt]
fn SERCOM5() {
    critical_section::with(|cs| {
        let mut receiver = RECEIVER.borrow_ref_mut(cs);
        let Some(receiver) = receiver.as_mut() else {
            return;
        };

        loop {
            match receiver.rx.read() {
                Ok(byte) => {
                    if receiver.buffer.push_back(byte).is_err() {
                        receiver.lost += 1;
                    }
                }
                Err(nb::Error::WouldBlock) => break,
                Err(nb::Error::Other(_)) => {
                    // The status error bits stay set until cleared, which would spin here.
                    receiver.rx.flush_rx_buffer();
                    receiver.lost += 1;
                }
            }
        }
    });
}
