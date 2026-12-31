//! Minecraft Java 1.8.9 (protocol 47) wire packets for Handshaking, Status, Login, and Play ("Entrar").
//!
//! Packet IDs and field layouts follow the public Protocol 47 specification.
//! `MC|Brand` identifies this client honestly as `"toco"` (never spoofing vanilla).

use serde::Deserialize;

use crate::chat::ChatComponent;
use crate::codec::{BlockPos, MAX_PAYLOAD_BYTES, MAX_STRING_BYTES, PacketReader, PacketWriter};
use crate::{CLIENT_BRAND, PROTOCOL_VERSION_1_8_9, ProtocolError};

/// Maximum number of block records accepted in a single `0x22 MultiBlockChange` packet.
pub const MAX_MULTI_BLOCK_RECORDS: usize = 65_536;
/// Maximum number of chunk columns accepted in a single `0x26 MapChunkBulk` packet.
pub const MAX_BULK_CHUNKS: usize = 256;

/// Protocol state machine phase for a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Handshaking,
    Status,
    Login,
    Play,
}

/// Target state requested inside `C00 Handshake`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextState {
    Status = 1,
    Login = 2,
}

/// `Handshaking C00` — Handshake packet (`protocol_version = 47`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakePacket {
    pub protocol_version: i32,
    pub server_address: String,
    pub server_port: u16,
    pub next_state: NextState,
}

impl HandshakePacket {
    pub fn new(server_address: impl Into<String>, server_port: u16, next_state: NextState) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION_1_8_9,
            server_address: server_address.into(),
            server_port,
            next_state,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(64);
        w.write_varint(0x00);
        w.write_varint(self.protocol_version);
        w.write_string(&self.server_address)?;
        w.write_u16(self.server_port);
        w.write_varint(self.next_state as i32);
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        let id = r.read_varint()?;
        if id != 0x00 {
            return Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Handshaking,
                id,
            });
        }
        let protocol_version = r.read_varint()?;
        let server_address = r.read_string(255 * 4)?;
        let server_port = r.read_u16()?;
        let next_state = match r.read_varint()? {
            1 => NextState::Status,
            2 => NextState::Login,
            other => return Err(ProtocolError::InvalidNextState(other)),
        };
        Ok(Self {
            protocol_version,
            server_address,
            server_port,
            next_state,
        })
    }
}

/// Serverbound packets in `Status` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusServerbound {
    /// `0x00` Status Request.
    Request,
    /// `0x01` Ping (`payload` echoed back by server in Pong).
    Ping { payload: i64 },
}

impl StatusServerbound {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::with_capacity(16);
        match self {
            Self::Request => w.write_varint(0x00),
            Self::Ping { payload } => {
                w.write_varint(0x01);
                w.write_i64(*payload);
            }
        }
        w.into_bytes()
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        match r.read_varint()? {
            0x00 => Ok(Self::Request),
            0x01 => Ok(Self::Ping {
                payload: r.read_i64()?,
            }),
            id => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Status,
                id,
            }),
        }
    }
}

/// Clientbound packets in `Status` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusClientbound {
    /// `0x00` Status Response JSON.
    Response { json: String },
    /// `0x01` Pong echoing ping payload.
    Pong { payload: i64 },
}

impl StatusClientbound {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(256);
        match self {
            Self::Response { json } => {
                w.write_varint(0x00);
                w.write_string(json)?;
            }
            Self::Pong { payload } => {
                w.write_varint(0x01);
                w.write_i64(*payload);
            }
        }
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        match r.read_varint()? {
            0x00 => Ok(Self::Response {
                json: r.read_string(MAX_STRING_BYTES)?,
            }),
            0x01 => Ok(Self::Pong {
                payload: r.read_i64()?,
            }),
            id => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Status,
                id,
            }),
        }
    }
}

