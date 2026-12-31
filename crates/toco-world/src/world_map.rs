//! Multi-chunk 1.8.9 world storage (`WorldMap`), Protocol 47 chunk column decoder,
//! collision queries, and cross-chunk smooth-lit meshing.

use std::collections::{HashMap, HashSet};

use toco_protocol::{ChunkColumnData, MultiBlockRecord};

use crate::blocks::{Aabb, BlockState};
use crate::chunk::{BlockKind, ChunkMesh, ChunkVertex, FaceDir};
use crate::{SECTION_SIZE, SECTION_VOLUME, WorldError};

/// Number of vertical 16x16x16 sections in a 1.8.9 chunk column (`Y = 0..256`).
pub const SECTIONS_PER_COLUMN: usize = 16;

/// World-space coordinates of a single 16x16x16 render section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SectionPos {
    pub chunk_x: i32,
    pub section_y: i32,
    pub chunk_z: i32,
}

/// One 16x256x16 chunk column decoded from Minecraft 1.8.9 packets.
#[derive(Debug, Clone)]
pub struct ChunkColumn {
    sections: [Option<Box<[BlockState; SECTION_VOLUME]>>; SECTIONS_PER_COLUMN],
    pub biomes: [u8; 256],
}

impl Default for ChunkColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkColumn {
    pub fn new() -> Self {
        Self {
            sections: std::array::from_fn(|_| None),
            biomes: [1; 256], // Plains default
        }
    }

    pub fn get_block(&self, lx: usize, y: usize, lz: usize) -> BlockState {
        if lx >= SECTION_SIZE || lz >= SECTION_SIZE || y >= SECTIONS_PER_COLUMN * SECTION_SIZE {
            return BlockState::AIR;
        }
        let sy = y >> 4;
        let ly = y & 0x0F;
        match &self.sections[sy] {
            Some(sec) => sec[(ly << 8) | (lz << 4) | lx],
            None => BlockState::AIR,
        }
    }

    pub fn set_block(&mut self, lx: usize, y: usize, lz: usize, state: BlockState) {
        if lx >= SECTION_SIZE || lz >= SECTION_SIZE || y >= SECTIONS_PER_COLUMN * SECTION_SIZE {
            return;
        }
        let sy = y >> 4;
        let ly = y & 0x0F;
        if state.is_air() && self.sections[sy].is_none() {
            return;
        }
        let sec =
            self.sections[sy].get_or_insert_with(|| Box::new([BlockState::AIR; SECTION_VOLUME]));
        sec[(ly << 8) | (lz << 4) | lx] = state;
    }

    pub fn has_section(&self, sy: usize) -> bool {
        sy < SECTIONS_PER_COLUMN && self.sections[sy].is_some()
    }
}

/// Pure headless 1.8.9 world state holding loaded chunk columns and dirty mesh sections.
#[derive(Debug, Default, Clone)]
pub struct WorldMap {
    columns: HashMap<(i32, i32), ChunkColumn>,
    dirty_sections: HashSet<SectionPos>,
}

