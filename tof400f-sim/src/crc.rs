//! CRC-16/MODBUS, computed MSB-first on bit-reversed data: written apart from the
//! driver's reflected version, so the two cannot share a bug.

/// The CRC-16/MODBUS polynomial in normal (not reflected) form.
const POLYNOMIAL: u16 = 0x8005;

/// Returns the CRC-16/MODBUS of `bytes`.
pub fn crc16(bytes: &[u8]) -> u16 {
    let crc = bytes.iter().fold(0xFFFF_u16, |crc, &byte| {
        let mut crc = crc ^ u16::from_be_bytes([byte.reverse_bits(), 0]);

        for _ in 0..8_u8 {
            let top = crc & 0x8000 != 0;
            crc = crc.wrapping_shl(1);

            if top {
                crc ^= POLYNOMIAL;
            }
        }

        crc
    });

    crc.reverse_bits()
}

/// Returns `frame` with its CRC appended, low byte first.
pub fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut out = frame.to_vec();
    out.extend(crc16(frame).to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test: the CRC of every frame in the vendor manual.
    #[test]
    fn vendor_frames() {
        for frame in [
            [0x01, 0x03, 0x00, 0x10, 0x00, 0x01, 0x85, 0xCF],
            [0x01, 0x06, 0x00, 0x04, 0x00, 0x01, 0x09, 0xCB],
            [0x02, 0x06, 0x00, 0x01, 0x10, 0x00, 0xD5, 0xF9],
            [0x01, 0x06, 0x00, 0x02, 0x00, 0x04, 0x29, 0xC9],
            [0x04, 0x06, 0x00, 0x03, 0x00, 0x02, 0xF8, 0x5E],
            [0x01, 0x06, 0x00, 0x05, 0x01, 0xF4, 0x99, 0xDC],
            [0x01, 0x06, 0x00, 0x09, 0x00, 0x01, 0x98, 0x08],
            [0x01, 0x06, 0x00, 0x01, 0x00, 0x00, 0xD8, 0x0A],
        ] {
            assert_eq!(with_crc(&frame[..6]), frame, "{frame:02X?}");
        }

        assert_eq!(
            with_crc(&[0x01, 0x03, 0x02, 0x00, 0x15]),
            [0x01, 0x03, 0x02, 0x00, 0x15, 0x79, 0x8B],
            "reply"
        );
    }
}
