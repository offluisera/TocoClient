//! Protocol 47 Login + Play session handler (`toco-net`).
//!
//! Handles Handshake -> Login -> Encryption (`sessionserver.mojang.com` join + RSA PKCS#1 v1.5 +
//! AES-128/CFB8) / SetCompression -> LoginSuccess -> Play (`JoinGame`, `MC|Brand = "toco"`,
//! `ClientSettings`, chunks, block updates, `PlayerPositionAndLook`, and `KeepAlive`).

use std::fmt;
use std::time::Duration;

use serde::Serialize;
use toco_protocol::{
    BlockPos, ChatComponent, ChunkColumnData, HandshakePacket, LoginClientbound, LoginServerbound,
    MultiBlockRecord, NextState, PlayClientbound, PlayServerbound,
};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::crypto::{encrypt_rsa_pkcs1v15, mojang_server_hash};
use crate::framing::MinecraftStream;
use crate::srv::resolve_server_endpoint;
use crate::{NetError, ServerAddress};

/// Official Mojang session join endpoint (access token is sent ONLY here, never to game servers).
pub const MOJANG_SESSION_JOIN_URL: &str = "https://sessionserver.mojang.com/session/minecraft/join";

/// Authenticated Mojang session credentials held strictly in memory for online-mode login.
#[derive(Clone)]
pub struct OnlineCredentials {
    pub username: String,
    pub undashed_uuid: String,
    access_token: String,
    session_join_url: String,
}

impl OnlineCredentials {
    pub fn new(
        username: impl Into<String>,
        uuid: impl Into<String>,
        access_token: impl Into<String>,
    ) -> Self {
        Self {
            username: username.into(),
            undashed_uuid: uuid.into().replace('-', ""),
            access_token: access_token.into(),
            session_join_url: MOJANG_SESSION_JOIN_URL.to_string(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_session_join_url(mut self, url: impl Into<String>) -> Self {
        self.session_join_url = url.into();
        self
    }
}

impl fmt::Debug for OnlineCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OnlineCredentials")
            .field("username", &self.username)
            .field("undashed_uuid", &self.undashed_uuid)
            .field("access_token", &"[REDACTED]")
            .finish()
    }
}

/// Current tracked player coordinates during Play.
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
    KeepAliveAnswered {
        id: i32,
    },
    PositionConfirmed(PlayPosition),
    SpawnPosition(BlockPos),
    EntityVelocity {
        entity_id: i32,
        vx: f64,
        vy: f64,
        vz: f64,
    },
    ChunkData {
        chunk_x: i32,
        chunk_z: i32,
        ground_up_continuous: bool,
        primary_bit_mask: u16,
        data: Vec<u8>,
    },
    MapChunkBulk {
        sky_light_sent: bool,
        columns: Vec<ChunkColumnData>,
    },
    BlockChange {
        location: BlockPos,
        block_state: i32,
    },
    MultiBlockChange {
        chunk_x: i32,
        chunk_z: i32,
        records: Vec<MultiBlockRecord>,
    },
    PlayerAbilities {
        flags: u8,
        flying_speed: f32,
        fov_modifier: f32,
    },
    Respawned {
        dimension: i32,
        gamemode: u8,
    },
    PluginMessage {
        channel: String,
        data_len: usize,
    },
    Disconnected(ChatComponent),
    IgnoredPacket {
        id: i32,
    },
}

/// Active Protocol 47 Play connection supporting online-mode encryption, chunks, and movement.
pub struct PlaySession {
    stream: MinecraftStream,
    info: SessionInfo,
    position: PlayPosition,
    keep_alives_answered: u64,
    encrypted: bool,
}

impl PlaySession {
    /// Connects to a verified online-mode 1.8.9 server using Microsoft/Mojang credentials.
    pub async fn connect_online(
        raw_address: &str,
        credentials: &OnlineCredentials,
        connect_timeout: Duration,
    ) -> Result<Self, NetError> {
        Self::connect_internal(
            raw_address,
            &credentials.username,
            Some(credentials),
            connect_timeout,
        )
        .await
    }

    /// Connects to a local unencrypted 1.8.9 test server (`tools/headless-probe` loopback only).
    /// Online servers sending `EncryptionRequest` return [`NetError::OnlineAuthRequired`].
    pub async fn connect_and_enter(
        raw_address: &str,
        username: &str,
        connect_timeout: Duration,
    ) -> Result<Self, NetError> {
        Self::connect_internal(raw_address, username, None, connect_timeout).await
    }