/// Parsed JSON payload of `Status S00 Response` (Server List Ping).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStatusInfo {
    pub version_name: String,
    pub protocol_version: i32,
    pub players_online: i32,
    pub players_max: i32,
    pub description: ChatComponent,
    pub favicon_data_uri: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawServerStatus {
    version: RawStatusVersion,
    players: RawStatusPlayers,
    description: serde_json::Value,
    #[serde(default)]
    favicon: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawStatusVersion {
    name: String,
    protocol: i32,
}

#[derive(Debug, Deserialize)]
struct RawStatusPlayers {
    max: i32,
    online: i32,
}

impl ServerStatusInfo {
    /// Parses the JSON string received in `StatusClientbound::Response`.
    pub fn from_json_str(raw: &str) -> Result<Self, ProtocolError> {
        if raw.len() > MAX_STRING_BYTES {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: raw.len(),
                limit: MAX_STRING_BYTES,
            });
        }
        let parsed: RawServerStatus =
            serde_json::from_str(raw).map_err(|err| ProtocolError::InvalidJson(err.to_string()))?;
        let description = ChatComponent::from_json_value(&parsed.description, 0)?;
        let favicon_data_uri = parsed
            .favicon
            .filter(|f| f.starts_with("data:image/png;base64,") && f.len() <= 128 * 1024);
        Ok(Self {
            version_name: parsed.version.name,
            protocol_version: parsed.version.protocol,
            players_online: parsed.players.online,
            players_max: parsed.players.max,
            description,
            favicon_data_uri,
        })
    }
}

/// Serverbound packets in `Login` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginServerbound {
    /// `0x00` Login Start.
    LoginStart { username: String },
    /// `0x01` Encryption Response (RSA-encrypted shared secret and verify token).
    EncryptionResponse {
        shared_secret: Vec<u8>,
        verify_token: Vec<u8>,
    },
}

impl LoginServerbound {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(64);
        match self {
            Self::LoginStart { username } => {
                w.write_varint(0x00);
                w.write_string(username)?;
            }
            Self::EncryptionResponse {
                shared_secret,
                verify_token,
            } => {
                w.write_varint(0x01);
                w.write_prefixed_bytes(shared_secret)?;
                w.write_prefixed_bytes(verify_token)?;
            }
        }
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        match r.read_varint()? {
            0x00 => Ok(Self::LoginStart {
                username: r.read_string(16 * 4)?,
            }),
            0x01 => Ok(Self::EncryptionResponse {
                shared_secret: r.read_prefixed_bytes(1024)?,
                verify_token: r.read_prefixed_bytes(1024)?,
            }),
            id => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Login,
                id,
            }),
        }
    }
}

/// Clientbound packets in `Login` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginClientbound {
    /// `0x00` Login Disconnect (`reason` is a JSON chat string).
    Disconnect { reason: ChatComponent },
    /// `0x01` Encryption Request.
    EncryptionRequest {
        server_id: String,
        public_key: Vec<u8>,
        verify_token: Vec<u8>,
    },
    /// `0x02` Login Success.
    LoginSuccess { uuid: String, username: String },
    /// `0x03` Set Compression (`threshold < 0` disables compression).
    SetCompression { threshold: i32 },
}

impl LoginClientbound {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(128);
        match self {
            Self::Disconnect { reason } => {
                w.write_varint(0x00);
                w.write_string(&reason.to_json_string()?)?;
            }
            Self::EncryptionRequest {
                server_id,
                public_key,
                verify_token,
            } => {
                w.write_varint(0x01);
                w.write_string(server_id)?;
                w.write_prefixed_bytes(public_key)?;
                w.write_prefixed_bytes(verify_token)?;
            }
            Self::LoginSuccess { uuid, username } => {
                w.write_varint(0x02);
                w.write_string(uuid)?;
                w.write_string(username)?;
            }
            Self::SetCompression { threshold } => {
                w.write_varint(0x03);
                w.write_varint(*threshold);
            }
        }
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        match r.read_varint()? {
            0x00 => {
                let raw = r.read_string(MAX_STRING_BYTES)?;
                Ok(Self::Disconnect {
                    reason: ChatComponent::from_json_str(&raw)?,
                })
            }
            0x01 => Ok(Self::EncryptionRequest {
                server_id: r.read_string(20 * 4)?,
                public_key: r.read_prefixed_bytes(4096)?,
                verify_token: r.read_prefixed_bytes(1024)?,
            }),
            0x02 => Ok(Self::LoginSuccess {
                uuid: r.read_string(36 * 4)?,
                username: r.read_string(16 * 4)?,
            }),
            0x03 => Ok(Self::SetCompression {
                threshold: r.read_varint()?,
            }),
            id => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Login,
                id,
            }),
        }
    }
}

