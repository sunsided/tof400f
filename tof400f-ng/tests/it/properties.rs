//! Property tests of the Modbus framing.

use proptest::prelude::*;
use tof400f_ng::commands::{OutputPeriod, SlaveAddress, Write};
use tof400f_ng::modbus::{Decoder, Frame, crc16, encode};

proptest! {
    /// Test: the decoder never panics on any byte stream.
    #[test]
    fn decoder_is_total(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let mut decoder = Decoder::new();
        for byte in bytes {
            let _frame = decoder.push(byte);
        }
    }

    /// Test: every encoded write decodes as its own echo, after any noise prefix that holds
    /// no frame.
    #[test]
    fn encoded_writes_decode(address in 1_u8..=247, millis: u16, noise in proptest::collection::vec(any::<u8>(), 0..8)) {
        let frame = encode(SlaveAddress::new(address).unwrap(), &Write(OutputPeriod { millis }));
        prop_assert_eq!(crc16(&frame), 0);

        let mut decoder = Decoder::new();
        let noise_frames = noise.iter().filter_map(|&byte| decoder.push(byte)).count();
        let decoded = frame.iter().filter_map(|&byte| decoder.push(byte)).last();

        if noise_frames == 0 {
            prop_assert_eq!(decoded, Some(Frame::Written { address, register: 0x0005, value: millis }));
        }
    }
}