    async fn connect_internal(
        raw_address: &str,
        username: &str,
        online_creds: Option<&OnlineCredentials>,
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
        let _ = tcp.set_nodelay(true);

        let mut stream = MinecraftStream::new(tcp);
        let mut encrypted = false;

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
                LoginClientbound::EncryptionRequest {
                    server_id,
                    public_key,
                    verify_token,
                } => {
                    let Some(creds) = online_creds else {
                        return Err(NetError::OnlineAuthRequired { server_id });
                    };
                    let mut shared_secret = [0u8; 16];
                    getrandom::fill(&mut shared_secret)
                        .map_err(|err| NetError::Crypto(format!("OS RNG failed: {err}")))?;

                    let server_hash = mojang_server_hash(&server_id, &shared_secret, &public_key);
                    notify_mojang_session_join(creds, &server_hash, connect_timeout).await?;

                    let encrypted_secret = encrypt_rsa_pkcs1v15(&public_key, &shared_secret)?;
                    let encrypted_token = encrypt_rsa_pkcs1v15(&public_key, &verify_token)?;

                    stream
                        .write_packet(
                            &LoginServerbound::EncryptionResponse {
                                shared_secret: encrypted_secret,
                                verify_token: encrypted_token,
                            }
                            .encode()?,
                        )
                        .await?;
                    stream.enable_encryption(&shared_secret);
                    encrypted = true;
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
                _ => {}
            }
        };

