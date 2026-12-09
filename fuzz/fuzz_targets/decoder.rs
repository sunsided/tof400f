//! Fuzzes the Modbus response decoder: any byte stream, and checks every frame it finds.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tof400f_ng::modbus::{Decoder, Frame, crc16};

fuzz_target!(|data: &[u8]| {
    let mut decoder = Decoder::new();
    let mut tail: Vec<u8> = Vec::new();

    for &byte in data {
        tail.push(byte);

        if let Some(frame) = decoder.push(byte) {
            let len = match frame {
                Frame::Read { .. } => 7,
                Frame::Written { .. } => 8,
                Frame::Exception { .. } => 5,
            };
            assert!(
                tail.len() >= len,
                "frame longer than the bytes since the last one"
            );
            assert_eq!(crc16(&tail[tail.len() - len..]), 0, "frame CRC");
            tail.clear();
        }
    }
});
