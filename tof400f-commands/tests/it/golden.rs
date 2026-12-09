//! Opcodes and register words copied from the examples in the vendor manual §3.1.

use tof400f_commands::prelude::*;
use tof400f_commands::{
    BaudRate, Distance, Function, I2cPassthrough, OffsetCorrection, OutputPeriod, RangeMode, Read,
    Request, SlaveAddress, Special, ValueError, Write,
};

/// Returns the function, register and parameter bytes of a request frame body.
fn body<C>(command: &C) -> (u8, u16, [u8; 2])
where
    C: Command<Opcode = Request> + ToBits<Target = [u8; 2]>,
{
    (
        C::OPCODE.function.code(),
        C::OPCODE.register,
        command.to_bits(),
    )
}

/// Test: every request example of the manual, without the slave address and the CRC.
#[test]
fn requests_match_the_manual() {
    let read_distance = Read::<Distance>::new();
    let slave_four = Write(SlaveAddress::new(4).unwrap());

    assert_eq!(
        body(&read_distance),
        (0x03, 0x0010, [0x00, 0x01]),
        "read distance"
    );
    assert_eq!(
        body(&Write(RangeMode::LongDistance)),
        (0x06, 0x0004, [0x00, 0x01]),
        "set mode"
    );
    assert_eq!(
        body(&Write(Special::Reboot)),
        (0x06, 0x0001, [0x10, 0x00]),
        "restart"
    );
    assert_eq!(
        body(&Write(Special::Ping)),
        (0x06, 0x0001, [0x00, 0x00]),
        "ping"
    );
    assert_eq!(body(&slave_four), (0x06, 0x0002, [0x00, 0x04]), "slave id");
    assert_eq!(
        body(&Write(BaudRate::Baud9600)),
        (0x06, 0x0003, [0x00, 0x02]),
        "9600 baud"
    );
    assert_eq!(
        body(&Write(OutputPeriod { millis: 500 })),
        (0x06, 0x0005, [0x01, 0xF4]),
        "auto output"
    );
    assert_eq!(
        body(&Write(I2cPassthrough(true))),
        (0x06, 0x0009, [0x00, 0x01]),
        "I2C mode"
    );
    assert_eq!(
        body(&Write(Special::RestoreDefaults)).2,
        [0xAA, 0x55],
        "restore"
    );
}

/// Test: the read reply of the manual, `00 15`, is 21 mm.
#[test]
fn distance_decodes() {
    assert_eq!(
        Read::<Distance>::decode(&0x0015),
        Ok(Distance::Millimeters(21)),
        "21 mm"
    );
}

/// Test: `0xFFFF` is no measurement, not 65535 mm.
#[test]
fn invalid_distance_decodes() {
    assert_eq!(
        Read::<Distance>::decode(&0xFFFF),
        Ok(Distance::Invalid),
        "0xFFFF"
    );
}

/// Test: the documented words decode, and undocumented words are errors.
#[test]
fn register_words_decode() {
    assert_eq!(
        Read::<RangeMode>::decode(&0),
        Ok(RangeMode::HighPrecision),
        "mode 0"
    );
    assert_eq!(
        Read::<RangeMode>::decode(&1),
        Ok(RangeMode::LongDistance),
        "mode 1"
    );
    assert_eq!(
        Read::<RangeMode>::decode(&2),
        Err(ValueError {
            register: 0x0004,
            value: 2
        }),
        "mode 2"
    );
    assert_eq!(
        Read::<BaudRate>::decode(&3),
        Ok(BaudRate::Baud115200),
        "others: 115200"
    );
    assert_eq!(Read::<SlaveAddress>::decode(&0).ok(), None, "broadcast");
    assert_eq!(
        Read::<SlaveAddress>::decode(&0x0104).ok(),
        None,
        "wider than a byte"
    );
    assert_eq!(
        Read::<I2cPassthrough>::decode(&1),
        Ok(I2cPassthrough(true)),
        "released"
    );
}

/// Test: the exception code sets the top bit of the function code.
#[test]
fn exception_codes() {
    assert_eq!(
        Function::ReadHoldingRegisters.exception_code(),
        0x83,
        "read"
    );
    assert_eq!(
        Function::WriteSingleRegister.exception_code(),
        0x86,
        "write"
    );
    assert_eq!(
        Function::from_code(0x06),
        Some(Function::WriteSingleRegister),
        "known"
    );
    assert_eq!(Function::from_code(0x10), None, "unknown");
}

/// Test: the offset correction is signed; a module read `0xFFE5`, which is −27.
#[test]
fn offset_correction_is_signed() {
    assert_eq!(
        Read::<OffsetCorrection>::decode(&0xFFE5),
        Ok(OffsetCorrection(-27)),
        "read"
    );
    assert_eq!(
        Write(OffsetCorrection(-27)).to_bits(),
        [0xFF, 0xE5],
        "write"
    );
}
