//! Minecraft 1.8.9 block state table, physical properties, and Axis-Aligned Bounding Box (`Aabb`) math.
//!
//! Written clean-room from public Minecraft 1.8.9 block ID & physics documentation.

use crate::BlockKind;

/// Packed 1.8.9 block state: `(block_id << 4) | (metadata & 0x0F)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct BlockState(pub u16);

impl BlockState {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(block_id::STONE << 4);
    pub const GRASS: Self = Self(block_id::GRASS << 4);
    pub const DIRT: Self = Self(block_id::DIRT << 4);
    pub const COBBLESTONE: Self = Self(block_id::COBBLESTONE << 4);
    pub const OAK_PLANKS: Self = Self(block_id::PLANKS << 4);
    pub const BEDROCK: Self = Self(block_id::BEDROCK << 4);
    pub const WATER: Self = Self(block_id::WATER << 4);
    pub const LAVA: Self = Self(block_id::LAVA << 4);
    pub const SAND: Self = Self(block_id::SAND << 4);
    pub const COBWEB: Self = Self(block_id::COBWEB << 4);
    pub const STONE_SLAB_BOTTOM: Self = Self(block_id::STONE_SLAB << 4);
    pub const LADDER: Self = Self(block_id::LADDER << 4);
    pub const ICE: Self = Self(block_id::ICE << 4);
    pub const SOUL_SAND: Self = Self(block_id::SOUL_SAND << 4);
    pub const PACKED_ICE: Self = Self(block_id::PACKED_ICE << 4);

    pub const fn from_id_meta(id: u16, meta: u8) -> Self {
        Self((id << 4) | ((meta as u16) & 0x0F))
    }

    pub const fn block_id(self) -> u16 {
        self.0 >> 4
    }

    pub const fn metadata(self) -> u8 {
        (self.0 & 0x0F) as u8
    }

    pub const fn is_air(self) -> bool {
        self.block_id() == block_id::AIR
    }

    pub const fn is_water(self) -> bool {
        matches!(self.block_id(), block_id::FLOWING_WATER | block_id::WATER)
    }

    pub const fn is_lava(self) -> bool {
        matches!(self.block_id(), block_id::FLOWING_LAVA | block_id::LAVA)
    }

    pub const fn is_climbable(self) -> bool {
        matches!(self.block_id(), block_id::LADDER | block_id::VINE)
    }

    pub const fn is_cobweb(self) -> bool {
        self.block_id() == block_id::COBWEB
    }

    pub const fn is_soul_sand(self) -> bool {
        self.block_id() == block_id::SOUL_SAND
    }

    /// Block surface slipperiness used by 1.8.9 horizontal friction calculations.
    /// Standard blocks = `0.6`, ice/packed ice = `0.98`, slime = `0.8`.
    pub const fn slipperiness(self) -> f32 {
        match self.block_id() {
            block_id::ICE | block_id::PACKED_ICE => 0.98,
            block_id::SLIME => 0.8,
            _ => 0.6,
        }
    }

    /// Returns whether this block occludes adjacent opaque faces during chunk meshing.
    pub const fn is_opaque_cube(self) -> bool {
        !matches!(
            self.block_id(),
            block_id::AIR
                | block_id::SAPLING
                | block_id::FLOWING_WATER
                | block_id::WATER
                | block_id::FLOWING_LAVA
                | block_id::LAVA
                | block_id::LEAVES
                | block_id::GLASS
                | block_id::COBWEB
                | block_id::TALL_GRASS
                | block_id::DEAD_BUSH
                | block_id::YELLOW_FLOWER
                | block_id::RED_FLOWER
                | block_id::BROWN_MUSHROOM
                | block_id::RED_MUSHROOM
                | block_id::STONE_SLAB
                | block_id::TORCH
                | block_id::FIRE
                | block_id::CHEST
                | block_id::WHEAT
                | block_id::SIGN_POST
                | block_id::WOODEN_DOOR
                | block_id::LADDER
                | block_id::RAIL
                | block_id::WALL_SIGN
                | block_id::LEVER
                | block_id::STONE_PRESSURE_PLATE
                | block_id::IRON_DOOR
                | block_id::WOODEN_PRESSURE_PLATE
                | block_id::REDSTONE_TORCH_OFF
                | block_id::REDSTONE_TORCH_ON
                | block_id::STONE_BUTTON
                | block_id::SNOW_LAYER
                | block_id::ICE
                | block_id::REEDS
                | block_id::FENCE
                | block_id::GLASS_PANE
                | block_id::VINE
                | block_id::FENCE_GATE
                | block_id::WOODEN_SLAB
                | block_id::LEAVES2
                | block_id::CARPET
                | block_id::DOUBLE_PLANT
                | block_id::STAINED_GLASS
                | block_id::STAINED_GLASS_PANE
                | block_id::BARRIER
        )
    }

