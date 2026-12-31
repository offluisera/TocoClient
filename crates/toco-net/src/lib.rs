//! Networking layer for Minecraft 1.8.9 (protocol 47): SRV resolution, framed TCP transport,
//! AES-128/CFB8 encryption, zlib compression, Server List Ping, and Play entry sessions.

pub mod crypto;
pub mod framing;
pub mod session;
pub mod srv;
pub mod status;

use thiserror::Error;
use toco_protocol::{PROTOCOL_VERSION_1_8_9, ProtocolError};

pub use crypto::{Aes128Cfb8Pair, encrypt_rsa_pkcs1v15, mojang_server_hash};
pub use framing::MinecraftStream;
pub use session::{
    MOJANG_SESSION_JOIN_URL, OnlineCredentials, PlayPosition, PlaySession, SessionEvent,
    SessionInfo,
};
pub use srv::resolve_server_endpoint;
pub use status::{ServerPingReport, ping_server};

/// Default Minecraft server port when no `_minecraft._tcp` SRV record is present.
pub const DEFAULT_MINECRAFT_PORT: u16 = 25_565;

/// Hard upper bound on wire and uncompressed packet payloads accepted from servers (2 MiB).
pub const MAX_PACKET_BYTES: usize = 2 * 1024 * 1024;

/// Errors raised by connection setup, framing, cryptography, or server status queries.
#[derive(Debug, Error)]
pub enum NetError {
    /// Server host address was empty or malformed.
    #[error("invalid server address: {0}")]
    InvalidAddress(String),
    /// Server sent a packet larger than [`MAX_PACKET_BYTES`].
    #[error("packet size {size} exceeds safety limit of {limit} bytes")]
    PacketTooLarge { size: usize, limit: usize },
    /// Wire length header was non-positive or malformed.
    #[error("invalid packet frame length: {0}")]
    InvalidFrameLength(i32),
    /// Network or TCP I/O error.
    #[error("network I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Protocol decoding or validation failure.
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
    /// Zlib compression or decompression error.
    #[error("compression error: {0}")]
    Compression(String),
    /// RSA or AES/CFB8 cryptographic error.
    #[error("cryptography error: {0}")]
    Crypto(String),
    /// Operation timed out waiting for server response.
    #[error("server timed out")]
    Timeout,
    /// Unexpected packet received in the current state.
    #[error("unexpected packet: {0}")]
    UnexpectedPacket(String),
    /// Server closed login/play with a disconnect reason.
    #[error("disconnected by server: {0}")]
    ServerDisconnected(String),
    /// Online-mode server requested Mojang encryption/session auth without credentials.
    #[error(
        "server requires verified Microsoft/Mojang online authentication (server_id='{server_id}')"
    )]
    OnlineAuthRequired { server_id: String },
    /// Mojang sessionserver join failed (invalid session or service unreachable).
    #[error("Mojang session authentication failed: {0}")]
    SessionJoinFailed(String),
}

/// Target server endpoint parsed from user input (`host` or `host:port`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
    pub explicit_port: bool,
    pub protocol_version: i32,
}

impl ServerAddress {
    /// Parses a `host` or `host:port` string using [`DEFAULT_MINECRAFT_PORT`] when omitted.
    pub fn parse(raw: &str) -> Result<Self, NetError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(NetError::InvalidAddress(raw.to_string()));
        }

        let (host, port, explicit_port) = match trimmed.rsplit_once(':') {
            Some((h, p)) if !h.is_empty() && !h.contains(':') => {
                let parsed_port = p
                    .parse::<u16>()
                    .map_err(|_| NetError::InvalidAddress(raw.to_string()))?;
                (h.to_string(), parsed_port, true)
            }
            _ => (trimmed.to_string(), DEFAULT_MINECRAFT_PORT, false),
        };

        Ok(Self {
            host,
            port,
            explicit_port,
            protocol_version: PROTOCOL_VERSION_1_8_9,
        })
    }

    /// Returns `true` strictly for local loopback hosts (`127.0.0.1`, `::1`, `localhost`).
    pub fn is_loopback(&self) -> bool {
        self.host.eq_ignore_ascii_case("localhost")
            || self.host == "127.0.0.1"
            || self.host == "::1"
            || self.host == "[::1]"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_explicit_ports_and_loopback() {
        let default_addr = ServerAddress::parse("play.example.net").ok();
        assert_eq!(
            default_addr,
            Some(ServerAddress {
                host: "play.example.net".to_string(),
                port: 25_565,
                explicit_port: false,
                protocol_version: 47,
            })
        );
        if let Some(a) = default_addr {
            assert!(!a.is_loopback());
        }

        let custom_addr = ServerAddress::parse("127.0.0.1:25570").ok();
        assert_eq!(
            custom_addr,
            Some(ServerAddress {
                host: "127.0.0.1".to_string(),
                port: 25_570,
                explicit_port: true,
                protocol_version: 47,
            })
        );
        if let Some(a) = custom_addr {
            assert!(a.is_loopback());
        }
    }
}