/// Action ID for `Play C0B Entity Action` (protocol 47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityActionKind {
    StartSneak = 0,
    StopSneak = 1,
    LeaveBed = 2,
    StartSprint = 3,
    StopSprint = 4,
    JumpWithHorse = 5,
    OpenRiddenHorseInventory = 6,
}

impl EntityActionKind {
    pub fn from_id(id: i32) -> Result<Self, ProtocolError> {
        match id {
            0 => Ok(Self::StartSneak),
            1 => Ok(Self::StopSneak),
            2 => Ok(Self::LeaveBed),
            3 => Ok(Self::StartSprint),
            4 => Ok(Self::StopSprint),
            5 => Ok(Self::JumpWithHorse),
            6 => Ok(Self::OpenRiddenHorseInventory),
            other => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Play,
                id: other,
            }),
        }
    }
}

/// Single block update record inside `Play S22 Multi Block Change`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiBlockRecord {
    /// Local X coordinate inside the chunk (`0..16`).
    pub local_x: u8,
    /// World Y coordinate (`0..256`).
    pub y: u8,
    /// Local Z coordinate inside the chunk (`0..16`).
    pub local_z: u8,
    /// Packed 1.8.9 block state `(block_id << 4) | (meta & 0xF)`.
    pub block_state: i32,
}

/// One chunk column payload inside `Play S26 Map Chunk Bulk`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkColumnData {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub primary_bit_mask: u16,
    pub data: Vec<u8>,
}

