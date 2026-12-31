//! Minecraft 1.8.9 Server List Ping (Status query + RTT latency measurement).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use toco_protocol::{
    HandshakePacket, NextState, ServerStatusInfo, StatusClientbound, StatusServerbound,
};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::framing::MinecraftStream;
use crate::srv::resolve_server_endpoint;
use crate::{NetError, ServerAddress};

/// Result of querying a Minecraft 1.8.9 server's status and measuring ping latency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPingReport {
    pub requested_host: String,
    pub resolved_host: String,
    pub resolved_port: u16,
    pub status: ServerStatusInfo,
    pub latency_ms: u32,
}

/// Connects to a server using Protocol 47 Server List Ping and returns MOTD, icon, players, and latency.
pub async fn ping_server(
    raw_address: &str,
    op_timeout: Duration,
) -> Result<ServerPingReport, NetError> {
    let addr = ServerAddress::parse(raw_address)?;
    let (resolved_host, resolved_port) = resolve_server_endpoint(&addr).await;

    timeout(op_timeout, async move {
        let tcp = TcpStream::connect((resolved_host.as_str(), resolved_port)).await?;
        let mut stream = MinecraftStream::new(tcp);

        // 1. Handshake (NextState::Status) using original typed host
        let hs = HandshakePacket::new(addr.host.clone(), addr.port, NextState::Status);
        stream.write_packet(&hs.encode()?).await?;

        // 2. Status Request -> Status Response
        stream
            .write_packet(&StatusServerbound::Request.encode())
            .await?;
        let resp_bytes = stream.read_packet().await?;
        let status = match StatusClientbound::decode(&resp_bytes)? {
            StatusClientbound::Response { json } => ServerStatusInfo::from_json_str(&json)?,
            StatusClientbound::Pong { .. } => {
                return Err(NetError::UnexpectedPacket(
                    "expected Status Response, got Pong".to_string(),
                ));
            }
        };

        // 3. Ping -> Pong RTT measurement
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(1_234_567);
        let started = Instant::now();
        stream
            .write_packet(&StatusServerbound::Ping { payload: nonce }.encode())
            .await?;
        let pong_bytes = stream.read_packet().await?;
        let elapsed_ms = started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;

        match StatusClientbound::decode(&pong_bytes)? {
            StatusClientbound::Pong { payload } if payload == nonce => {}
            StatusClientbound::Pong { .. } => {
                return Err(NetError::UnexpectedPacket(
                    "pong nonce mismatch".to_string(),
                ));
            }
            StatusClientbound::Response { .. } => {
                return Err(NetError::UnexpectedPacket(
                    "expected Pong, got Status Response".to_string(),
                ));
            }
        }

        Ok(ServerPingReport {
            requested_host: addr.host,
            resolved_host,
            resolved_port,
            status,
            latency_ms: elapsed_ms,
        })
    })
    .await
    .map_err(|_| NetError::Timeout)?
}
