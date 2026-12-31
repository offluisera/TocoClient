//! Minecraft Java 1.8.9 (protocol version 47) wire types, VarInt, NBT, and chat components.
//!
//! This crate is strictly headless: it must never depend on windowing, rendering, or networking.

use thiserror::Error;

/// Official protocol version number for Minecraft Java 1.8.9.
pub const PROTOCOL_VERSION_1_8_9: i32 = 47;

/// Honest client brand sent via `MC|Brand` (never spoof vanilla).
pub const CLIENT_BRAND: &str = "toco";

/// Errors produced when decoding or validating protocol payloads.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    /// A VarInt exceeded the 5-byte maximum defined by the Minecraft protocol.
    #[error("varint exceeds 5 bytes")]
    VarIntTooLong,
    /// Input buffer ended before a complete value could be decoded.
    #[error("unexpected end of buffer")]
    UnexpectedEof,
}

/// Decodes a Minecraft VarInt from the beginning of `input`, returning `(value, bytes_read)`.
pub fn decode_varint(input: &[u8]) -> Result<(i32, usize), ProtocolError> {
    let mut num_read = 0usize;
    let mut result = 0i32;

    for &byte in input {
        if num_read >= 5 {
            return Err(ProtocolError::VarIntTooLong);
        }
        let value = i32::from(byte & 0x7F);
        result |= value << (7 * num_read);
        num_read += 1;

        if (byte & 0x80) == 0 {
            return Ok((result, num_read));
        }
    }

    Err(ProtocolError::UnexpectedEof)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_protocol_version_47() {
        assert_eq!(decode_varint(&[47]), Ok((PROTOCOL_VERSION_1_8_9, 1)));
    }

    #[test]
    fn rejects_overlong_varint() {
        let bad = [0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
        assert_eq!(decode_varint(&bad), Err(ProtocolError::VarIntTooLong));
    }
}