/// Serverbound packets in `Play` state (Phases 2–3: Entry + Movement).
#[derive(Debug, Clone, PartialEq)]
pub enum PlayServerbound {
    /// `0x00` Keep Alive response.
    KeepAlive { keep_alive_id: i32 },
    /// `0x03` Player (ground state heartbeat when stationary).
    Player { on_ground: bool },
    /// `0x04` Player Position.
    PlayerPosition {
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
    },
    /// `0x05` Player Look.
    PlayerLook {
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x06` Player Position And Look (teleport confirmation & combined move+look).
    PlayerPositionAndLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x0B` Entity Action (sneak / sprint state transitions).
    EntityAction {
        entity_id: i32,
        action: EntityActionKind,
        jump_boost: i32,
    },
    /// `0x15` Client Settings.
    ClientSettings {
        locale: String,
        view_distance: i8,
        chat_mode: i8,
        chat_colors: bool,
        displayed_skin_parts: u8,
    },
    /// `0x17` Plugin Message (Custom Payload).
    PluginMessage { channel: String, data: Vec<u8> },
}

impl PlayServerbound {
    /// Constructs an honest `MC|Brand` plugin message identifying this client as `"toco"`.
    pub fn toco_brand() -> Result<Self, ProtocolError> {
        let mut w = PacketWriter::with_capacity(16);
        w.write_string(CLIENT_BRAND)?;
        Ok(Self::PluginMessage {
            channel: "MC|Brand".to_string(),
            data: w.into_bytes(),
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(64);
        match self {
            Self::KeepAlive { keep_alive_id } => {
                w.write_varint(0x00);
                w.write_varint(*keep_alive_id);
            }
            Self::Player { on_ground } => {
                w.write_varint(0x03);
                w.write_bool(*on_ground);
            }
            Self::PlayerPosition { x, y, z, on_ground } => {
                w.write_varint(0x04);
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_bool(*on_ground);
            }
            Self::PlayerLook {
                yaw,
                pitch,
                on_ground,
            } => {
                w.write_varint(0x05);
                w.write_f32(*yaw);
                w.write_f32(*pitch);
                w.write_bool(*on_ground);
            }
            Self::PlayerPositionAndLook {
                x,
                y,
                z,
                yaw,
                pitch,
                on_ground,
            } => {
                w.write_varint(0x06);
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_f32(*yaw);
                w.write_f32(*pitch);
                w.write_bool(*on_ground);
            }
            Self::EntityAction {
                entity_id,
                action,
                jump_boost,
            } => {
                w.write_varint(0x0B);
                w.write_varint(*entity_id);
                w.write_varint(*action as i32);
                w.write_varint(*jump_boost);
            }
            Self::ClientSettings {
                locale,
                view_distance,
                chat_mode,
                chat_colors,
                displayed_skin_parts,
            } => {
                w.write_varint(0x15);
                w.write_string(locale)?;
                w.write_i8(*view_distance);
                w.write_i8(*chat_mode);
                w.write_bool(*chat_colors);
                w.write_u8(*displayed_skin_parts);
            }
            Self::PluginMessage { channel, data } => {
                w.write_varint(0x17);
                w.write_string(channel)?;
                w.write_bytes(data);
            }
        }
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        match r.read_varint()? {
            0x00 => Ok(Self::KeepAlive {
                keep_alive_id: r.read_varint()?,
            }),
            0x03 => Ok(Self::Player {
                on_ground: r.read_bool()?,
            }),
            0x04 => Ok(Self::PlayerPosition {
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                on_ground: r.read_bool()?,
            }),
            0x05 => Ok(Self::PlayerLook {
                yaw: r.read_f32()?,
                pitch: r.read_f32()?,
                on_ground: r.read_bool()?,
            }),
            0x06 => Ok(Self::PlayerPositionAndLook {
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                yaw: r.read_f32()?,
                pitch: r.read_f32()?,
                on_ground: r.read_bool()?,
            }),
            0x0B => Ok(Self::EntityAction {
                entity_id: r.read_varint()?,
                action: EntityActionKind::from_id(r.read_varint()?)?,
                jump_boost: r.read_varint()?,
            }),
            0x15 => Ok(Self::ClientSettings {
                locale: r.read_string(16 * 4)?,
                view_distance: r.read_i8()?,
                chat_mode: r.read_i8()?,
                chat_colors: r.read_bool()?,
                displayed_skin_parts: r.read_u8()?,
            }),
            0x17 => Ok(Self::PluginMessage {
                channel: r.read_string(20 * 4)?,
                data: r.read_remaining_bounded(32_767)?,
            }),
            id => Err(ProtocolError::UnexpectedPacketId {
                state: ConnectionState::Play,
                id,
            }),
        }
    }
}

/// Clientbound packets in `Play` state (Phases 2–3: Entry + World).
#[derive(Debug, Clone, PartialEq)]
pub enum PlayClientbound {
    /// `0x00` Keep Alive request.
    KeepAlive { keep_alive_id: i32 },
    /// `0x01` Join Game.
    JoinGame {
        entity_id: i32,
        gamemode: u8,
        dimension: i8,
        difficulty: u8,
        max_players: u8,
        level_type: String,
        reduced_debug_info: bool,
    },
    /// `0x05` Spawn Position.
    SpawnPosition { location: BlockPos },
    /// `0x07` Respawn.
    Respawn {
        dimension: i32,
        difficulty: u8,
        gamemode: u8,
        level_type: String,
    },
    /// `0x08` Player Position And Look.
    PlayerPositionAndLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        flags: u8,
    },
    /// `0x12` Entity Velocity (`1/8000` blocks per tick).
    EntityVelocity {
        entity_id: i32,
        velocity_x: i16,
        velocity_y: i16,
        velocity_z: i16,
    },
    /// `0x21` Chunk Data (unloads chunk when `ground_up_continuous && primary_bit_mask == 0 && data.is_empty()`).
    ChunkData {
        chunk_x: i32,
        chunk_z: i32,
        ground_up_continuous: bool,
        primary_bit_mask: u16,
        data: Vec<u8>,
    },
    /// `0x22` Multi Block Change.
    MultiBlockChange {
        chunk_x: i32,
        chunk_z: i32,
        records: Vec<MultiBlockRecord>,
    },
    /// `0x23` Block Change.
    BlockChange {
        location: BlockPos,
        block_state: i32,
    },
    /// `0x26` Map Chunk Bulk (1.8.9 batched full chunk columns).
    MapChunkBulk {
        sky_light_sent: bool,
        columns: Vec<ChunkColumnData>,
    },
    /// `0x39` Player Abilities.
    PlayerAbilities {
        flags: u8,
        flying_speed: f32,
        fov_modifier: f32,
    },
    /// `0x3F` Plugin Message (Custom Payload).
    PluginMessage { channel: String, data: Vec<u8> },
    /// `0x40` Disconnect (Play).
    Disconnect { reason: ChatComponent },
    /// `0x46` Set Compression Level.
    SetCompression { threshold: i32 },
    /// Any other valid Play packet ID not yet decoded (safely ignored without crashing).
    Other { packet_id: i32, payload_len: usize },
}

/// Computes the exact 1.8.9 byte length of one chunk column payload.
pub fn chunk_column_byte_len(
    primary_bit_mask: u16,
    sky_light: bool,
    ground_up_continuous: bool,
) -> usize {
    let sections = primary_bit_mask.count_ones() as usize;
    let per_section = if sky_light {
        8192 + 2048 + 2048
    } else {
        8192 + 2048
    };
    sections * per_section + if ground_up_continuous { 256 } else { 0 }
}

impl PlayClientbound {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = PacketWriter::with_capacity(64);
        match self {
            Self::KeepAlive { keep_alive_id } => {
                w.write_varint(0x00);
                w.write_varint(*keep_alive_id);
            }
            Self::JoinGame {
                entity_id,
                gamemode,
                dimension,
                difficulty,
                max_players,
                level_type,
                reduced_debug_info,
            } => {
                w.write_varint(0x01);
                w.write_i32(*entity_id);
                w.write_u8(*gamemode);
                w.write_i8(*dimension);
                w.write_u8(*difficulty);
                w.write_u8(*max_players);
                w.write_string(level_type)?;
                w.write_bool(*reduced_debug_info);
            }
            Self::SpawnPosition { location } => {
                w.write_varint(0x05);
                w.write_position(*location);
            }
            Self::Respawn {
                dimension,
                difficulty,
                gamemode,
                level_type,
            } => {
                w.write_varint(0x07);
                w.write_i32(*dimension);
                w.write_u8(*difficulty);
                w.write_u8(*gamemode);
                w.write_string(level_type)?;
            }
            Self::PlayerPositionAndLook {
                x,
                y,
                z,
                yaw,
                pitch,
                flags,
            } => {
                w.write_varint(0x08);
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_f32(*yaw);
                w.write_f32(*pitch);
                w.write_u8(*flags);
            }
            Self::EntityVelocity {
                entity_id,
                velocity_x,
                velocity_y,
                velocity_z,
            } => {
                w.write_varint(0x12);
                w.write_varint(*entity_id);
                w.write_i16(*velocity_x);
                w.write_i16(*velocity_y);
                w.write_i16(*velocity_z);
            }
            Self::ChunkData {
                chunk_x,
                chunk_z,
                ground_up_continuous,
                primary_bit_mask,
                data,
            } => {
                w.write_varint(0x21);
                w.write_i32(*chunk_x);
                w.write_i32(*chunk_z);
                w.write_bool(*ground_up_continuous);
                w.write_u16(*primary_bit_mask);
                w.write_prefixed_bytes(data)?;
            }
            Self::MultiBlockChange {
                chunk_x,
                chunk_z,
                records,
            } => {
                if records.len() > MAX_MULTI_BLOCK_RECORDS {
                    return Err(ProtocolError::LengthExceedsLimit {
                        actual: records.len(),
                        limit: MAX_MULTI_BLOCK_RECORDS,
                    });
                }
                w.write_varint(0x22);
                w.write_i32(*chunk_x);
                w.write_i32(*chunk_z);
                w.write_varint(records.len() as i32);
                for rec in records {
                    let horiz = ((rec.local_x & 0x0F) << 4) | (rec.local_z & 0x0F);
                    w.write_u8(horiz);
                    w.write_u8(rec.y);
                    w.write_varint(rec.block_state);
                }
            }
            Self::BlockChange {
                location,
                block_state,
            } => {
                w.write_varint(0x23);
                w.write_position(*location);
                w.write_varint(*block_state);
            }
            Self::MapChunkBulk {
                sky_light_sent,
                columns,
            } => {
                if columns.len() > MAX_BULK_CHUNKS {
                    return Err(ProtocolError::LengthExceedsLimit {
                        actual: columns.len(),
                        limit: MAX_BULK_CHUNKS,
                    });
                }
                w.write_varint(0x26);
                w.write_bool(*sky_light_sent);
                w.write_varint(columns.len() as i32);
                for col in columns {
                    w.write_i32(col.chunk_x);
                    w.write_i32(col.chunk_z);
                    w.write_u16(col.primary_bit_mask);
                }
                for col in columns {
                    w.write_bytes(&col.data);
                }
            }
            Self::PlayerAbilities {
                flags,
                flying_speed,
                fov_modifier,
            } => {
                w.write_varint(0x39);
                w.write_u8(*flags);
                w.write_f32(*flying_speed);
                w.write_f32(*fov_modifier);
            }
            Self::PluginMessage { channel, data } => {
                w.write_varint(0x3F);
                w.write_string(channel)?;
                w.write_bytes(data);
            }
            Self::Disconnect { reason } => {
                w.write_varint(0x40);
                w.write_string(&reason.to_json_string()?)?;
            }
            Self::SetCompression { threshold } => {
                w.write_varint(0x46);
                w.write_varint(*threshold);
            }
            Self::Other { packet_id, .. } => {
                w.write_varint(*packet_id);
            }
        }
        Ok(w.into_bytes())
    }

    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = PacketReader::new(payload);
        let id = r.read_varint()?;
        match id {
            0x00 => Ok(Self::KeepAlive {
                keep_alive_id: r.read_varint()?,
            }),
            0x01 => Ok(Self::JoinGame {
                entity_id: r.read_i32()?,
                gamemode: r.read_u8()?,
                dimension: r.read_i8()?,
                difficulty: r.read_u8()?,
                max_players: r.read_u8()?,
                level_type: r.read_string(16 * 4)?,
                reduced_debug_info: r.read_bool()?,
            }),
            0x05 => Ok(Self::SpawnPosition {
                location: r.read_position()?,
            }),
            0x07 => Ok(Self::Respawn {
                dimension: r.read_i32()?,
                difficulty: r.read_u8()?,
                gamemode: r.read_u8()?,
                level_type: r.read_string(16 * 4)?,
            }),
            0x08 => Ok(Self::PlayerPositionAndLook {
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                yaw: r.read_f32()?,
                pitch: r.read_f32()?,
                flags: r.read_u8()?,
            }),
            0x12 => Ok(Self::EntityVelocity {
                entity_id: r.read_varint()?,
                velocity_x: r.read_i16()?,
                velocity_y: r.read_i16()?,
                velocity_z: r.read_i16()?,
            }),
            0x21 => Ok(Self::ChunkData {
                chunk_x: r.read_i32()?,
                chunk_z: r.read_i32()?,
                ground_up_continuous: r.read_bool()?,
                primary_bit_mask: r.read_u16()?,
                data: r.read_prefixed_bytes(MAX_PAYLOAD_BYTES)?,
            }),
            0x22 => {
                let chunk_x = r.read_i32()?;
                let chunk_z = r.read_i32()?;
                let count_raw = r.read_varint()?;
                if count_raw < 0 {
                    return Err(ProtocolError::NegativeLength(count_raw));
                }
                let count = count_raw as usize;
                if count > MAX_MULTI_BLOCK_RECORDS {
                    return Err(ProtocolError::LengthExceedsLimit {
                        actual: count,
                        limit: MAX_MULTI_BLOCK_RECORDS,
                    });
                }
                let mut records = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    let horiz = r.read_u8()?;
                    let y = r.read_u8()?;
                    let block_state = r.read_varint()?;
                    records.push(MultiBlockRecord {
                        local_x: (horiz >> 4) & 0x0F,
                        y,
                        local_z: horiz & 0x0F,
                        block_state,
                    });
                }
                Ok(Self::MultiBlockChange {
                    chunk_x,
                    chunk_z,
                    records,
                })
            }
            0x23 => Ok(Self::BlockChange {
                location: r.read_position()?,
                block_state: r.read_varint()?,
            }),
            0x26 => {
                let sky_light_sent = r.read_bool()?;
                let count_raw = r.read_varint()?;
                if count_raw < 0 {
                    return Err(ProtocolError::NegativeLength(count_raw));
                }
                let count = count_raw as usize;
                if count > MAX_BULK_CHUNKS {
                    return Err(ProtocolError::LengthExceedsLimit {
                        actual: count,
                        limit: MAX_BULK_CHUNKS,
                    });
                }
                let mut metas = Vec::with_capacity(count);
                let mut total_bytes: usize = 0;
                for _ in 0..count {
                    let chunk_x = r.read_i32()?;
                    let chunk_z = r.read_i32()?;
                    let primary_bit_mask = r.read_u16()?;
                    let len = chunk_column_byte_len(primary_bit_mask, sky_light_sent, true);
                    total_bytes = total_bytes.saturating_add(len);
                    if total_bytes > MAX_PAYLOAD_BYTES {
                        return Err(ProtocolError::LengthExceedsLimit {
                            actual: total_bytes,
                            limit: MAX_PAYLOAD_BYTES,
                        });
                    }
                    metas.push((chunk_x, chunk_z, primary_bit_mask, len));
                }
                let mut columns = Vec::with_capacity(count);
                for (chunk_x, chunk_z, primary_bit_mask, len) in metas {
                    let slice = r.read_bytes(len)?;
                    columns.push(ChunkColumnData {
                        chunk_x,
                        chunk_z,
                        primary_bit_mask,
                        data: slice.to_vec(),
                    });
                }
                Ok(Self::MapChunkBulk {
                    sky_light_sent,
                    columns,
                })
            }
            0x39 => Ok(Self::PlayerAbilities {
                flags: r.read_u8()?,
                flying_speed: r.read_f32()?,
                fov_modifier: r.read_f32()?,
            }),
            0x3F => Ok(Self::PluginMessage {
                channel: r.read_string(20 * 4)?,
                data: r.read_remaining_bounded(1_048_576)?,
            }),
            0x40 => {
                let raw = r.read_string(MAX_STRING_BYTES)?;
                Ok(Self::Disconnect {
                    reason: ChatComponent::from_json_str(&raw)?,
                })
            }
            0x46 => Ok(Self::SetCompression {
                threshold: r.read_varint()?,
            }),
            other => Ok(Self::Other {
                packet_id: other,
                payload_len: r.remaining(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_handshake_status_login_and_play_entry_packets() {
        let hs = HandshakePacket::new("play.example.net", 25565, NextState::Login);
        assert_eq!(
            hs.encode().and_then(|b| HandshakePacket::decode(&b)),
            Ok(hs)
        );

        let status_resp = StatusClientbound::Response {
            json: r#"{"version":{"name":"1.8.9","protocol":47},"players":{"max":100,"online":7},"description":{"text":"§6Toco Test"}}"#.to_string(),
        };
        assert_eq!(
            status_resp
                .encode()
                .and_then(|b| StatusClientbound::decode(&b)),
            Ok(status_resp.clone())
        );
        if let StatusClientbound::Response { json } = status_resp {
            let parsed = ServerStatusInfo::from_json_str(&json);
            assert!(parsed.is_ok());
            if let Ok(info) = parsed {
                assert_eq!(info.protocol_version, 47);
                assert_eq!(info.players_online, 7);
                assert_eq!(info.description.to_plain_text(), "Toco Test");
            }
        }

        let login_ok = LoginClientbound::LoginSuccess {
            uuid: "11111111-1111-1111-1111-111111111111".to_string(),
            username: "TocoTester".to_string(),
        };
        assert_eq!(
            login_ok.encode().and_then(|b| LoginClientbound::decode(&b)),
            Ok(login_ok)
        );

        let join = PlayClientbound::JoinGame {
            entity_id: 42,
            gamemode: 0,
            dimension: 0,
            difficulty: 2,
            max_players: 20,
            level_type: "default".to_string(),
            reduced_debug_info: false,
        };
        assert_eq!(
            join.encode().and_then(|b| PlayClientbound::decode(&b)),
            Ok(join)
        );

        let pos = PlayClientbound::PlayerPositionAndLook {
            x: 10.5,
            y: 64.0,
            z: -3.25,
            yaw: 90.0,
            pitch: 12.5,
            flags: 0,
        };
        assert_eq!(
            pos.encode().and_then(|b| PlayClientbound::decode(&b)),
            Ok(pos)
        );

        let brand = PlayServerbound::toco_brand();
        assert!(brand.is_ok());
        if let Ok(pkt) = brand {
            assert_eq!(
                pkt.encode().and_then(|b| PlayServerbound::decode(&b)),
                Ok(pkt.clone())
            );
            if let PlayServerbound::PluginMessage { channel, data } = pkt {
                assert_eq!(channel, "MC|Brand");
                let mut reader = PacketReader::new(&data);
                assert_eq!(reader.read_string(32), Ok("toco".to_string()));
            }
        }
    }

    #[test]
    fn round_trips_phase3_world_and_movement_packets() {
        let p_ground = PlayServerbound::Player { on_ground: true };
        assert_eq!(
            p_ground.encode().and_then(|b| PlayServerbound::decode(&b)),
            Ok(p_ground)
        );

        let p_pos = PlayServerbound::PlayerPosition {
            x: 12.25,
            y: 65.0,
            z: -8.75,
            on_ground: true,
        };
        assert_eq!(
            p_pos.encode().and_then(|b| PlayServerbound::decode(&b)),
            Ok(p_pos)
        );

        let p_look = PlayServerbound::PlayerLook {
            yaw: -45.5,
            pitch: 10.25,
            on_ground: false,
        };
        assert_eq!(
            p_look.encode().and_then(|b| PlayServerbound::decode(&b)),
            Ok(p_look)
        );

        let p_act = PlayServerbound::EntityAction {
            entity_id: 7,
            action: EntityActionKind::StartSprint,
            jump_boost: 0,
        };
        assert_eq!(
            p_act.encode().and_then(|b| PlayServerbound::decode(&b)),
            Ok(p_act)
        );

        let block_change = PlayClientbound::BlockChange {
            location: BlockPos {
                x: -10,
                y: 64,
                z: 22,
            },
            block_state: 1 << 4,
        };
        assert_eq!(
            block_change
                .encode()
                .and_then(|b| PlayClientbound::decode(&b)),
            Ok(block_change)
        );

        let multi = PlayClientbound::MultiBlockChange {
            chunk_x: -2,
            chunk_z: 3,
            records: vec![
                MultiBlockRecord {
                    local_x: 1,
                    y: 64,
                    local_z: 15,
                    block_state: 2 << 4,
                },
                MultiBlockRecord {
                    local_x: 14,
                    y: 70,
                    local_z: 0,
                    block_state: 0,
                },
            ],
        };
        assert_eq!(
            multi.encode().and_then(|b| PlayClientbound::decode(&b)),
            Ok(multi)
        );

        let col_len = chunk_column_byte_len(0x0001, true, true);
        let chunk = PlayClientbound::ChunkData {
            chunk_x: 0,
            chunk_z: -1,
            ground_up_continuous: true,
            primary_bit_mask: 0x0001,
            data: vec![0x10; col_len],
        };
        assert_eq!(
            chunk.encode().and_then(|b| PlayClientbound::decode(&b)),
            Ok(chunk)
        );

        let bulk = PlayClientbound::MapChunkBulk {
            sky_light_sent: true,
            columns: vec![
                ChunkColumnData {
                    chunk_x: 0,
                    chunk_z: 0,
                    primary_bit_mask: 0x0001,
                    data: vec![0x20; col_len],
                },
                ChunkColumnData {
                    chunk_x: 1,
                    chunk_z: 0,
                    primary_bit_mask: 0x0000,
                    data: vec![0x01; 256],
                },
            ],
        };
        assert_eq!(
            bulk.encode().and_then(|b| PlayClientbound::decode(&b)),
            Ok(bulk)
        );
    }
}