impl WorldMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn chunk_count(&self) -> usize {
        self.columns.len()
    }

    pub fn dirty_section_count(&self) -> usize {
        self.dirty_sections.len()
    }

    pub fn clear(&mut self) {
        self.columns.clear();
        self.dirty_sections.clear();
    }

    /// Reads the [`BlockState`] at world integer coordinates `(x, y, z)`.
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> BlockState {
        if !(0..256).contains(&y) {
            return BlockState::AIR;
        }
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        self.columns
            .get(&(cx, cz))
            .map(|col| col.get_block(lx, y as usize, lz))
            .unwrap_or(BlockState::AIR)
    }

    /// Writes a single block at world coordinates `(x, y, z)` and marks affected sections dirty.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        if !(0..256).contains(&y) {
            return;
        }
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        let sy = y >> 4;

        let col = self.columns.entry((cx, cz)).or_default();
        col.set_block(lx, y as usize, lz, state);
        self.mark_block_dirty(cx, sy, cz, lx, (y & 0x0F) as usize, lz);
    }

    /// Applies a Protocol 47 `0x21 ChunkData` packet (including 1.8.9 chunk unload).
    pub fn apply_chunk_data(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        ground_up_continuous: bool,
        primary_bit_mask: u16,
        has_sky_light: bool,
        data: &[u8],
    ) -> Result<(), WorldError> {
        // Canonical 1.8.9 chunk unload
        if ground_up_continuous && primary_bit_mask == 0 && data.is_empty() {
            self.columns.remove(&(chunk_x, chunk_z));
            for sy in 0..SECTIONS_PER_COLUMN as i32 {
                self.dirty_sections.insert(SectionPos {
                    chunk_x,
                    section_y: sy,
                    chunk_z,
                });
            }
            return Ok(());
        }

        let section_count = primary_bit_mask.count_ones() as usize;
        let block_bytes = section_count * SECTION_VOLUME * 2;
        let light_bytes = section_count * (SECTION_VOLUME / 2) * if has_sky_light { 2 } else { 1 };
        let biome_bytes = if ground_up_continuous { 256 } else { 0 };
        let expected_min = block_bytes + light_bytes + biome_bytes;
        if data.len() < expected_min {
            return Err(WorldError::InvalidChunkPayload {
                expected: expected_min,
                actual: data.len(),
            });
        }

        let col = if ground_up_continuous {
            let fresh = ChunkColumn::new();
            self.columns.insert((chunk_x, chunk_z), fresh);
            self.columns.entry((chunk_x, chunk_z)).or_default()
        } else {
            self.columns.entry((chunk_x, chunk_z)).or_default()
        };

        // 1.8.9 non-interleaved layout: all section u16 LE block states first
        let mut cursor = 0usize;
        for (sy, sec_slot) in col.sections.iter_mut().enumerate() {
            if (primary_bit_mask & (1u16 << sy)) == 0 {
                continue;
            }
            let sec = sec_slot.get_or_insert_with(|| Box::new([BlockState::AIR; SECTION_VOLUME]));
            for slot in sec.iter_mut() {
                let raw = u16::from_le_bytes([data[cursor], data[cursor + 1]]);
                *slot = BlockState(raw);
                cursor += 2;
            }
        }

        if ground_up_continuous {
            let biome_offset = block_bytes + light_bytes;
            if biome_offset + 256 <= data.len() {
                col.biomes
                    .copy_from_slice(&data[biome_offset..biome_offset + 256]);
            }
        }

        // Mark updated sections and horizontal neighbors dirty for seamless face culling
        for sy in 0..SECTIONS_PER_COLUMN as i32 {
            if (primary_bit_mask & (1u16 << sy)) != 0 || ground_up_continuous {
                self.dirty_sections.insert(SectionPos {
                    chunk_x,
                    section_y: sy,
                    chunk_z,
                });
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if self.columns.contains_key(&(chunk_x + dx, chunk_z + dz)) {
                        self.dirty_sections.insert(SectionPos {
                            chunk_x: chunk_x + dx,
                            section_y: sy,
                            chunk_z: chunk_z + dz,
                        });
                    }
                }
            }
        }

        Ok(())
    }

    /// Applies a Protocol 47 `0x26 MapChunkBulk` packet.
    pub fn apply_map_chunk_bulk(
        &mut self,
        sky_light_sent: bool,
        columns: &[ChunkColumnData],
    ) -> Result<(), WorldError> {
        for col in columns {
            self.apply_chunk_data(
                col.chunk_x,
                col.chunk_z,
                true,
                col.primary_bit_mask,
                sky_light_sent,
                &col.data,
            )?;
        }
        Ok(())
    }

    /// Applies a Protocol 47 `0x22 MultiBlockChange` packet.
    pub fn apply_multi_block_change(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        records: &[MultiBlockRecord],
    ) {
        for rec in records {
            let wx = chunk_x * 16 + i32::from(rec.local_x);
            let wy = i32::from(rec.y);
            let wz = chunk_z * 16 + i32::from(rec.local_z);
            self.set_block(wx, wy, wz, BlockState(rec.block_state as u16));
        }
    }

    /// Collects all solid block collision [`Aabb`]s intersecting `query` into `out`.
    pub fn collect_collision_boxes(&self, query: Aabb, out: &mut Vec<Aabb>) {
        out.clear();
        let min_x = query.min_x.floor() as i32;
        let max_x = query.max_x.floor() as i32;
        let min_y = (query.min_y.floor() as i32 - 1).max(0);
        let max_y = (query.max_y.floor() as i32).min(255);
        let min_z = query.min_z.floor() as i32;
        let max_z = query.max_z.floor() as i32;

        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                for bx in min_x..=max_x {
                    let state = self.get_block(bx, by, bz);
                    if let Some(aabb) = state.collision_box(bx, by, bz)
                        && aabb.intersects(query)
                    {
                        out.push(aabb);
                    }
                }
            }
        }
    }

    /// Checks whether any block intersecting `query` matches predicate `pred`.
    pub fn any_block_in_aabb(&self, query: Aabb, pred: impl Fn(BlockState) -> bool) -> bool {
        let min_x = query.min_x.floor() as i32;
        let max_x = query.max_x.floor() as i32;
        let min_y = (query.min_y.floor() as i32).max(0);
        let max_y = (query.max_y.floor() as i32).min(255);
        let min_z = query.min_z.floor() as i32;
        let max_z = query.max_z.floor() as i32;

        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                for bx in min_x..=max_x {
                    if pred(self.get_block(bx, by, bz)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Pops up to `max_count` dirty sections for bounded per-frame GPU mesh uploads.
    pub fn take_dirty_sections(&mut self, max_count: usize) -> Vec<SectionPos> {
        let mut taken = Vec::with_capacity(max_count.min(self.dirty_sections.len()));
        let keys: Vec<SectionPos> = self
            .dirty_sections
            .iter()
            .copied()
            .take(max_count)
            .collect();
        for pos in keys {
            self.dirty_sections.remove(&pos);
            taken.push(pos);
        }
        taken
    }

    /// Builds a smooth-lit world-space [`ChunkMesh`] for one 16x16x16 section,
    /// culling hidden faces seamlessly across neighboring chunks.
    pub fn mesh_section_world(&self, pos: SectionPos) -> ChunkMesh {
        let mut mesh = ChunkMesh::default();
        if !(0..SECTIONS_PER_COLUMN as i32).contains(&pos.section_y) {
            return mesh;
        }
        let Some(col) = self.columns.get(&(pos.chunk_x, pos.chunk_z)) else {
            return mesh;
        };
        if !col.has_section(pos.section_y as usize) {
            return mesh;
        }

        let base_x = pos.chunk_x * 16;
        let base_y = pos.section_y * 16;
        let base_z = pos.chunk_z * 16;

        for ly in 0..SECTION_SIZE {
            for lz in 0..SECTION_SIZE {
                for lx in 0..SECTION_SIZE {
                    let state = col.get_block(lx, (base_y as usize) + ly, lz);
                    let kind = state.to_visual_kind();
                    if kind == BlockKind::Air {
                        continue;
                    }
                    let wx = base_x + lx as i32;
                    let wy = base_y + ly as i32;
                    let wz = base_z + lz as i32;

                    for dir in FaceDir::ALL {
                        let [ox, oy, oz] = dir.offset();
                        let neighbor = self.get_block(wx + ox, wy + oy, wz + oz);
                        if neighbor.is_opaque_cube() {
                            continue;
                        }
                        if kind == BlockKind::OakLeaves
                            && neighbor.to_visual_kind() == BlockKind::OakLeaves
                        {
                            continue;
                        }
                        self.emit_world_face(&mut mesh, wx, wy, wz, kind, dir);
                    }
                }
            }
        }

        mesh
    }

    fn emit_world_face(
        &self,
        mesh: &mut ChunkMesh,
        wx: i32,
        wy: i32,
        wz: i32,
        kind: BlockKind,
        dir: FaceDir,
    ) {
        let (tex_layer, tint_id) = kind.face_appearance(dir);
        let dir_light = dir.directional_light();
        let (corners, axes) = face_geometry(dir);
        let [nx, ny, nz] = dir.offset();
        let (u_axis, v_axis) = axes;

        let mut ao = [0u8; 4];
        let mut verts = [ChunkVertex::new([0.0; 3], 0, 0, 0, 255, 0); 4];

        for i in 0..4 {
            let [cx, cy, cz] = corners[i];
            let su = if corner_sign_u(i) > 0 { 1 } else { -1 };
            let sv = if corner_sign_v(i) > 0 { 1 } else { -1 };

            let s1 = self
                .get_block(
                    wx + nx + u_axis[0] * su,
                    wy + ny + u_axis[1] * su,
                    wz + nz + u_axis[2] * su,
                )
                .is_opaque_cube();
            let s2 = self
                .get_block(
                    wx + nx + v_axis[0] * sv,
                    wy + ny + v_axis[1] * sv,
                    wz + nz + v_axis[2] * sv,
                )
                .is_opaque_cube();
            let corner_occ = self
                .get_block(
                    wx + nx + u_axis[0] * su + v_axis[0] * sv,
                    wy + ny + u_axis[1] * su + v_axis[1] * sv,
                    wz + nz + u_axis[2] * su + v_axis[2] * sv,
                )
                .is_opaque_cube();

            let occ = if s1 && s2 {
                3
            } else {
                u8::from(s1) + u8::from(s2) + u8::from(corner_occ)
            };
            ao[i] = occ;
            let ao_factor = match occ {
                0 => 1.0,
                1 => 0.80,
                2 => 0.62,
                _ => 0.44,
            };
            let light = (dir_light * ao_factor * 255.0).round().clamp(0.0, 255.0) as u8;
            verts[i] = ChunkVertex::new(
                [wx as f32 + cx, wy as f32 + cy, wz as f32 + cz],
                tex_layer,
                i as u8,
                dir as u8,
                light,
                tint_id,
            );
        }

        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&verts);
        if ao[0] + ao[2] > ao[1] + ao[3] {
            mesh.indices.extend_from_slice(&[
                base + 1,
                base + 2,
                base + 3,
                base + 1,
                base + 3,
                base,
            ]);
        } else {
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        mesh.face_count += 1;
    }

    fn mark_block_dirty(&mut self, cx: i32, sy: i32, cz: i32, lx: usize, ly: usize, lz: usize) {
        self.dirty_sections.insert(SectionPos {
            chunk_x: cx,
            section_y: sy,
            chunk_z: cz,
        });
        if lx == 0 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx - 1,
                section_y: sy,
                chunk_z: cz,
            });
        } else if lx == 15 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx + 1,
                section_y: sy,
                chunk_z: cz,
            });
        }
        if lz == 0 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx,
                section_y: sy,
                chunk_z: cz - 1,
            });
        } else if lz == 15 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx,
                section_y: sy,
                chunk_z: cz + 1,
            });
        }
        if ly == 0 && sy > 0 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx,
                section_y: sy - 1,
                chunk_z: cz,
            });
        } else if ly == 15 && sy + 1 < SECTIONS_PER_COLUMN as i32 {
            self.dirty_sections.insert(SectionPos {
                chunk_x: cx,
                section_y: sy + 1,
                chunk_z: cz,
            });
        }
    }
}

