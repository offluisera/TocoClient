//! Protocol 47 Login + Play entry session handler (`toco-net`).
//!
//! Handles Handshake -> Login -> SetCompression / Encryption -> LoginSuccess -> Play entry
//! (`JoinGame`, `MC|Brand = "toco"`, `ClientSettings`, `PlayerPositionAndLook` confirmation,
//! and continuous `KeepAlive` responses).

use std::time::Duration;

use toco_protocol::{
    ChatComponent, HandshakePacket, LoginClientbound, LoginServerbound, NextState, PlayClientbound,
    PlayServerbound,
};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::framing::MinecraftStream;
use crate::srv::resolve_server_endpoint;
use crate::{NetError, ServerAddress};

/// Current tracked player coordinates during the Play entry phase.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayPosition {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

/// Metadata collected once a connection finishes Login and receives `JoinGame`.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    pub uuid: String,
    pub username: String,
    pub entity_id: i32,
    pub gamemode: u8,
    pub dimension: i8,
    pub difficulty: u8,
    pub max_players: u8,
    pub level_type: String,
    pub server_brand: Option<String>,
}

/// High-level events returned by [`PlaySession::poll_next`].
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    KeepAliveAnswered { id: i32 },
    PositionConfirmed(PlayPosition),
    Respawned { dimension: i32, gamemode: u8 },
    PluginMessage { channel: String, data_len: usize },
    Disconnected(ChatComponent),
    IgnoredPacket { id: i32 },
}

/// Active Protocol 47 Play connection capable of answering KeepAlives and confirming position packets.
pub struct PlaySession {
    stream: MinecraftStream,
    info: SessionInfo,
    position: PlayPosition,
    keep_alives_answered: u64,
}

