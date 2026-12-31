//! Cached `cosmic-text` software rasterizer backed by a shelf-packed `wgpu` RGBA8 atlas.

use std::collections::HashMap;

use cosmic_text::{
    Align, Attrs, Buffer, Color as CosmicColor, Family, FontSystem, Metrics, Shaping, SwashCache,
    Weight, Wrap,
};

use crate::primitives::{Color, FontRole, FontWeight, Rect, TextAlign};

const ATLAS_DIM: u32 = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextCacheKey {
    text: String,
    width_px: u32,
    height_px: u32,
    size_tenths: u32,
    role: FontRole,
    weight: FontWeight,
    align: TextAlign,
    rgba: [u8; 4],
}

/// UV rectangle and physical pixel dimensions of a cached rasterized text block.
#[derive(Debug, Clone, Copy)]
pub struct CachedTextQuad {
    pub uv: [f32; 4],
    pub logical_w: f32,
    pub logical_h: f32,
}

/// Shelf-packed GPU text atlas using `cosmic-text` for shaping and HiDPI rasterization.
pub struct TextAtlas {
    font_system: FontSystem,
    swash_cache: SwashCache,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    cache: HashMap<TextCacheKey, CachedTextQuad>,
}

impl TextAtlas {
    pub fn new(
        device: &wgpu::Device,
        bind_group_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("toco-text-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_DIM,
                height: ATLAS_DIM,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("toco-text-atlas-bg"),
            layout: bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });

        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            texture,
            bind_group,
            cursor_x: 1,
            cursor_y: 1,
            row_height: 0,
            cache: HashMap::new(),
        }
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    /// Looks up or rasterizes a text block into the GPU atlas, returning its UV rect.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_text(
        &mut self,
        queue: &wgpu::Queue,
        rect: Rect,
        text: &str,
        size: f32,
        color: Color,
        role: FontRole,
        weight: FontWeight,
        align: TextAlign,
        scale_factor: f32,
    ) -> Option<CachedTextQuad> {
        if text.is_empty() || rect.w < 2.0 || rect.h < 2.0 {
            return None;
        }

        let scale = scale_factor.clamp(1.0, 3.0);
        let width_px = ((rect.w * scale).ceil() as u32).clamp(2, ATLAS_DIM - 4);
        let height_px = ((rect.h * scale).ceil() as u32).clamp(2, ATLAS_DIM - 4);
        let rgba = color.to_rgba8();
        let key = TextCacheKey {
            text: text.to_string(),
            width_px,
            height_px,
            size_tenths: (size * scale * 10.0).round() as u32,
            role,
            weight,
            align,
            rgba,
        };

        if let Some(entry) = self.cache.get(&key).copied() {
            return Some(entry);
        }

        let phys_size = (size * scale).max(9.0);
        let line_height = (phys_size * 1.32).ceil();
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(phys_size, line_height));
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_size(Some(width_px as f32), Some(height_px as f32));

        let family = match role {
            FontRole::Heading | FontRole::Ui => Family::SansSerif,
            FontRole::Mono => Family::Monospace,
        };
        let cosmic_weight = match weight {
            FontWeight::Regular => Weight::NORMAL,
            FontWeight::Medium => Weight::MEDIUM,
            FontWeight::SemiBold => Weight::SEMIBOLD,
        };
        let attrs = Attrs::new().family(family).weight(cosmic_weight);
        let cosmic_align = Some(match align {
            TextAlign::Left => Align::Left,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Right,
        });

        buffer.set_text(text, &attrs, Shaping::Advanced, cosmic_align);
        buffer.shape_until_scroll(&mut self.font_system, false);

        // Compute total laid-out height to vertically center single-line labels cleanly
        let mut layout_lines = 0usize;
        for _ in buffer.layout_runs() {
            layout_lines += 1;
        }
        let total_text_h = (layout_lines as f32 * line_height).min(height_px as f32);
        let y_offset = if layout_lines <= 1 {
            ((height_px as f32 - total_text_h) * 0.5).max(0.0).floor() as i32
        } else {
            0
        };

        let mut pixels = vec![0u8; (width_px * height_px * 4) as usize];
        let text_color = CosmicColor::rgba(rgba[0], rgba[1], rgba[2], rgba[3]);
        buffer.draw(
            &mut self.font_system,
            &mut self.swash_cache,
            text_color,
            |x, y, w, h, glyph_color| {
                let a = glyph_color.a();
                if a == 0 {
                    return;
                }
                let py_base = y + y_offset;
                for dy in 0..h as i32 {
                    let py = py_base + dy;
                    if py < 0 || py >= height_px as i32 {
                        continue;
                    }
                    for dx in 0..w as i32 {
                        let px = x + dx;
                        if px < 0 || px >= width_px as i32 {
                            continue;
                        }
                        let idx = ((py as u32 * width_px + px as u32) * 4) as usize;
                        // Premultiplied-friendly max alpha blend for clean anti-aliased edges
                        if a >= pixels[idx + 3] {
                            pixels[idx] = glyph_color.r();
                            pixels[idx + 1] = glyph_color.g();
                            pixels[idx + 2] = glyph_color.b();
                            pixels[idx + 3] = a;
                        }
                    }
                }
            },
        );

        let (ax, ay) = self.allocate(width_px, height_px)?;

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: ax, y: ay, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width_px * 4),
                rows_per_image: Some(height_px),
            },
            wgpu::Extent3d {
                width: width_px,
                height: height_px,
                depth_or_array_layers: 1,
            },
        );

        let inv = 1.0 / ATLAS_DIM as f32;
        let quad = CachedTextQuad {
            uv: [
                ax as f32 * inv,
                ay as f32 * inv,
                (ax + width_px) as f32 * inv,
                (ay + height_px) as f32 * inv,
            ],
            logical_w: width_px as f32 / scale,
            logical_h: height_px as f32 / scale,
        };
        self.cache.insert(key, quad);
        Some(quad)
    }

    fn allocate(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let pad = 2;
        if w + pad * 2 > ATLAS_DIM || h + pad * 2 > ATLAS_DIM {
            return None;
        }
        if self.cursor_x + w + pad > ATLAS_DIM {
            self.cursor_x = 1;
            self.cursor_y += self.row_height + pad;
            self.row_height = 0;
        }
        if self.cursor_y + h + pad > ATLAS_DIM {
            // Reset shelf when full
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.row_height = 0;
            self.cache.clear();
        }
        let pos = (self.cursor_x, self.cursor_y);
        self.cursor_x += w + pad;
        self.row_height = self.row_height.max(h);
        Some(pos)
    }
}