    /// Returns the world-space collision [`Aabb`] for a block at integer `(bx, by, bz)`,
    /// or `None` if entities pass through it freely.
    pub fn collision_box(self, bx: i32, by: i32, bz: i32) -> Option<Aabb> {
        let x = f64::from(bx);
        let y = f64::from(by);
        let z = f64::from(bz);

        match self.block_id() {
            // Non-collidable / pass-through blocks
            block_id::AIR
            | block_id::SAPLING
            | block_id::FLOWING_WATER
            | block_id::WATER
            | block_id::FLOWING_LAVA
            | block_id::LAVA
            | block_id::COBWEB
            | block_id::TALL_GRASS
            | block_id::DEAD_BUSH
            | block_id::YELLOW_FLOWER
            | block_id::RED_FLOWER
            | block_id::BROWN_MUSHROOM
            | block_id::RED_MUSHROOM
            | block_id::TORCH
            | block_id::FIRE
            | block_id::WHEAT
            | block_id::SIGN_POST
            | block_id::LADDER
            | block_id::RAIL
            | block_id::WALL_SIGN
            | block_id::LEVER
            | block_id::STONE_PRESSURE_PLATE
            | block_id::WOODEN_PRESSURE_PLATE
            | block_id::REDSTONE_TORCH_OFF
            | block_id::REDSTONE_TORCH_ON
            | block_id::STONE_BUTTON
            | block_id::REEDS
            | block_id::VINE
            | block_id::DOUBLE_PLANT => None,

            // Half-height slabs (top half when bit 3 is set)
            block_id::STONE_SLAB | block_id::WOODEN_SLAB => {
                if (self.metadata() & 0x08) != 0 {
                    Some(Aabb::new(x, y + 0.5, z, x + 1.0, y + 1.0, z + 1.0))
                } else {
                    Some(Aabb::new(x, y, z, x + 1.0, y + 0.5, z + 1.0))
                }
            }

            // Soul sand has 0.875 height in 1.8.9 (sinks entities 2 pixels and slows them)
            block_id::SOUL_SAND => Some(Aabb::new(x, y, z, x + 1.0, y + 0.875, z + 1.0)),

            // Snow layer collision height = (layers - 1) * 0.125 (single layer has no collision)
            block_id::SNOW_LAYER => {
                let layers = self.metadata() & 0x07;
                if layers == 0 {
                    None
                } else {
                    Some(Aabb::new(
                        x,
                        y,
                        z,
                        x + 1.0,
                        y + f64::from(layers) * 0.125,
                        z + 1.0,
                    ))
                }
            }

            // Carpet = 1/16 block tall
            block_id::CARPET => Some(Aabb::new(x, y, z, x + 1.0, y + 0.0625, z + 1.0)),

            // Fences are 1.5 blocks tall
            block_id::FENCE => Some(Aabb::new(x, y, z, x + 1.0, y + 1.5, z + 1.0)),

            // Standard full solid 1x1x1 cube
            _ => Some(Aabb::new(x, y, z, x + 1.0, y + 1.0, z + 1.0)),
        }
    }

    /// Maps any 1.8.9 block state to a renderable [`BlockKind`] for the terrain mesher.
    pub const fn to_visual_kind(self) -> BlockKind {
        match self.block_id() {
            block_id::AIR
            | block_id::TALL_GRASS
            | block_id::DEAD_BUSH
            | block_id::YELLOW_FLOWER
            | block_id::RED_FLOWER
            | block_id::TORCH
            | block_id::SIGN_POST
            | block_id::WALL_SIGN
            | block_id::DOUBLE_PLANT
            | block_id::BARRIER => BlockKind::Air,
            block_id::GRASS => BlockKind::Grass,
            block_id::DIRT | block_id::SOUL_SAND => BlockKind::Dirt,
            block_id::COBBLESTONE | block_id::BEDROCK | block_id::GRAVEL => BlockKind::Cobblestone,
            block_id::PLANKS | block_id::WOODEN_SLAB | block_id::DOUBLE_WOODEN_SLAB => {
                BlockKind::OakPlanks
            }
            block_id::LOG | block_id::LOG2 => BlockKind::OakLog,
            block_id::LEAVES | block_id::LEAVES2 => BlockKind::OakLeaves,
            block_id::SAND | block_id::SANDSTONE => BlockKind::Sand,
            _ => BlockKind::Stone,
        }
    }
}

