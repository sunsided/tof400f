//! The frames the MKR firmware streams to the viewer over USB serial.
//!
//! A frame is a [`Frame`] in [postcard], followed by its CRC-16/MODBUS (little-endian), the
//! whole encoded with COBS and ended by a zero byte:
//!
//! ```text
//! COBS( postcard(Frame) | crc16 LE ) 00
//! ```
//!
//! Text lines on the same port (the check report) contain no zero byte. The receiver splits
//! the stream at zero bytes; a piece that does not decode is text, not a frame.
//!
//! ```
//! use tof400f_wire::{Frame, Reading, decode, encode, MAX_ENCODED_LEN};
//!
//! let frame = Frame { sequence: 7, reading: Reading::Distance { millimeters: 951 } };
//! let mut buffer = [0; MAX_ENCODED_LEN];
//! let encoded = encode(&frame, &mut buffer).unwrap();
//!
//! assert_eq!(encoded.last(), Some(&0));
//! assert_eq!(decode(&encoded[..encoded.len() - 1]), Ok(frame));
//! ```

#![no_std]
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use tof400f_ng::modbus::crc16;

/// The largest postcard encoding of a [`Frame`], in bytes.
pub const MAX_FRAME_LEN: usize = 16;

/// The largest COBS-encoded frame with its CRC and the zero terminator, in bytes.
pub const MAX_ENCODED_LEN: usize = corncobs::max_encoded_len(MAX_FRAME_LEN + 2);

/// One reading from the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    /// Counts up by one per frame, wrapping. A gap means lost frames.
    pub sequence: u32,
    /// The reading, or why there is none.
    pub reading: Reading,
}

/// The result of one distance request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    /// The module answered with a distance.
    Distance {
        /// The distance in millimeters.
        millimeters: u16,
    },
    /// The module answered, but has no valid measurement (`0xFFFF`), for example with a
    /// target too close.
    Invalid,
    /// The module did not answer in time.
    Timeout,
    /// The module answered with something else: an exception, a wrong echo, a bad value.
    Error,
}

/// Why [`encode`] failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The output buffer is shorter than [`MAX_ENCODED_LEN`].
    BufferTooSmall,
}

/// Why [`decode`] failed: the bytes are no frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Not valid COBS, or longer than a frame.
    Cobs,
    /// The CRC does not match.
    Crc,
    /// The CRC matches, but the payload is no [`Frame`].
    Payload,
}

/// Encodes `frame` into `out`, zero terminator included, and returns the used part.
///
/// # Errors
///
/// [`EncodeError::BufferTooSmall`] if `out` is shorter than [`MAX_ENCODED_LEN`].
pub fn encode<'a>(frame: &Frame, out: &'a mut [u8]) -> Result<&'a [u8], EncodeError> {
    if out.len() < MAX_ENCODED_LEN {
        return Err(EncodeError::BufferTooSmall);
    }

    let mut raw = [0; MAX_FRAME_LEN + 2];
    let payload_len = postcard::to_slice(frame, &mut raw[..MAX_FRAME_LEN])
        .map_err(|_| EncodeError::BufferTooSmall)?
        .len();
    let crc = crc16(&raw[..payload_len]).to_le_bytes();
    raw[payload_len..payload_len + 2].copy_from_slice(&crc);

    let used = corncobs::encode_buf(&raw[..payload_len + 2], out);
    Ok(&out[..used])
}

/// Decodes one COBS piece, without its zero terminator.
///
/// # Errors
///
/// A [`DecodeError`] when the piece is not a frame, for example a line of text.
pub fn decode(encoded: &[u8]) -> Result<Frame, DecodeError> {
    if encoded.len() >= MAX_ENCODED_LEN {
        return Err(DecodeError::Cobs);
    }

    // corncobs expects the zero terminator, which the receiver split off.
    let mut raw = [0; MAX_ENCODED_LEN];
    raw[..encoded.len()].copy_from_slice(encoded);
    let len =
        corncobs::decode_in_place(&mut raw[..=encoded.len()]).map_err(|_| DecodeError::Cobs)?;
    let Some(payload_len) = len.checked_sub(2) else {
        return Err(DecodeError::Cobs);
    };
    let (payload, crc) = raw[..len].split_at(payload_len);

    if crc16(payload).to_le_bytes() != crc {
        return Err(DecodeError::Crc);
    }

    postcard::from_bytes(payload).map_err(|_| DecodeError::Payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every reading kind round-trips, at the largest sequence number.
    #[test]
    fn round_trips() {
        for reading in [
            Reading::Distance {
                millimeters: u16::MAX,
            },
            Reading::Invalid,
            Reading::Timeout,
            Reading::Error,
        ] {
            let frame = Frame {
                sequence: u32::MAX,
                reading,
            };
            let mut buffer = [0; MAX_ENCODED_LEN];
            let encoded = encode(&frame, &mut buffer).expect("buffer is large enough");

            assert!(
                !encoded[..encoded.len() - 1].contains(&0),
                "no zero before the end"
            );
            assert_eq!(decode(&encoded[..encoded.len() - 1]), Ok(frame));
        }
    }

    /// A text line is not taken for a frame.
    #[test]
    fn rejects_text() {
        assert!(decode(b"PASS  ping (0x0001 = 0x0000, echo): Ok(())\r\n").is_err());
        assert!(decode(b"951 mm\r\n").is_err());
    }

    /// A flipped bit fails the CRC.
    #[test]
    fn rejects_corruption() {
        let frame = Frame {
            sequence: 1,
            reading: Reading::Distance { millimeters: 951 },
        };
        let mut buffer = [0; MAX_ENCODED_LEN];
        let len = encode(&frame, &mut buffer)
            .expect("buffer is large enough")
            .len();
        buffer[2] ^= 0x10;

        assert!(decode(&buffer[..len - 1]).is_err());
    }
}
