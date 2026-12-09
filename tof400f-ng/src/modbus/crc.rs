//! CRC-16/MODBUS.

/// The reflected generator polynomial of CRC-16/MODBUS, `x^16 + x^15 + x^2 + 1`.
const POLYNOMIAL: u16 = 0xA001;

/// Returns the CRC-16/MODBUS of `bytes` (initial value `0xFFFF`, reflected, no final XOR).
///
/// Modbus sends the CRC low byte first. A frame with its CRC appended has a CRC of `0`.
///
/// # Examples
///
/// ```
/// use tof400f_ng::modbus::crc16;
///
/// // Vendor manual: `01 03 00 10 00 01` carries the CRC bytes `85 CF`.
/// assert_eq!(crc16(&[0x01, 0x03, 0x00, 0x10, 0x00, 0x01]).to_le_bytes(), [0x85, 0xCF]);
/// assert_eq!(crc16(b"123456789"), 0x4B37);
/// ```
#[must_use]
pub fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |crc, &byte| update(crc, byte))
}

/// Feeds one byte into the running CRC `crc`.
const fn update(crc: u16, byte: u8) -> u16 {
    let mut crc = crc ^ u16::from_le_bytes([byte, 0]);
    let mut bits = 8_u8;

    while bits > 0 {
        let carry = crc & 1_u16 != 0;
        crc = crc.wrapping_shr(1_u32);

        if carry {
            crc ^= POLYNOMIAL;
        }

        bits = bits.saturating_sub(1);
    }

    crc
}
