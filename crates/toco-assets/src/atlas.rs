//! Bleeding-free block texture array with per-layer mipmap generation.
//!
//! Uses a `Texture2DArray` layout (one layer per block face texture) so GPU mipmap filtering
//! can never bleed colors across neighboring block tiles.
//! Loads official 1.8.9 textures via [`SafeJarReader`] when `client.jar` is present on disk,
//! and falls back to original procedural textures when offline or during unit tests.

use std::path::Path;

use image::imageops::FilterType;

use crate::jar::SafeJarReader;

/// Base square resolution for the Phase 1 block texture array (`16x16`).
pub const DEFAULT_TILE_SIZE: u32 = 16;

/// Ordered list of block face texture names matching `toco_world::BlockFaceTexture` indices `0..10`.
pub const BLOCK_TEXTURE_PATHS: [&str; 10] = [
    "assets/minecraft/textures/blocks/stone.png",
    "assets/minecraft/textures/blocks/grass_top.png",
    "assets/minecraft/textures/blocks/grass_side.png",
    "assets/minecraft/textures/blocks/dirt.png",
    "assets/minecraft/textures/blocks/cobblestone.png",
    "assets/minecraft/textures/blocks/planks_oak.png",
    "assets/minecraft/textures/blocks/log_oak.png",
    "assets/minecraft/textures/blocks/log_oak_top.png",
    "assets/minecraft/textures/blocks/leaves_oak.png",
    "assets/minecraft/textures/blocks/sand.png",
];

/// Single mipmap level RGBA8 bitmap for one texture layer.
#[derive(Debug, Clone)]
pub struct MipLevel {
    pub size: u32,
    pub rgba: Vec<u8>,
}

/// Complete mipmap chain for one `Texture2DArray` layer.
#[derive(Debug, Clone)]
pub struct TextureLayer {
    pub mips: Vec<MipLevel>,
}

/// Ready-to-upload `Texture2DArray` containing all block face layers and their mipmap chains.
#[derive(Debug, Clone)]
pub struct BlockTextureArray {
    pub tile_size: u32,
    pub mip_level_count: u32,
    pub layers: Vec<TextureLayer>,
    pub loaded_from_jar: bool,
}

/// Builds the block texture array from `client.jar` when available, falling back to original procedural tiles.
pub fn load_block_texture_array(client_jar_path: Option<&Path>) -> BlockTextureArray {
    let tile_size = DEFAULT_TILE_SIZE;
    let mut jar = client_jar_path.and_then(|p| SafeJarReader::open(p).ok());
    let mut loaded_any = false;
    let mut layers = Vec::with_capacity(BLOCK_TEXTURE_PATHS.len());

    for (idx, path) in BLOCK_TEXTURE_PATHS.iter().enumerate() {
        let base_rgba = jar
            .as_mut()
            .and_then(|reader| reader.read_asset(path).ok())
            .and_then(|bytes| decode_square_tile(&bytes, tile_size))
            .inspect(|_| {
                loaded_any = true;
            })
            .unwrap_or_else(|| generate_procedural_tile(idx, tile_size));

        layers.push(TextureLayer {
            mips: generate_mip_chain(tile_size, base_rgba),
        });
    }

    let mip_level_count = layers.first().map(|l| l.mips.len() as u32).unwrap_or(1);
    BlockTextureArray {
        tile_size,
        mip_level_count,
        layers,
        loaded_from_jar: loaded_any,
    }
}

fn decode_square_tile(bytes: &[u8], target_size: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // Crop top square frame for animated vertical texture strips (h > w)
    let side = w.min(h);
    let cropped = image::imageops::crop_imm(&img, 0, 0, side, side).to_image();
    let resized = if side == target_size {
        cropped
    } else {
        image::imageops::resize(&cropped, target_size, target_size, FilterType::Nearest)
    };
    Some(resized.into_raw())
}

/// Generates an alpha-weighted box-filtered mipmap chain strictly within a single layer (zero tile bleed).
pub fn generate_mip_chain(base_size: u32, base_rgba: Vec<u8>) -> Vec<MipLevel> {
    let mut mips = vec![MipLevel {
        size: base_size,
        rgba: base_rgba,
    }];

    let mut cur_size = base_size;
    while cur_size > 1 {
        let next_size = (cur_size / 2).max(1);
        let prev = &mips[mips.len() - 1].rgba;
        let mut next = vec![0u8; (next_size * next_size * 4) as usize];

        for y in 0..next_size {
            for x in 0..next_size {
                let mut r_acc = 0u32;
                let mut g_acc = 0u32;
                let mut b_acc = 0u32;
                let mut a_acc = 0u32;
                let mut weight = 0u32;

                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(cur_size - 1);
                        let sy = (y * 2 + dy).min(cur_size - 1);
                        let idx = ((sy * cur_size + sx) * 4) as usize;
                        let a = u32::from(prev[idx + 3]);
                        a_acc += a;
                        if a > 0 {
                            r_acc += u32::from(prev[idx]) * a;
                            g_acc += u32::from(prev[idx + 1]) * a;
                            b_acc += u32::from(prev[idx + 2]) * a;
                            weight += a;
                        }
                    }
                }

                let dst = ((y * next_size + x) * 4) as usize;
                let out_a = (a_acc / 4) as u8;
                if let (Some(r), Some(g), Some(b)) = (
                    r_acc.checked_div(weight),
                    g_acc.checked_div(weight),
                    b_acc.checked_div(weight),
                ) {
                    next[dst] = r as u8;
                    next[dst + 1] = g as u8;
                    next[dst + 2] = b as u8;
                    next[dst + 3] = out_a;
                } else {
                    next[dst + 3] = 0;
                }
            }
        }

        mips.push(MipLevel {
            size: next_size,
            rgba: next,
        });
        cur_size = next_size;
    }

    mips
}