/// Public Minecraft 1.8.9 numeric block IDs.
pub mod block_id {
    pub const AIR: u16 = 0;
    pub const STONE: u16 = 1;
    pub const GRASS: u16 = 2;
    pub const DIRT: u16 = 3;
    pub const COBBLESTONE: u16 = 4;
    pub const PLANKS: u16 = 5;
    pub const SAPLING: u16 = 6;
    pub const BEDROCK: u16 = 7;
    pub const FLOWING_WATER: u16 = 8;
    pub const WATER: u16 = 9;
    pub const FLOWING_LAVA: u16 = 10;
    pub const LAVA: u16 = 11;
    pub const SAND: u16 = 12;
    pub const GRAVEL: u16 = 13;
    pub const LOG: u16 = 17;
    pub const LEAVES: u16 = 18;
    pub const GLASS: u16 = 20;
    pub const SANDSTONE: u16 = 24;
    pub const COBWEB: u16 = 30;
    pub const TALL_GRASS: u16 = 31;
    pub const DEAD_BUSH: u16 = 32;
    pub const YELLOW_FLOWER: u16 = 37;
    pub const RED_FLOWER: u16 = 38;
    pub const BROWN_MUSHROOM: u16 = 39;
    pub const RED_MUSHROOM: u16 = 40;
    pub const DOUBLE_STONE_SLAB: u16 = 43;
    pub const STONE_SLAB: u16 = 44;
    pub const TORCH: u16 = 50;
    pub const FIRE: u16 = 51;
    pub const CHEST: u16 = 54;
    pub const WHEAT: u16 = 59;
    pub const SIGN_POST: u16 = 63;
    pub const WOODEN_DOOR: u16 = 64;
    pub const LADDER: u16 = 65;
    pub const RAIL: u16 = 66;
    pub const WALL_SIGN: u16 = 68;
    pub const LEVER: u16 = 69;
    pub const STONE_PRESSURE_PLATE: u16 = 70;
    pub const IRON_DOOR: u16 = 71;
    pub const WOODEN_PRESSURE_PLATE: u16 = 72;
    pub const REDSTONE_TORCH_OFF: u16 = 75;
    pub const REDSTONE_TORCH_ON: u16 = 76;
    pub const STONE_BUTTON: u16 = 77;
    pub const SNOW_LAYER: u16 = 78;
    pub const ICE: u16 = 79;
    pub const REEDS: u16 = 83;
    pub const FENCE: u16 = 85;
    pub const SOUL_SAND: u16 = 88;
    pub const STAINED_GLASS: u16 = 95;
    pub const GLASS_PANE: u16 = 102;
    pub const VINE: u16 = 106;
    pub const FENCE_GATE: u16 = 107;
    pub const DOUBLE_WOODEN_SLAB: u16 = 125;
    pub const WOODEN_SLAB: u16 = 126;
    pub const STAINED_GLASS_PANE: u16 = 160;
    pub const LEAVES2: u16 = 161;
    pub const LOG2: u16 = 162;
    pub const SLIME: u16 = 165;
    pub const BARRIER: u16 = 166;
    pub const CARPET: u16 = 171;
    pub const PACKED_ICE: u16 = 174;
    pub const DOUBLE_PLANT: u16 = 175;
}

/// 3D Axis-Aligned Bounding Box in double precision (`f64`, matching 1.8.9 collision math).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

impl Aabb {
    pub const fn new(
        min_x: f64,
        min_y: f64,
        min_z: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
    ) -> Self {
        Self {
            min_x,
            min_y,
            min_z,
            max_x,
            max_y,
            max_z,
        }
    }

    /// Creates a player bounding box (`0.6 x 1.8`) centered horizontally at `(x, z)` with feet at `y`.
    pub fn player_at(x: f64, y: f64, z: f64) -> Self {
        const HALF_WIDTH: f64 = 0.3;
        const HEIGHT: f64 = 1.8;
        Self::new(
            x - HALF_WIDTH,
            y,
            z - HALF_WIDTH,
            x + HALF_WIDTH,
            y + HEIGHT,
            z + HALF_WIDTH,
        )
    }

    pub fn offset(self, dx: f64, dy: f64, dz: f64) -> Self {
        Self::new(
            self.min_x + dx,
            self.min_y + dy,
            self.min_z + dz,
            self.max_x + dx,
            self.max_y + dy,
            self.max_z + dz,
        )
    }