        Ok(Self {
            stream,
            info,
            position: PlayPosition::default(),
            keep_alives_answered: 0,
            encrypted,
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

    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    /// Sends a Play serverbound packet over the active connection.
    pub async fn send_packet(&mut self, packet: &PlayServerbound) -> Result<(), NetError> {
        let encoded = packet.encode()?;
        self.stream.write_packet(&encoded).await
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
            PlayClientbound::SpawnPosition { location } => {
                Ok(SessionEvent::SpawnPosition(location))
            }
            PlayClientbound::EntityVelocity {
                entity_id,
                velocity_x,
                velocity_y,
                velocity_z,
            } => Ok(SessionEvent::EntityVelocity {
                entity_id,
                vx: f64::from(velocity_x) / 8000.0,
                vy: f64::from(velocity_y) / 8000.0,
                vz: f64::from(velocity_z) / 8000.0,
            }),
            PlayClientbound::ChunkData {
                chunk_x,
                chunk_z,
                ground_up_continuous,
                primary_bit_mask,
                data,
            } => Ok(SessionEvent::ChunkData {
                chunk_x,
                chunk_z,
                ground_up_continuous,
                primary_bit_mask,
                data,
            }),
            PlayClientbound::MapChunkBulk {
                sky_light_sent,
                columns,
            } => Ok(SessionEvent::MapChunkBulk {
                sky_light_sent,
                columns,
            }),
            PlayClientbound::BlockChange {
                location,
                block_state,
            } => Ok(SessionEvent::BlockChange {
                location,
                block_state,
            }),
            PlayClientbound::MultiBlockChange {
                chunk_x,
                chunk_z,
                records,
            } => Ok(SessionEvent::MultiBlockChange {
                chunk_x,
                chunk_z,
                records,
            }),
            PlayClientbound::PlayerAbilities {
                flags,
                flying_speed,
                fov_modifier,
            } => Ok(SessionEvent::PlayerAbilities {
                flags,
                flying_speed,
                fov_modifier,
            }),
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

#[derive(Serialize)]
struct MojangJoinRequest<'a> {
    #[serde(rename = "accessToken")]
    access_token: &'a str,
    #[serde(rename = "selectedProfile")]
    selected_profile: &'a str,
    #[serde(rename = "serverId")]
    server_id: &'a str,
}

async fn notify_mojang_session_join(
    creds: &OnlineCredentials,
    server_hash: &str,
    join_timeout: Duration,
) -> Result<(), NetError> {
    let client = reqwest::Client::builder()
        .timeout(join_timeout)
        .user_agent("TocoClient/0.1 (Minecraft 1.8.9 Native)")
        .build()
        .map_err(|err| NetError::SessionJoinFailed(err.to_string()))?;

    let payload = serde_json::to_vec(&MojangJoinRequest {
        access_token: &creds.access_token,
        selected_profile: &creds.undashed_uuid,
        server_id: server_hash,
    })
    .map_err(|_| NetError::SessionJoinFailed("failed to encode join request".to_string()))?;

    let resp = client
        .post(&creds.session_join_url)
        .header("Content-Type", "application/json")
        .body(payload)
        .send()
        .await
        .map_err(|_| NetError::SessionJoinFailed("session server unreachable".to_string()))?;

    if resp.status().as_u16() == 204 || resp.status().is_success() {
        Ok(())
    } else {
        Err(NetError::SessionJoinFailed(format!(
            "rejected by session server (HTTP {})",
            resp.status().as_u16()
        )))
    }
}

#[cfg(test)]
mod tests {
    use rsa::PrivateKey;
    use rsa::pkcs8::EncodePublicKey;
    use toco_protocol::{PacketReader, StatusClientbound, StatusServerbound};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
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

    #[tokio::test]
    async fn completes_online_mode_rsa_mojang_join_and_aes_cfb8_encryption() {
        // 1. Spawn mock Mojang sessionserver recording the join POST
        let mock_http = TcpListener::bind("127.0.0.1:0").await;
        assert!(mock_http.is_ok());
        let Ok(mock_http) = mock_http else { return };
        let http_addr = mock_http
            .local_addr()
            .ok()
            .map(|a| a.to_string())
            .unwrap_or_default();

        let join_body_task = tokio::spawn(async move {
            let Ok((mut sock, _)) = mock_http.accept().await else {
                return String::new();
            };
            let mut buf = vec![0u8; 4096];
            let Ok(n) = sock.read(&mut buf).await else {
                return String::new();
            };
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = sock
                .write_all(
                    b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            let _ = sock.shutdown().await;
            req
        });

        // 2. Spawn online-mode Protocol 47 server with a fresh 1024-bit RSA keypair
        let priv_key = PrivateKey::new(&mut getrandom::SysRng, 1024);
        assert!(priv_key.is_ok());
        let Ok(priv_key) = priv_key else { return };
        let pub_der = priv_key.to_public_key().to_public_key_der();
        assert!(pub_der.is_ok());
        let Ok(pub_der) = pub_der else { return };
        let pub_bytes = pub_der.as_bytes().to_vec();
        let verify_token = vec![0xDE, 0xAD, 0xBE, 0xEF];

        let mc_listener = TcpListener::bind("127.0.0.1:0").await;
        assert!(mc_listener.is_ok());
        let Ok(mc_listener) = mc_listener else { return };
        let mc_addr = mc_listener
            .local_addr()
            .ok()
            .map(|a| a.to_string())
            .unwrap_or_default();

        let expected_verify = verify_token.clone();
        let server_pub = pub_bytes.clone();
        let mc_task = tokio::spawn(async move {
            let Ok((sock, _)) = mc_listener.accept().await else {
                return String::new();
            };
            let mut stream = MinecraftStream::new(sock);
            let _ = stream.read_packet().await; // Handshake
            let _ = stream.read_packet().await; // LoginStart

            if let Ok(enc_req) = (LoginClientbound::EncryptionRequest {
                server_id: String::new(),
                public_key: server_pub.clone(),
                verify_token: expected_verify.clone(),
            })
            .encode()
            {
                let _ = stream.write_packet(&enc_req).await;
            }

            let Ok(resp_raw) = stream.read_packet().await else {
                return String::new();
            };
            let Ok(LoginServerbound::EncryptionResponse {
                shared_secret,
                verify_token: enc_tok,
            }) = LoginServerbound::decode(&resp_raw)
            else {
                return String::new();
            };

            let Ok(secret_vec) = priv_key.pkcs1v15_decrypt(&shared_secret) else {
                return String::new();
            };
            let Ok(tok_vec) = priv_key.pkcs1v15_decrypt(&enc_tok) else {
                return String::new();
            };
            assert_eq!(tok_vec, expected_verify);
            assert_eq!(secret_vec.len(), 16);
            let mut secret = [0u8; 16];
            secret.copy_from_slice(&secret_vec);

            let expected_hash = mojang_server_hash("", &secret, &server_pub);
            stream.enable_encryption(&secret);

            if let Ok(pkt) = (LoginClientbound::LoginSuccess {
                uuid: "11111111-2222-3333-4444-555555555555".to_string(),
                username: "TocoOnline".to_string(),
            })
            .encode()
            {
                let _ = stream.write_packet(&pkt).await;
            }
            if let Ok(pkt) = (PlayClientbound::JoinGame {
                entity_id: 99,
                gamemode: 0,
                dimension: 0,
                difficulty: 1,
                max_players: 20,
                level_type: "flat".to_string(),
                reduced_debug_info: false,
            })
            .encode()
            {
                let _ = stream.write_packet(&pkt).await;
            }
            let _ = stream.read_packet().await; // MC|Brand
            let _ = stream.read_packet().await; // ClientSettings
            expected_hash
        });

        let creds = OnlineCredentials::new(
            "TocoOnline",
            "11111111-2222-3333-4444-555555555555",
            "mc_token_in_ram_only",
        )
        .with_session_join_url(format!("http://{http_addr}/session/minecraft/join"));
        assert!(!format!("{creds:?}").contains("mc_token_in_ram_only"));

        let session = PlaySession::connect_online(&mc_addr, &creds, Duration::from_secs(5)).await;
        assert!(
            session.is_ok(),
            "online login failed: {:?}",
            session.as_ref().err()
        );
        if let Ok(s) = session {
            assert!(s.is_encrypted());
            assert_eq!(s.info().entity_id, 99);
            assert_eq!(s.info().username, "TocoOnline");
        }

        let expected_hash = mc_task.await.unwrap_or_default();
        let join_req = join_body_task.await.unwrap_or_default();
        assert!(!expected_hash.is_empty());
        assert!(join_req.contains(&expected_hash));
        assert!(join_req.contains("11111111222233334444555555555555"));
    }
}