impl PlaySession {
    /// Connects to a local or remote 1.8.9 server, completes unencrypted login (used by local test
    /// servers in `tools/headless-probe`; online servers requiring `EncryptionRequest` return
    /// [`NetError::OnlineAuthRequired`] until Phase 3 wires Microsoft session join).
    pub async fn connect_and_enter(
        raw_address: &str,
        username: &str,
        connect_timeout: Duration,
    ) -> Result<Self, NetError> {
        let addr = ServerAddress::parse(raw_address)?;
        let (resolved_host, resolved_port) = resolve_server_endpoint(&addr).await;

        let tcp = timeout(
            connect_timeout,
            TcpStream::connect((resolved_host.as_str(), resolved_port)),
        )
        .await
        .map_err(|_| NetError::Timeout)??;

        let mut stream = MinecraftStream::new(tcp);

        // 1. Handshake (NextState::Login)
        let hs = HandshakePacket::new(addr.host.clone(), addr.port, NextState::Login);
        stream.write_packet(&hs.encode()?).await?;

        // 2. Login Start
        stream
            .write_packet(
                &LoginServerbound::LoginStart {
                    username: username.to_string(),
                }
                .encode()?,
            )
            .await?;

        // 3. Login response loop (SetCompression / EncryptionRequest / Disconnect / LoginSuccess)
        let (uuid, confirmed_name) = loop {
            let pkt_bytes = timeout(connect_timeout, stream.read_packet())
                .await
                .map_err(|_| NetError::Timeout)??;
            match LoginClientbound::decode(&pkt_bytes)? {
                LoginClientbound::SetCompression { threshold } => {
                    stream.set_compression_threshold(threshold);
                }
                LoginClientbound::Disconnect { reason } => {
                    return Err(NetError::ServerDisconnected(reason.to_plain_text()));
                }
                LoginClientbound::EncryptionRequest { server_id, .. } => {
                    return Err(NetError::OnlineAuthRequired { server_id });
                }
                LoginClientbound::LoginSuccess { uuid, username } => {
                    break (uuid, username);
                }
            }
        };

        // 4. Send honest MC|Brand ("toco") and Client Settings immediately upon entering Play
        stream
            .write_packet(&PlayServerbound::toco_brand()?.encode()?)
            .await?;
        stream
            .write_packet(
                &PlayServerbound::ClientSettings {
                    locale: "pt_BR".to_string(),
                    view_distance: 8,
                    chat_mode: 0,
                    chat_colors: true,
                    displayed_skin_parts: 0x7F,
                }
                .encode()?,
            )
            .await?;

        // 5. Wait for JoinGame (handling early KeepAlive / SetCompression / Disconnect cleanly)
        let mut server_brand: Option<String> = None;
        let info = loop {
            let pkt_bytes = timeout(connect_timeout, stream.read_packet())
                .await
                .map_err(|_| NetError::Timeout)??;
            match PlayClientbound::decode(&pkt_bytes)? {
                PlayClientbound::SetCompression { threshold } => {
                    stream.set_compression_threshold(threshold);
                }
                PlayClientbound::KeepAlive { keep_alive_id } => {
                    stream
                        .write_packet(&PlayServerbound::KeepAlive { keep_alive_id }.encode()?)
                        .await?;
                }
                PlayClientbound::PluginMessage { channel, data } => {
                    if channel == "MC|Brand"
                        && let Ok(brand) = toco_protocol::PacketReader::new(&data).read_string(128)
                    {
                        server_brand = Some(brand);
                    }
                }
                PlayClientbound::Disconnect { reason } => {
                    return Err(NetError::ServerDisconnected(reason.to_plain_text()));
                }
                PlayClientbound::JoinGame {
                    entity_id,
                    gamemode,
                    dimension,
                    difficulty,
                    max_players,
                    level_type,
                    ..
                } => {
                    break SessionInfo {
                        uuid,
                        username: confirmed_name,
                        entity_id,
                        gamemode,
                        dimension,
                        difficulty,
                        max_players,
                        level_type,
                        server_brand,
                    };
                }
                PlayClientbound::PlayerPositionAndLook { .. }
                | PlayClientbound::Respawn { .. }
                | PlayClientbound::Other { .. } => {}
            }
        };

        Ok(Self {
            stream,
            info,
            position: PlayPosition::default(),
            keep_alives_answered: 0,
        })
    }

    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    pub fn position(&self) -> PlayPosition {
        self.position
    }

    pub fn keep_alives_answered(&self) -> u64 {
        self.keep_alives_answered
    }

    pub fn compression_threshold(&self) -> Option<usize> {
        self.stream.compression_threshold()
    }

