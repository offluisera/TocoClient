//! Pure headless 16x16x16 chunk section storage and greedy/culled smooth-lit mesh generation.
//!
//! Produces compact 16-byte vertices (meeting the <= 20-byte target in section 6.2) with
//! hidden-face culling and classic voxel per-vertex ambient occlusion (smooth lighting).

use bytemuck::{Pod, Zeroable};

use crate::{SECTION_SIZE, SECTION_VOLUME, WorldError, section_index};

/// Compact 16-byte chunk vertex (`<= 20` bytes per section 6.2).
///
/// Bit layout of `packed`:
/// - bits `0..=9`   (`10` bits): texture layer index (up to 1024 block faces)
/// - bits `10..=11` (`2` bits):  UV corner (`0=(0,0), 1=(1,0), 2=(1,1), 3=(0,1)`)
/// - bits `12..=14` (`3` bits):  face normal (`0=+Y, 1=-Y, 2=+X, 3=-X, 4=+Z, 5=-Z`)
/// - bits `15..=22` (`8` bits):  smooth lighting / AO factor (`0..=255`)
/// - bits `23..=26` (`4` bits):  biome/tint tag (`0=none, 1=grass, 2=foliage`)
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ChunkVertex {
    pub position: [f32; 3],
    pub packed: u32,
}

impl ChunkVertex {
    pub const fn new(
        position: [f32; 3],
        texture_layer: u16,
        uv_corner: u8,
        normal_idx: u8,
        light: u8,
        tint_id: u8,
    ) -> Self {
        let packed = (texture_layer as u32 & 0x3FF)
            | (((uv_corner as u32) & 0x3) << 10)
            | (((normal_idx as u32) & 0x7) << 12)
            | ((light as u32) << 15)
            | (((tint_id as u32) & 0xF) << 23);
        Self { position, packed }
    }
}

/// Basic block kinds for the Phase 1 16x16x16 test chunk and early world meshing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum BlockKind {
    #[default]
    Air = 0,
    Stone = 1,
    Grass = 2,
    Dirt = 3,
    Cobblestone = 4,
    OakPlanks = 5,
    OakLog = 6,
    OakLeaves = 7,
    Sand = 8,
}

/// Face direction of a voxel cube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FaceDir {
    Top = 0,    // +Y
    Bottom = 1, // -Y
    East = 2,   // +X
    West = 3,   // -X
    South = 4,  // +Z
    North = 5,  // -Z
}

impl FaceDir {
    pub const ALL: [Self; 6] = [
        Self::Top,
        Self::Bottom,
        Self::East,
        Self::West,
        Self::South,
        Self::North,
    ];

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Self::Top => [0, 1, 0],
            Self::Bottom => [0, -1, 0],
            Self::East => [1, 0, 0],
            Self::West => [-1, 0, 0],
            Self::South => [0, 0, 1],
            Self::North => [0, 0, -1],
        }
    }

    /// Subtle directional shading matching classic voxel sun angles (`+Y` brightest, `-Y` darkest).
    pub const fn directional_light(self) -> f32 {
        match self {
            Self::Top => 1.0,
            Self::South | Self::North => 0.84,
            Self::East | Self::West => 0.72,
            Self::Bottom => 0.56,
        }
    }
}

/// Texture layer mapping indices (kept numeric in `toco-world` to stay decoupled from `toco-assets`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum BlockFaceTexture {
    Stone = 0,
    GrassTop = 1,
    GrassSide = 2,
    Dirt = 3,
    Cobblestone = 4,
    OakPlanks = 5,
    OakLogSide = 6,
    OakLogTop = 7,
    OakLeaves = 8,
    Sand = 9,
}

impl BlockKind {
    pub const fn is_solid(self) -> bool {
        !matches!(self, Self::Air)
    }

    /// Returns whether this block fully occludes neighboring opaque block faces.
    pub const fn is_opaque(self) -> bool {
        !matches!(self, Self::Air | Self::OakLeaves)
    }

