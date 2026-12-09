//! The USB CDC serial port that the check reports on.
//!
//! The USB interrupt polls the device. [`print`] waits up to about 50 ms per chunk for the
//! host to take the output, so a closed terminal does not stall the check forever.

use core::cell::RefCell;
use core::fmt::{self, Write as _};

use atsamd_hal::pac::interrupt;
use atsamd_hal::usb::UsbBus;
use critical_section::Mutex;
use usb_device::bus::UsbBusAllocator;
use usb_device::prelude::*;
use usbd_serial::{SerialPort, USB_CLASS_CDC};

/// The USB device and its serial class, shared with the USB interrupt.
type Device = (UsbDevice<'static, UsbBus>, SerialPort<'static, UsbBus>);

/// The USB device, `None` until [`init`].
static USB: Mutex<RefCell<Option<Device>>> = Mutex::new(RefCell::new(None));

/// Builds the CDC serial device on `allocator`. Enable the `USB` interrupt afterwards.
pub fn init(allocator: &'static UsbBusAllocator<UsbBus>) {
    let serial = SerialPort::new(allocator);
    let device = UsbDeviceBuilder::new(allocator, UsbVidPid(0x16C0, 0x27DD))
        .strings(&[StringDescriptors::new(LangID::EN)
            .manufacturer("tof400f-ng")
            .product("TOF400F check")
            .serial_number("0001")])
        .expect("one string set fits")
        .device_class(USB_CLASS_CDC)
        .build();

    critical_section::with(|cs| USB.borrow_ref_mut(cs).replace((device, serial)));
}

/// Returns `true` once a terminal has opened the port (DTR set).
pub fn is_open() -> bool {
    critical_section::with(|cs| {
        USB.borrow_ref(cs)
            .as_ref()
            .is_some_and(|(_, serial)| serial.dtr())
    })
}

/// Returns the next byte the terminal sent, if any.
pub fn read_byte() -> Option<u8> {
    critical_section::with(|cs| {
        let mut usb = USB.borrow_ref_mut(cs);
        let (_, serial) = usb.as_mut()?;
        let mut byte = [0];

        matches!(serial.read(&mut byte), Ok(1)).then_some(byte[0])
    })
}

/// Writes formatted text to the terminal.
pub fn print(args: fmt::Arguments<'_>) {
    let mut text = heapless::String::<256>::new();
    let _ = text.write_fmt(args);
    let mut rest = text.as_bytes();
    let mut attempts = 0_u32;

    while !rest.is_empty() && attempts < 50_000 {
        let written = critical_section::with(|cs| {
            let mut usb = USB.borrow_ref_mut(cs);
            let Some((device, serial)) = usb.as_mut() else {
                return 0;
            };

            device.poll(&mut [serial]);
            serial.write(rest).unwrap_or(0)
        });

        rest = rest.get(written..).unwrap_or_default();
        attempts += 1;
    }
}

/// Prints a formatted line to the USB terminal.
#[macro_export]
macro_rules! println {
    () => {
        $crate::console::print(format_args!("\r\n"))
    };
    ($($arg:tt)*) => {{
        $crate::console::print(format_args!($($arg)*));
        $crate::console::print(format_args!("\r\n"));
    }};
}

/// Polls the USB device.
#[interrupt]
fn USB() {
    critical_section::with(|cs| {
        if let Some((device, serial)) = USB.borrow_ref_mut(cs).as_mut() {
            device.poll(&mut [serial]);
        }
    });
}
