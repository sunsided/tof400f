//! Kani proofs of the Modbus decoder and the VL53L1X conversions.

use crate::modbus::{Decoder, crc16, encode};
use crate::vl53l1x::{offset_mm, offset_word};
use tof400f_commands::{OutputPeriod, SlaveAddress, Write};

/// Proof: the decoder never reads or writes out of bounds, for any 12 bytes.
#[kani::proof]
#[kani::unwind(14)]
fn decoder_never_panics() {
    let mut decoder = Decoder::new();
    let bytes: [u8; 12] = kani::any();

    for byte in bytes {
        let _frame = decoder.push(byte);
    }
}

/// Proof: every encoded request carries a valid CRC.
#[kani::proof]
#[kani::unwind(10)]
fn encoded_requests_check() {
    let address = SlaveAddress::new(kani::any());
    kani::assume(address.is_some());
    let millis: u16 = kani::any();

    let frame = address.map(|address| encode(address, &Write(OutputPeriod { millis })));
    assert_eq!(frame.map(|frame| crc16(&frame)), Some(0), "CRC residue");
}

/// Proof: every offset in range round-trips through its register word.
#[kani::proof]
fn offset_round_trips() {
    let mm: i16 = kani::any();

    if let Some(word) = offset_word(mm) {
        assert_eq!(offset_mm(word), mm, "offset round trip");
    }
}