    /// Expands the box symmetrically by `(x, y, z)` on both sides.
    pub fn expand(self, x: f64, y: f64, z: f64) -> Self {
        Self::new(
            self.min_x - x,
            self.min_y - y,
            self.min_z - z,
            self.max_x + x,
            self.max_y + y,
            self.max_z + z,
        )
    }

    /// Extends the box in the direction of motion `(dx, dy, dz)` (sweep volume).
    pub fn add_coord(self, dx: f64, dy: f64, dz: f64) -> Self {
        let mut out = self;
        if dx < 0.0 {
            out.min_x += dx;
        } else if dx > 0.0 {
            out.max_x += dx;
        }
        if dy < 0.0 {
            out.min_y += dy;
        } else if dy > 0.0 {
            out.max_y += dy;
        }
        if dz < 0.0 {
            out.min_z += dz;
        } else if dz > 0.0 {
            out.max_z += dz;
        }
        out
    }

    /// Strict open-interval intersection test matching 1.8.9 `intersectsWith`.
    pub fn intersects(self, other: Self) -> bool {
        self.max_x > other.min_x
            && self.min_x < other.max_x
            && self.max_y > other.min_y
            && self.min_y < other.max_y
            && self.max_z > other.min_z
            && self.min_z < other.max_z
    }

    /// Clips desired movement `dx` of `moving` against `self` along X.
    pub fn calculate_x_offset(self, moving: Self, mut dx: f64) -> f64 {
        if moving.max_y > self.min_y
            && moving.min_y < self.max_y
            && moving.max_z > self.min_z
            && moving.min_z < self.max_z
        {
            if dx > 0.0 && moving.max_x <= self.min_x {
                let clip = self.min_x - moving.max_x;
                if clip < dx {
                    dx = clip;
                }
            } else if dx < 0.0 && moving.min_x >= self.max_x {
                let clip = self.max_x - moving.min_x;
                if clip > dx {
                    dx = clip;
                }
            }
        }
        dx
    }

    /// Clips desired movement `dy` of `moving` against `self` along Y.
    pub fn calculate_y_offset(self, moving: Self, mut dy: f64) -> f64 {
        if moving.max_x > self.min_x
            && moving.min_x < self.max_x
            && moving.max_z > self.min_z
            && moving.min_z < self.max_z
        {
            if dy > 0.0 && moving.max_y <= self.min_y {
                let clip = self.min_y - moving.max_y;
                if clip < dy {
                    dy = clip;
                }
            } else if dy < 0.0 && moving.min_y >= self.max_y {
                let clip = self.max_y - moving.min_y;
                if clip > dy {
                    dy = clip;
                }
            }
        }
        dy
    }

    /// Clips desired movement `dz` of `moving` against `self` along Z.
    pub fn calculate_z_offset(self, moving: Self, mut dz: f64) -> f64 {
        if moving.max_x > self.min_x
            && moving.min_x < self.max_x
            && moving.max_y > self.min_y
            && moving.min_y < self.max_y
        {
            if dz > 0.0 && moving.max_z <= self.min_z {
                let clip = self.min_z - moving.max_z;
                if clip < dz {
                    dz = clip;
                }
            } else if dz < 0.0 && moving.min_z >= self.max_z {
                let clip = self.max_z - moving.min_z;
                if clip > dz {
                    dz = clip;
                }
            }
        }
        dz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aabb_axis_clipping_stops_at_block_boundary() {
        let floor = Aabb::new(0.0, 63.0, 0.0, 1.0, 64.0, 1.0);
        let player = Aabb::player_at(0.5, 64.2, 0.5);
        assert!((floor.calculate_y_offset(player, -0.5) - (-0.2)).abs() < 1e-12);

        let wall = Aabb::new(1.0, 64.0, 0.0, 2.0, 65.0, 1.0);
        assert!((wall.calculate_x_offset(player, 0.5) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn block_properties_match_1_8_9_physics_specials() {
        assert!((BlockState::ICE.slipperiness() - 0.98).abs() < f32::EPSILON);
        assert!((BlockState::STONE.slipperiness() - 0.6).abs() < f32::EPSILON);
        assert!(BlockState::WATER.collision_box(0, 64, 0).is_none());
        assert!(BlockState::LADDER.is_climbable());
        assert!(BlockState::COBWEB.is_cobweb());
        assert_eq!(
            BlockState::STONE_SLAB_BOTTOM.collision_box(0, 64, 0),
            Some(Aabb::new(0.0, 64.0, 0.0, 1.0, 64.5, 1.0))
        );
    }
}