    /// Reads and handles the next clientbound Play packet (auto-answering KeepAlive & PosLook).
    pub async fn poll_next(&mut self, read_timeout: Duration) -> Result<SessionEvent, NetError> {
        let pkt_bytes = timeout(read_timeout, self.stream.read_packet())
            .await
            .map_err(|_| NetError::Timeout)??;

        match PlayClientbound::decode(&pkt_bytes)? {
            PlayClientbound::KeepAlive { keep_alive_id } => {
                self.stream
                    .write_packet(&PlayServerbound::KeepAlive { keep_alive_id }.encode()?)
                    .await?;
                self.keep_alives_answered += 1;
                Ok(SessionEvent::KeepAliveAnswered { id: keep_alive_id })
            }
            PlayClientbound::PlayerPositionAndLook {
                x,
                y,
                z,
                yaw,
                pitch,
                flags,
            } => {
                self.position.x = if (flags & 0x01) != 0 {
                    self.position.x + x
                } else {
                    x
                };
                self.position.y = if (flags & 0x02) != 0 {
                    self.position.y + y
                } else {
                    y
                };
                self.position.z = if (flags & 0x04) != 0 {
                    self.position.z + z
                } else {
                    z
                };
                self.position.yaw = if (flags & 0x10) != 0 {
                    self.position.yaw + yaw
                } else {
                    yaw
                };
                self.position.pitch = if (flags & 0x08) != 0 {
                    self.position.pitch + pitch
                } else {
                    pitch
                };

                self.stream
                    .write_packet(
                        &PlayServerbound::PlayerPositionAndLook {
                            x: self.position.x,
                            y: self.position.y,
                            z: self.position.z,
                            yaw: self.position.yaw,
                            pitch: self.position.pitch,
                            on_ground: false,
                        }
                        .encode()?,
                    )
                    .await?;
                Ok(SessionEvent::PositionConfirmed(self.position))
            }
            PlayClientbound::SetCompression { threshold } => {
                self.stream.set_compression_threshold(threshold);
                Ok(SessionEvent::IgnoredPacket { id: 0x46 })
            }
            PlayClientbound::Respawn {
                dimension,
                gamemode,
                ..
            } => Ok(SessionEvent::Respawned {
                dimension,
                gamemode,
            }),
            PlayClientbound::PluginMessage { channel, data } => Ok(SessionEvent::PluginMessage {
                channel,
                data_len: data.len(),
            }),
            PlayClientbound::Disconnect { reason } => Ok(SessionEvent::Disconnected(reason)),
            PlayClientbound::JoinGame { .. } => Ok(SessionEvent::IgnoredPacket { id: 0x01 }),
            PlayClientbound::Other { packet_id, .. } => {
                Ok(SessionEvent::IgnoredPacket { id: packet_id })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use toco_protocol::{PacketReader, StatusClientbound, StatusServerbound};
    use tokio::net::TcpListener;

    use super::*;
    use crate::status::ping_server;

    #[tokio::test]
    async fn pings_and_joins_local_protocol_47_server_with_compression_and_keep_alive() {
        let listener = TcpListener::bind("127.0.0.1:0").await;
        assert!(listener.is_ok());
        let Ok(listener) = listener else {
            return;
        };
        let addr = listener.local_addr().ok();
        assert!(addr.is_some());
        let Some(addr) = addr else {
            return;
        };
        let addr_str = addr.to_string();

        // Spawn synthetic Protocol 47 server handling both Status Ping and Login + Play
        let server_task = tokio::spawn(async move {
            for _ in 0..2 {
                let Ok((sock, _)) = listener.accept().await else {
                    break;
                };
                let mut stream = MinecraftStream::new(sock);
                let Ok(hs_raw) = stream.read_packet().await else {
                    continue;
                };
                let Ok(hs) = HandshakePacket::decode(&hs_raw) else {
                    continue;
                };

                match hs.next_state {
                    NextState::Status => {
                        let _ = stream.read_packet().await; // StatusRequest
                        let json = r#"{"version":{"name":"Toco Test 1.8.9","protocol":47},"players":{"max":50,"online":3},"description":{"text":"§6Servidor Local Toco"},"favicon":"data:image/png;base64,iVBORw0KGgo="}"#.to_string();
                        if let Ok(encoded) = (StatusClientbound::Response { json }).encode() {
                            let _ = stream.write_packet(&encoded).await;
                        }
                        if let Ok(ping_raw) = stream.read_packet().await
                            && let Ok(StatusServerbound::Ping { payload }) =
                                StatusServerbound::decode(&ping_raw)
                            && let Ok(encoded) = (StatusClientbound::Pong { payload }).encode()
                        {
                            let _ = stream.write_packet(&encoded).await;
                        }
                    }
                    NextState::Login => {
                        let Ok(start_raw) = stream.read_packet().await else {
                            continue;
                        };
                        let Ok(LoginServerbound::LoginStart { username }) =
                            LoginServerbound::decode(&start_raw)
                        else {
                            continue;
                        };

                        // Enable compression (threshold 32) before LoginSuccess
                        if let Ok(encoded) =
                            (LoginClientbound::SetCompression { threshold: 32 }).encode()
                        {
                            let _ = stream.write_packet(&encoded).await;
                            stream.set_compression_threshold(32);
                        }
                        if let Ok(encoded) = (LoginClientbound::LoginSuccess {
                            uuid: "22222222-2222-2222-2222-222222222222".to_string(),
                            username,
                        })
                        .encode()
                        {
                            let _ = stream.write_packet(&encoded).await;
                        }

                        // Send JoinGame, PositionAndLook, and 2 KeepAlives
                        if let Ok(encoded) = (PlayClientbound::JoinGame {
                            entity_id: 7,
                            gamemode: 0,
                            dimension: 0,
                            difficulty: 2,
                            max_players: 20,
                            level_type: "default".to_string(),
                            reduced_debug_info: false,
                        })
                        .encode()
                        {
                            let _ = stream.write_packet(&encoded).await;
                        }

                        // Verify client sends honest MC|Brand ("toco") and ClientSettings
                        if let Ok(brand_raw) = stream.read_packet().await
                            && let Ok(PlayServerbound::PluginMessage { channel, data }) =
                                PlayServerbound::decode(&brand_raw)
                        {
                            assert_eq!(channel, "MC|Brand");
                            assert_eq!(
                                PacketReader::new(&data).read_string(32),
                                Ok("toco".to_string())
                            );
                        }
                        let _ = stream.read_packet().await; // ClientSettings

                        if let Ok(encoded) = (PlayClientbound::PlayerPositionAndLook {
                            x: 0.5,
                            y: 64.0,
                            z: 0.5,
                            yaw: 180.0,
                            pitch: 0.0,
                            flags: 0,
                        })
                        .encode()
                        {
                            let _ = stream.write_packet(&encoded).await;
                        }
                        let _ = stream.read_packet().await; // Position confirmation

                        for ka in [101, 202] {
                            if let Ok(encoded) =
                                (PlayClientbound::KeepAlive { keep_alive_id: ka }).encode()
                            {
                                let _ = stream.write_packet(&encoded).await;
                            }
                            if let Ok(ka_resp) = stream.read_packet().await {
                                assert_eq!(
                                    PlayServerbound::decode(&ka_resp),
                                    Ok(PlayServerbound::KeepAlive { keep_alive_id: ka })
                                );
                            }
                        }
                    }
                }
            }
        });

        // 1. Verify Server List Ping
        let ping = ping_server(&addr_str, Duration::from_secs(3)).await;
        assert!(ping.is_ok(), "ping failed: {ping:?}");
        if let Ok(report) = ping {
            assert_eq!(report.status.protocol_version, 47);
            assert_eq!(report.status.players_online, 3);
            assert_eq!(report.status.players_max, 50);
            assert_eq!(
                report.status.description.to_plain_text(),
                "Servidor Local Toco"
            );
            assert!(report.status.favicon_data_uri.is_some());
        }

        // 2. Verify Play Login + Compression + Position confirmation + KeepAlive echo
        let session =
            PlaySession::connect_and_enter(&addr_str, "TocoProbe", Duration::from_secs(3)).await;
        assert!(
            session.is_ok(),
            "login failed: {:?}",
            session.as_ref().err()
        );
        if let Ok(mut s) = session {
            assert_eq!(s.info().entity_id, 7);
            assert_eq!(s.compression_threshold(), Some(32));
            let ev1 = s.poll_next(Duration::from_secs(2)).await;
            assert!(matches!(ev1, Ok(SessionEvent::PositionConfirmed(_))));
            let ev2 = s.poll_next(Duration::from_secs(2)).await;
            assert_eq!(ev2.ok(), Some(SessionEvent::KeepAliveAnswered { id: 101 }));
            let ev3 = s.poll_next(Duration::from_secs(2)).await;
            assert_eq!(ev3.ok(), Some(SessionEvent::KeepAliveAnswered { id: 202 }));
            assert_eq!(s.keep_alives_answered(), 2);
        }

        let _ = server_task.await;
    }
}