    /// Resolves `(texture_layer, tint_id)` for a given face direction.
    pub const fn face_appearance(self, dir: FaceDir) -> (u16, u8) {
        match (self, dir) {
            (Self::Stone, _) => (BlockFaceTexture::Stone as u16, 0),
            (Self::Grass, FaceDir::Top) => (BlockFaceTexture::GrassTop as u16, 1),
            (Self::Grass, FaceDir::Bottom) => (BlockFaceTexture::Dirt as u16, 0),
            (Self::Grass, _) => (BlockFaceTexture::GrassSide as u16, 0),
            (Self::Dirt, _) => (BlockFaceTexture::Dirt as u16, 0),
            (Self::Cobblestone, _) => (BlockFaceTexture::Cobblestone as u16, 0),
            (Self::OakPlanks, _) => (BlockFaceTexture::OakPlanks as u16, 0),
            (Self::OakLog, FaceDir::Top | FaceDir::Bottom) => {
                (BlockFaceTexture::OakLogTop as u16, 0)
            }
            (Self::OakLog, _) => (BlockFaceTexture::OakLogSide as u16, 0),
            (Self::OakLeaves, _) => (BlockFaceTexture::OakLeaves as u16, 2),
            (Self::Sand, _) => (BlockFaceTexture::Sand as u16, 0),
            (Self::Air, _) => (0, 0),
        }
    }
}

/// Dense 16x16x16 cubic chunk section.
#[derive(Debug, Clone)]
pub struct ChunkSection {
    blocks: [BlockKind; SECTION_VOLUME],
}

impl Default for ChunkSection {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkSection {
    pub const fn new() -> Self {
        Self {
            blocks: [BlockKind::Air; SECTION_VOLUME],
        }
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Result<BlockKind, WorldError> {
        let idx = section_index(x, y, z)?;
        Ok(self.blocks[idx])
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, kind: BlockKind) -> Result<(), WorldError> {
        let idx = section_index(x, y, z)?;
        self.blocks[idx] = kind;
        Ok(())
    }

    fn is_occluder_signed(&self, x: i32, y: i32, z: i32) -> bool {
        if !(0..SECTION_SIZE as i32).contains(&x)
            || !(0..SECTION_SIZE as i32).contains(&y)
            || !(0..SECTION_SIZE as i32).contains(&z)
        {
            return false;
        }
        self.get(x as usize, y as usize, z as usize)
            .map(BlockKind::is_opaque)
            .unwrap_or(false)
    }

    /// Generates an attractive 16x16x16 Phase 1 test scene (tiered grass terrain, stone arch,
    /// wooden hut corner, and an oak tree) to exercise face culling, smooth AO, and mipmaps.
    pub fn build_phase1_test_chunk() -> Self {
        let mut s = Self::new();
        for z in 0..SECTION_SIZE {
            for x in 0..SECTION_SIZE {
                // Base stone + dirt + grass island with gentle height variation
                let hill = if (x as i32 - 5).abs() + (z as i32 - 5).abs() <= 4 {
                    5
                } else if x >= 11 && z >= 10 {
                    3
                } else {
                    4
                };

                for y in 0..=hill {
                    let block = if y <= 1 {
                        BlockKind::Stone
                    } else if y < hill {
                        BlockKind::Dirt
                    } else if x >= 11 && z >= 10 {
                        BlockKind::Sand
                    } else {
                        BlockKind::Grass
                    };
                    let _ = s.set(x, y, z, block);
                }
            }
        }

        // Cobblestone & planks small ruin / arch (great for testing concave AO shadows!)
        for y in 5..=8 {
            let _ = s.set(2, y, 11, BlockKind::Cobblestone);
            let _ = s.set(6, y, 11, BlockKind::Cobblestone);
        }
        for x in 2..=6 {
            let _ = s.set(x, 9, 11, BlockKind::OakPlanks);
        }
        let _ = s.set(3, 5, 11, BlockKind::Cobblestone);
        let _ = s.set(5, 5, 11, BlockKind::Cobblestone);

        // Oak tree on the grassy hill around (5, 6..12, 5)
        for y in 6..=9 {
            let _ = s.set(5, y, 5, BlockKind::OakLog);
        }
        for dy in 9..=11 {
            let radius: i32 = if dy == 11 { 1 } else { 2 };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if dx == 0 && dz == 0 && dy == 9 {
                        continue;
                    }
                    if dy == 11 && dx.abs() == 1 && dz.abs() == 1 {
                        continue;
                    }
                    let lx = (5 + dx) as usize;
                    let lz = (5 + dz) as usize;
                    let _ = s.set(lx, dy, lz, BlockKind::OakLeaves);
                }
            }
        }

        s
    }
}