const fn corner_sign_u(i: usize) -> i32 {
    match i {
        1 | 2 => 1,
        _ => -1,
    }
}

const fn corner_sign_v(i: usize) -> i32 {
    match i {
        2 | 3 => 1,
        _ => -1,
    }
}

type FaceGeometry = ([[f32; 3]; 4], ([i32; 3], [i32; 3]));

const fn face_geometry(dir: FaceDir) -> FaceGeometry {
    match dir {
        FaceDir::Top => (
            [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
            ],
            ([0, 0, 1], [1, 0, 0]),
        ),
        FaceDir::Bottom => (
            [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
            ],
            ([0, 0, -1], [1, 0, 0]),
        ),
        FaceDir::East => (
            [
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            ([0, -1, 0], [0, 0, -1]),
        ),
        FaceDir::West => (
            [
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            ([0, -1, 0], [0, 0, 1]),
        ),
        FaceDir::South => (
            [
                [0.0, 1.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            ([0, -1, 0], [1, 0, 0]),
        ),
        FaceDir::North => (
            [
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            ([0, -1, 0], [-1, 0, 0]),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_1_8_9_chunk_data_and_culls_across_chunk_borders() {
        // Build a 1-section (section 4 -> Y=64..80) flat floor at ly=0 (Y=64) across two adjacent chunks
        let mut payload = vec![0u8; 8192 + 2048 + 2048 + 256];
        for lz in 0..16 {
            for lx in 0..16 {
                let idx = (lz << 4) | lx;
                let le = BlockState::STONE.0.to_le_bytes();
                payload[idx * 2] = le[0];
                payload[idx * 2 + 1] = le[1];
            }
        }

        let mut world = WorldMap::new();
        assert_eq!(
            world.apply_chunk_data(0, 0, true, 1 << 4, true, &payload),
            Ok(())
        );
        assert_eq!(
            world.apply_chunk_data(1, 0, true, 1 << 4, true, &payload),
            Ok(())
        );
        assert_eq!(world.get_block(0, 64, 0), BlockState::STONE);
        assert_eq!(world.get_block(16, 64, 0), BlockState::STONE);
        assert_eq!(world.get_block(0, 65, 0), BlockState::AIR);

        // Single 16x16 flat slab normally has 256 top + 256 bottom + 4*16 sides = 576 faces.
        // With neighbor chunk (1,0) touching +X, 16 East faces are culled -> 560 faces!
        let mesh0 = world.mesh_section_world(SectionPos {
            chunk_x: 0,
            section_y: 4,
            chunk_z: 0,
        });
        assert_eq!(mesh0.face_count, 560);

        // Unload chunk (1, 0) via canonical 1.8.9 unload packet
        assert_eq!(world.apply_chunk_data(1, 0, true, 0, true, &[]), Ok(()));
        assert_eq!(world.chunk_count(), 1);
        assert_eq!(world.get_block(16, 64, 0), BlockState::AIR);
    }

    #[test]
    fn negative_coordinates_and_collision_queries_work_accurately() {
        let mut world = WorldMap::new();
        world.set_block(-1, 63, -1, BlockState::GRASS);
        assert_eq!(world.get_block(-1, 63, -1), BlockState::GRASS);

        let mut boxes = Vec::new();
        world.collect_collision_boxes(Aabb::player_at(-0.5, 63.5, -0.5), &mut boxes);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0], Aabb::new(-1.0, 63.0, -1.0, 0.0, 64.0, 0.0));
    }
}