/// Generates clean original procedural pixel-art tiles for tests and pre-download 3D preview.
fn generate_procedural_tile(layer_idx: usize, size: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let hash = pixel_noise(x, y, layer_idx as u32);
            let jitter = (hash % 19) as i16 - 9;
            let [r, g, b, a] = match layer_idx {
                // 0: Stone
                0 => shade([136, 139, 144], jitter),
                // 1: Grass top (grayscale-friendly base tinted by biome shader)
                1 => shade([188, 194, 184], jitter),
                // 2: Grass side (lush green top edge over dirt)
                2 => {
                    let overhang = 3 + (pixel_noise(x, 0, 99) % 3);
                    if y < overhang {
                        shade([104, 168, 72], jitter)
                    } else {
                        shade([134, 96, 67], jitter)
                    }
                }
                // 3: Dirt
                3 => shade([134, 96, 67], jitter),
                // 4: Cobblestone (blocky mortar grid)
                4 => {
                    let mortar = y.is_multiple_of(4) || (x + (y / 4) * 3).is_multiple_of(5);
                    if mortar {
                        shade([86, 89, 94], jitter / 2)
                    } else {
                        shade([140, 143, 148], jitter)
                    }
                }
                // 5: Oak planks (horizontal boards)
                5 => {
                    let seam = y.is_multiple_of(4) || (x == ((y / 4) * 7) % size);
                    if seam {
                        shade([124, 95, 58], jitter / 2)
                    } else {
                        shade([172, 138, 88], jitter)
                    }
                }
                // 6: Oak log side (vertical bark striations)
                6 => {
                    let ridge = if (x + (hash % 2)).is_multiple_of(3) {
                        -16
                    } else {
                        6
                    };
                    shade([106, 82, 54], jitter + ridge)
                }
                // 7: Oak log top (concentric wood rings)
                7 => {
                    let dx = x as i32 - (size as i32 / 2);
                    let dy = y as i32 - (size as i32 / 2);
                    let dist = dx.abs().max(dy.abs());
                    if dist >= (size as i32 / 2) - 1 {
                        shade([96, 74, 48], jitter / 2)
                    } else if dist % 2 == 0 {
                        shade([168, 136, 92], jitter / 2)
                    } else {
                        shade([144, 114, 74], jitter / 2)
                    }
                }
                // 8: Oak leaves (grayscale base tinted by foliage biome, crisp cutout holes)
                8 => {
                    if hash.is_multiple_of(7) {
                        [0, 0, 0, 0]
                    } else {
                        shade([176, 186, 170], jitter)
                    }
                }
                // 9: Sand
                _ => shade([219, 206, 156], jitter),
            };
            let dst = ((y * size + x) * 4) as usize;
            rgba[dst] = r;
            rgba[dst + 1] = g;
            rgba[dst + 2] = b;
            rgba[dst + 3] = a;
        }
    }
    rgba
}

fn shade(base: [u8; 3], delta: i16) -> [u8; 4] {
    [
        (i16::from(base[0]) + delta).clamp(0, 255) as u8,
        (i16::from(base[1]) + delta).clamp(0, 255) as u8,
        (i16::from(base[2]) + delta).clamp(0, 255) as u8,
        255,
    ]
}

fn pixel_noise(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_procedural_mipmapped_layers_with_exact_dimensions() {
        let array = load_block_texture_array(None);
        assert!(!array.loaded_from_jar);
        assert_eq!(array.tile_size, 16);
        assert_eq!(array.layers.len(), BLOCK_TEXTURE_PATHS.len());
        // 16 -> 8 -> 4 -> 2 -> 1 = 5 mip levels
        assert_eq!(array.mip_level_count, 5);
        for layer in &array.layers {
            assert_eq!(layer.mips.len(), 5);
            assert_eq!(layer.mips[0].size, 16);
            assert_eq!(layer.mips[0].rgba.len(), 16 * 16 * 4);
            assert_eq!(layer.mips[4].size, 1);
            assert_eq!(layer.mips[4].rgba.len(), 4);
        }
    }
}