/// Generated indexed triangle mesh for one 16x16x16 section.
#[derive(Debug, Default, Clone)]
pub struct ChunkMesh {
    pub vertices: Vec<ChunkVertex>,
    pub indices: Vec<u32>,
    pub face_count: usize,
}

/// Builds a culled, smooth-lit (per-vertex AO) triangle mesh from a [`ChunkSection`].
pub fn mesh_section(section: &ChunkSection) -> ChunkMesh {
    let mut mesh = ChunkMesh::default();

    for y in 0..SECTION_SIZE {
        for z in 0..SECTION_SIZE {
            for x in 0..SECTION_SIZE {
                let Ok(kind) = section.get(x, y, z) else {
                    continue;
                };
                if !kind.is_solid() {
                    continue;
                }

                let ix = x as i32;
                let iy = y as i32;
                let iz = z as i32;

                for dir in FaceDir::ALL {
                    let [ox, oy, oz] = dir.offset();
                    let nx = ix + ox;
                    let ny = iy + oy;
                    let nz = iz + oz;

                    // Cull hidden faces between opaque neighbors
                    if kind.is_opaque() && section.is_occluder_signed(nx, ny, nz) {
                        continue;
                    }

                    let (tex_layer, tint_id) = kind.face_appearance(dir);
                    let (corners, ao_offsets) = face_geometry(dir);
                    let base_vertex = mesh.vertices.len() as u32;
                    let mut ao_levels = [0u8; 4];

                    for i in 0..4 {
                        let c = corners[i];
                        let [s1, s2, cr] = ao_offsets[i];
                        let side1 = section.is_occluder_signed(nx + s1[0], ny + s1[1], nz + s1[2]);
                        let side2 = section.is_occluder_signed(nx + s2[0], ny + s2[1], nz + s2[2]);
                        let corner = section.is_occluder_signed(nx + cr[0], ny + cr[1], nz + cr[2]);

                        let ao_occ = if side1 && side2 {
                            3u8
                        } else {
                            u8::from(side1) + u8::from(side2) + u8::from(corner)
                        };
                        ao_levels[i] = ao_occ;

                        let ao_factor = match ao_occ {
                            0 => 1.0,
                            1 => 0.80,
                            2 => 0.62,
                            _ => 0.44,
                        };
                        let light_f = (dir.directional_light() * ao_factor).clamp(0.15, 1.0);
                        let light_byte = (light_f * 255.0).round() as u8;

                        mesh.vertices.push(ChunkVertex::new(
                            [x as f32 + c[0], y as f32 + c[1], z as f32 + c[2]],
                            tex_layer,
                            i as u8,
                            dir as u8,
                            light_byte,
                            tint_id,
                        ));
                    }

                    // Flip quad diagonal when AO anisotropy requires smooth symmetric interpolation
                    if ao_levels[0] + ao_levels[2] > ao_levels[1] + ao_levels[3] {
                        mesh.indices.extend_from_slice(&[
                            base_vertex + 1,
                            base_vertex + 2,
                            base_vertex + 3,
                            base_vertex + 1,
                            base_vertex + 3,
                            base_vertex,
                        ]);
                    } else {
                        mesh.indices.extend_from_slice(&[
                            base_vertex,
                            base_vertex + 1,
                            base_vertex + 2,
                            base_vertex,
                            base_vertex + 2,
                            base_vertex + 3,
                        ]);
                    }
                    mesh.face_count += 1;
                }
            }
        }
    }

    mesh
}

type QuadCorners = [[f32; 3]; 4];
type QuadAoOffsets = [[[i32; 3]; 3]; 4];

