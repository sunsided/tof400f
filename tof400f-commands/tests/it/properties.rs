//! Property tests of the register encodings.

use proptest::prelude::*;
use tof400f_commands::prelude::*;
use tof400f_commands::{BaudRate, OutputPeriod, RangeMode, Read, SlaveAddress, ValueError, Write};

proptest! {
    /// Test: every unicast address encodes to its own word and decodes back.
    #[test]
    fn slave_address_round_trips(address in 1_u8..=247) {
        let value = SlaveAddress::new(address).unwrap();
        let word = u16::from_be_bytes(Write(value).to_bits());
        prop_assert_eq!(Read::<SlaveAddress>::decode(&word), Ok(value));
    }

    /// Test: every output period round-trips through its big-endian word.
    #[test]
    fn output_period_round_trips(millis: u16) {
        let word = u16::from_be_bytes(Write(OutputPeriod { millis }).to_bits());
        prop_assert_eq!(Read::<OutputPeriod>::decode(&word), Ok(OutputPeriod { millis }));
    }

    /// Test: the decoders accept any word without a panic, and report its register.
    #[test]
    fn decoders_are_total(word: u16) {
        let _baud = Read::<BaudRate>::decode(&word).unwrap();
        if let Err(ValueError { register, value }) = Read::<RangeMode>::decode(&word) {
            prop_assert_eq!((register, value), (0x0004, word));
        }
    }
}
