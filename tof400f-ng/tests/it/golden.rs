//! Frames copied byte for byte from the vendor manual §3.1 and its serial capture (§4.1.2).

use tof400f_ng::commands::{
    BaudRate, Distance, I2cPassthrough, OutputPeriod, RangeMode, Read, SlaveAddress, Special, Write,
};
use tof400f_ng::modbus::{Decoder, Frame, encode};

/// Returns slave `address`.
#[expect(clippy::unwrap_used, reason = "the tests pass only unicast addresses")]
fn slave(address: u8) -> SlaveAddress {
    SlaveAddress::new(address).unwrap()
}

/// Test: every request example of the manual, CRC included.
#[test]
fn requests_match_the_manual() {
    let cases: [([u8; 8], [u8; 8]); 8] = [
        (
            encode(slave(1), &Read::<Distance>::new()),
            [0x01, 0x03, 0x00, 0x10, 0x00, 0x01, 0x85, 0xCF],
        ),
        (
            encode(slave(1), &Write(RangeMode::LongDistance)),
            [0x01, 0x06, 0x00, 0x04, 0x00, 0x01, 0x09, 0xCB],
        ),
        (
            encode(slave(2), &Write(Special::Reboot)),
            [0x02, 0x06, 0x00, 0x01, 0x10, 0x00, 0xD5, 0xF9],
        ),
        (
            encode(slave(1), &Write(slave(4))),
            [0x01, 0x06, 0x00, 0x02, 0x00, 0x04, 0x29, 0xC9],
        ),
        (
            encode(slave(4), &Write(BaudRate::Baud9600)),
            [0x04, 0x06, 0x00, 0x03, 0x00, 0x02, 0xF8, 0x5E],
        ),
        (
            encode(slave(1), &Write(OutputPeriod { millis: 500 })),
            [0x01, 0x06, 0x00, 0x05, 0x01, 0xF4, 0x99, 0xDC],
        ),
        (
            encode(slave(1), &Write(I2cPassthrough(true))),
            [0x01, 0x06, 0x00, 0x09, 0x00, 0x01, 0x98, 0x08],
        ),
        (
            encode(slave(1), &Write(Special::Ping)),
            [0x01, 0x06, 0x00, 0x01, 0x00, 0x00, 0xD8, 0x0A],
        ),
    ];

    for (encoded, manual) in cases {
        assert_eq!(encoded, manual, "{manual:02X?}");
    }
}

/// Test: the replies of the manual and the capture decode.
#[test]
fn replies_decode() {
    let stream = [
        0x01, 0x03, 0x02, 0x00, 0x15, 0x79, 0x8B, // manual: 21 mm
        0x01, 0x06, 0x00, 0x04, 0x00, 0x01, 0x09, 0xCB, // manual: echo of "set mode"
        0x01, 0x03, 0x02, 0x00, 0x37, 0xF9, 0x92, // capture: 55 mm
        0x01, 0x03, 0x02, 0x00, 0x33, 0xF8, 0x51, // capture: unrequested output, 51 mm
    ];
    let mut decoder = Decoder::new();
    let frames: Vec<Frame> = stream
        .into_iter()
        .filter_map(|byte| decoder.push(byte))
        .collect();

    assert_eq!(
        frames,
        [
            Frame::Read {
                address: 1,
                value: 21
            },
            Frame::Written {
                address: 1,
                register: 4,
                value: 1
            },
            Frame::Read {
                address: 1,
                value: 55
            },
            Frame::Read {
                address: 1,
                value: 51
            },
        ],
        "frames"
    );
}

/// Test: an exception response decodes.
#[test]
fn exception_decodes() {
    let mut decoder = Decoder::new();
    let frame = [0x01, 0x86, 0x02]
        .into_iter()
        .chain(tof400f_ng::modbus::crc16(&[0x01, 0x86, 0x02]).to_le_bytes())
        .find_map(|byte| decoder.push(byte));

    assert_eq!(
        frame,
        Some(Frame::Exception {
            address: 1,
            function: tof400f_ng::commands::Function::WriteSingleRegister,
            code: 2
        }),
        "exception"
    );
}