/// Returns counter-clockwise outward-facing quad vertices and per-vertex `(side1, side2, corner)` AO sample offsets.
const fn face_geometry(dir: FaceDir) -> (QuadCorners, QuadAoOffsets) {
    match dir {
        FaceDir::Top => (
            [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
            ],
            [
                [[-1, 0, 0], [0, 0, -1], [-1, 0, -1]],
                [[-1, 0, 0], [0, 0, 1], [-1, 0, 1]],
                [[1, 0, 0], [0, 0, 1], [1, 0, 1]],
                [[1, 0, 0], [0, 0, -1], [1, 0, -1]],
            ],
        ),
        FaceDir::Bottom => (
            [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
            ],
            [
                [[-1, 0, 0], [0, 0, 1], [-1, 0, 1]],
                [[-1, 0, 0], [0, 0, -1], [-1, 0, -1]],
                [[1, 0, 0], [0, 0, -1], [1, 0, -1]],
                [[1, 0, 0], [0, 0, 1], [1, 0, 1]],
            ],
        ),
        FaceDir::East => (
            [
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            [
                [[0, 1, 0], [0, 0, 1], [0, 1, 1]],
                [[0, -1, 0], [0, 0, 1], [0, -1, 1]],
                [[0, -1, 0], [0, 0, -1], [0, -1, -1]],
                [[0, 1, 0], [0, 0, -1], [0, 1, -1]],
            ],
        ),
        FaceDir::West => (
            [
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            [
                [[0, 1, 0], [0, 0, -1], [0, 1, -1]],
                [[0, -1, 0], [0, 0, -1], [0, -1, -1]],
                [[0, -1, 0], [0, 0, 1], [0, -1, 1]],
                [[0, 1, 0], [0, 0, 1], [0, 1, 1]],
            ],
        ),
        FaceDir::South => (
            [
                [0.0, 1.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            [
                [[-1, 0, 0], [0, 1, 0], [-1, 1, 0]],
                [[-1, 0, 0], [0, -1, 0], [-1, -1, 0]],
                [[1, 0, 0], [0, -1, 0], [1, -1, 0]],
                [[1, 0, 0], [0, 1, 0], [1, 1, 0]],
            ],
        ),
        FaceDir::North => (
            [
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            [
                [[1, 0, 0], [0, 1, 0], [1, 1, 0]],
                [[1, 0, 0], [0, -1, 0], [1, -1, 0]],
                [[-1, 0, 0], [0, -1, 0], [-1, -1, 0]],
                [[-1, 0, 0], [0, 1, 0], [-1, 1, 0]],
            ],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertex_stays_under_20_byte_budget() {
        assert_eq!(std::mem::size_of::<ChunkVertex>(), 16);
        assert!(std::mem::size_of::<ChunkVertex>() <= 20);
    }

    #[test]
    fn face_culling_produces_exact_face_counts() {
        // 1 isolated stone block -> 6 faces
        let mut one = ChunkSection::new();
        assert!(one.set(4, 4, 4, BlockKind::Stone).is_ok());
        let m1 = mesh_section(&one);
        assert_eq!(m1.face_count, 6);
        assert_eq!(m1.vertices.len(), 24);
        assert_eq!(m1.indices.len(), 36);

        // 2 adjacent stone blocks -> 10 faces (2 shared faces culled)
        assert!(one.set(5, 4, 4, BlockKind::Stone).is_ok());
        let m2 = mesh_section(&one);
        assert_eq!(m2.face_count, 10);

        // Solid 3x3x3 cube -> 54 outer faces (center block completely culled)
        let mut cube = ChunkSection::new();
        for y in 2..5 {
            for z in 2..5 {
                for x in 2..5 {
                    assert!(cube.set(x, y, z, BlockKind::Stone).is_ok());
                }
            }
        }
        let m3 = mesh_section(&cube);
        assert_eq!(m3.face_count, 54);
    }

    #[test]
    fn smooth_ao_darkens_concave_corner_vertices() {
        let mut s = ChunkSection::new();
        assert!(s.set(4, 4, 4, BlockKind::Stone).is_ok());
        assert!(s.set(5, 5, 4, BlockKind::Stone).is_ok()); // occluder above+east of (4,4,4) top face
        let mesh = mesh_section(&s);
        // Find vertices on top face of (4,4,4) and verify brightness varies (smooth AO active)
        let lights: Vec<u8> = mesh
            .vertices
            .iter()
            .filter(|v| {
                (v.position[1] - 5.0).abs() < 0.01
                    && v.position[0] <= 5.01
                    && ((v.packed >> 12) & 0x7) == FaceDir::Top as u32
            })
            .map(|v| ((v.packed >> 15) & 0xFF) as u8)
            .collect();
        assert!(lights.iter().min() < lights.iter().max());
    }

    #[test]
    fn phase1_test_chunk_builds_non_empty_mesh() {
        let chunk = ChunkSection::build_phase1_test_chunk();
        let mesh = mesh_section(&chunk);
        assert!(mesh.face_count > 500);
        assert_eq!(mesh.indices.len(), mesh.face_count * 6);
    }
}
