//! Minecraft Java 1.8.9 (protocol version 47) wire types, VarInt, bounded NBT, chat components,
//! and packet codecs.
//!
//! This crate is strictly headless: it must never depend on windowing, rendering, or networking.

pub mod chat;
pub mod codec;
pub mod nbt;
pub mod packets;

use thiserror::Error;

pub use chat::{ChatClickEvent, ChatComponent, is_safe_chat_url, strip_legacy_formatting};
pub use codec::{
    BlockPos, MAX_PAYLOAD_BYTES, MAX_STRING_BYTES, PacketReader, PacketWriter, decode_varint,
    encode_varint,
};
pub use nbt::{
    MAX_NBT_BYTES, MAX_NBT_DEPTH, MAX_NBT_ELEMENTS, NamedNbt, NbtTag, decode_named_nbt,
    encode_named_nbt,
};
pub use packets::{
    ChunkColumnData, ConnectionState, EntityActionKind, HandshakePacket, LoginClientbound,
    LoginServerbound, MultiBlockRecord, NextState, PlayClientbound, PlayServerbound,
    ServerStatusInfo, StatusClientbound, StatusServerbound, chunk_column_byte_len,
};

/// Official protocol version number for Minecraft Java 1.8.9.
pub const PROTOCOL_VERSION_1_8_9: i32 = 47;

/// Honest client brand sent via `MC|Brand` (never spoof vanilla).
pub const CLIENT_BRAND: &str = "toco";

/// Errors produced when decoding or validating untrusted protocol payloads.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    /// A VarInt exceeded the 5-byte maximum defined by the Minecraft protocol.
    #[error("varint exceeds 5 bytes")]
    VarIntTooLong,
    /// A VarLong exceeded the 10-byte maximum.
    #[error("varlong exceeds 10 bytes")]
    VarLongTooLong,
    /// Input buffer ended before a complete value could be decoded.
    #[error("unexpected end of buffer")]
    UnexpectedEof,
    /// Boolean byte was neither `0` nor `1`.
    #[error("invalid boolean byte: {0}")]
    InvalidBool(u8),
    /// A prefixed length field was negative.
    #[error("negative length field: {0}")]
    NegativeLength(i32),
    /// A decoded field exceeded its safety bound.
    #[error("payload length {actual} exceeds limit {limit}")]
    LengthExceedsLimit { actual: usize, limit: usize },
    /// String payload was not valid UTF-8.
    #[error("invalid UTF-8 string")]
    InvalidUtf8,
    /// JSON payload (chat or status) was malformed.
    #[error("invalid JSON payload: {0}")]
    InvalidJson(String),
    /// Chat component nesting exceeded [`chat::MAX_CHAT_DEPTH`].
    #[error("chat component nesting exceeds safety limit")]
    ChatDepthExceeded,
    /// Unknown or disallowed NBT tag ID.
    #[error("invalid NBT tag id: {0}")]
    InvalidNbtTag(u8),
    /// NBT compound/list nesting exceeded [`MAX_NBT_DEPTH`].
    #[error("NBT nesting exceeds safety limit")]
    NbtDepthExceeded,
    /// NBT tree exceeded [`MAX_NBT_ELEMENTS`].
    #[error("NBT element count exceeds safety limit")]
    NbtElementLimitExceeded,
    /// Handshake next_state was neither 1 (Status) nor 2 (Login).
    #[error("invalid handshake next state: {0}")]
    InvalidNextState(i32),
    /// Unexpected packet ID for the current connection state.
    #[error("unexpected packet id 0x{id:02X} in state {state:?}")]
    UnexpectedPacketId { state: ConnectionState, id: i32 },
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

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

    proptest! {
        #[test]
        fn random_bytes_never_panic_any_protocol_decoder(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
            let _ = decode_varint(&bytes);
            let _ = decode_named_nbt(&bytes);
            let _ = HandshakePacket::decode(&bytes);
            let _ = StatusClientbound::decode(&bytes);
            let _ = StatusServerbound::decode(&bytes);
            let _ = LoginClientbound::decode(&bytes);
            let _ = LoginServerbound::decode(&bytes);
            let _ = PlayClientbound::decode(&bytes);
            let _ = PlayServerbound::decode(&bytes);
            if let Ok(s) = std::str::from_utf8(&bytes) {
                let _ = ChatComponent::from_json_str(s);
                let _ = ServerStatusInfo::from_json_str(s);
            }
        }
    }
}
