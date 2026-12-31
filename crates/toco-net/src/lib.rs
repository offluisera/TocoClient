//! Networking layer for Minecraft 1.8.9: SRV resolution, TCP transport, encryption, compression, and server list ping.

use thiserror::Error;
use toco_protocol::PROTOCOL_VERSION_1_8_9;

/// Default Minecraft server port when no `_minecraft._tcp` SRV record is present.
pub const DEFAULT_MINECRAFT_PORT: u16 = 25_565;

/// Hard upper bound on uncompressed packet payloads accepted from servers (2 MiB).
pub const MAX_PACKET_BYTES: usize = 2 * 1024 * 1024;

/// Errors raised by connection setup or packet framing.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NetError {
    /// Server host address was empty or malformed.
    #[error("invalid server address: {0}")]
    InvalidAddress(String),
    /// Server sent a packet larger than [`MAX_PACKET_BYTES`].
    #[error("packet size {size} exceeds safety limit of {limit} bytes")]
    PacketTooLarge { size: usize, limit: usize },
}

/// Target server endpoint parsed from user input (`host` or `host:port`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
    pub protocol_version: i32,
}

impl ServerAddress {
    /// Parses a `host` or `host:port` string using [`DEFAULT_MINECRAFT_PORT`] when omitted.
    pub fn parse(raw: &str) -> Result<Self, NetError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(NetError::InvalidAddress(raw.to_string()));
        }

        let (host, port) = match trimmed.rsplit_once(':') {
            Some((h, p)) if !h.is_empty() => {
                let parsed_port = p
                    .parse::<u16>()
                    .map_err(|_| NetError::InvalidAddress(raw.to_string()))?;
                (h.to_string(), parsed_port)
            }
            _ => (trimmed.to_string(), DEFAULT_MINECRAFT_PORT),
        };

        Ok(Self {
            host,
            port,
            protocol_version: PROTOCOL_VERSION_1_8_9,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_explicit_ports() {
        let default_addr = ServerAddress::parse("play.example.net");
        assert_eq!(
            default_addr,
            Ok(ServerAddress {
                host: "play.example.net".to_string(),
                port: 25_565,
                protocol_version: 47,
            })
        );

        let custom_addr = ServerAddress::parse("127.0.0.1:25570");
        assert_eq!(
            custom_addr,
            Ok(ServerAddress {
                host: "127.0.0.1".to_string(),
                port: 25_570,
                protocol_version: 47,
            })
        );
    }
}
