//! Pure world representation: blocks, 16x16x16 chunk sections, lighting, biomes, collisions, and meshing data.
//!
//! Strictly headless: depends only on `toco-protocol` (never on GPU, windowing, or network/asset downloads).

pub mod blocks;
pub mod chunk;
pub mod world_map;

use thiserror::Error;
use toco_protocol::PROTOCOL_VERSION_1_8_9;

pub use blocks::{Aabb, BlockState, block_id};
pub use chunk::{
    BlockFaceTexture, BlockKind, ChunkMesh, ChunkSection, ChunkVertex, FaceDir, mesh_section,
};
pub use world_map::{ChunkColumn, SECTIONS_PER_COLUMN, SectionPos, WorldMap};

/// Side length of a cubic chunk section in blocks.
pub const SECTION_SIZE: usize = 16;

/// Total blocks stored inside a single 16x16x16 section.
pub const SECTION_VOLUME: usize = SECTION_SIZE * SECTION_SIZE * SECTION_SIZE;

/// Errors emitted by world storage or indexing operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WorldError {
    /// Local block coordinates fell outside `0..16`.
    #[error("section coordinate out of bounds: ({x}, {y}, {z})")]
    CoordinateOutOfBounds { x: usize, y: usize, z: usize },
    /// Raw 1.8.9 chunk column payload was shorter than required by its section bitmask.
    #[error("chunk payload truncated: expected at least {expected} bytes, got {actual}")]
    InvalidChunkPayload { expected: usize, actual: usize },
}

/// Converts local `(x, y, z)` section coordinates into a linear block index.
pub fn section_index(x: usize, y: usize, z: usize) -> Result<usize, WorldError> {
    if x >= SECTION_SIZE || y >= SECTION_SIZE || z >= SECTION_SIZE {
        return Err(WorldError::CoordinateOutOfBounds { x, y, z });
    }
    Ok((y << 8) | (z << 4) | x)
}

/// Returns the Minecraft protocol version supported by this world data model.
pub const fn target_protocol() -> i32 {
    PROTOCOL_VERSION_1_8_9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_valid_section_index_and_rejects_overflow() {
        assert_eq!(section_index(0, 0, 0), Ok(0));
        assert_eq!(section_index(15, 15, 15), Ok(SECTION_VOLUME - 1));
        assert_eq!(
            section_index(16, 0, 0),
            Err(WorldError::CoordinateOutOfBounds { x: 16, y: 0, z: 0 })
        );
    }
}
