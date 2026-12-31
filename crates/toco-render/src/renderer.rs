//! Native `wgpu` 2D UI renderer supporting DX12 -> Vulkan fallback, SDF shapes, mascot sprites, and `cosmic-text`.

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use thiserror::Error;
use toco_assets::{
    AssetError, BlockTextureArray, DecodedImage, all_mascot_poses, decode_brand_icon,
    decode_mascot, load_block_texture_array,
};
use toco_world::{ChunkSection, mesh_section};
use winit::window::Window;

use crate::camera::FreeCamera;
use crate::primitives::{SpriteId, UiCommand, UiDrawList};
use crate::text_atlas::TextAtlas;
use crate::world_pass::WorldPass;

/// Errors emitted while initializing or presenting a `wgpu` frame.
#[derive(Debug, Error)]
pub enum RenderError {
    #[error("failed to build async bootstrap runtime: {0}")]
    Runtime(#[from] std::io::Error),
    #[error("failed to create wgpu surface: {0}")]
    CreateSurface(#[from] wgpu::CreateSurfaceError),
    #[error("no compatible GPU adapter found (tried DX12 and Vulkan)")]
    NoAdapter,
    #[error("failed to request GPU device: {0}")]
    RequestDevice(#[from] wgpu::RequestDeviceError),
    #[error("failed to decode embedded UI asset: {0}")]
    Asset(#[from] AssetError),
    #[error("surface does not report any supported texture formats")]
    NoSurfaceFormat,
    #[error("surface validation failed while acquiring swapchain frame")]
    SurfaceValidation,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GlobalsUniform {
    viewport_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct RectInstance {
    rect: [f32; 4],
    fill: [f32; 4],
    border_color: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpriteInstance {
    rect: [f32; 4],
    uv: [f32; 4],
    tint: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpriteSource {
    TextAtlas,
    Sprite(SpriteId),
}

enum DrawBatch {
    Rects(std::ops::Range<u32>),
    Sprites {
        source: SpriteSource,
        range: std::ops::Range<u32>,
    },
}

/// GPU-accelerated 2D renderer for the native Toco interface.
pub struct UiRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    rect_pipeline: wgpu::RenderPipeline,
    sprite_pipeline: wgpu::RenderPipeline,
    sprite_textures: HashMap<SpriteId, wgpu::BindGroup>,
    text_atlas: TextAtlas,
    rect_instance_buf: wgpu::Buffer,
    rect_capacity: usize,
    sprite_instance_buf: wgpu::Buffer,
    sprite_capacity: usize,
    world_pass: WorldPass,
}

impl UiRenderer {
    /// Initializes `wgpu` preferring DX12 then Vulkan on Windows (with automatic fallback).
    pub fn new(window: Arc<Window>) -> Result<Self, RenderError> {
        let rt = tokio::runtime::Builder::new_current_thread().build()?;

        let (surface, adapter) = rt.block_on(select_backend_and_adapter(Arc::clone(&window)))?;
        tracing::info!(
            adapter = %adapter.get_info().name,
            backend = ?adapter.get_info().backend,
            "initialized native GPU adapter"
        );

        let (device, queue) = rt.block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("toco-ui-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            default_queue: wgpu::QueueDescriptor {
                label: Some("toco-ui-queue"),
            },
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))?;

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::has_srgb_suffix)
            .or_else(|| caps.formats.first().copied())
            .ok_or(RenderError::NoSurfaceFormat)?;

        let present_mode = pick_present_mode(&caps.present_modes, false);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("toco-ui-shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("toco-globals-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let sprite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("toco-sprite-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("toco-globals-buf"),
            size: std::mem::size_of::<GlobalsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("toco-globals-bg"),
            layout: &globals_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });

        let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("toco-rect-layout"),
            bind_group_layouts: &[Some(&globals_bgl)],
            immediate_size: 0,
        });

        let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("toco-rect-pipeline"),
            layout: Some(&rect_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_rect"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<RectInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_rect"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sprite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("toco-sprite-layout"),
            bind_group_layouts: &[Some(&globals_bgl), Some(&sprite_bgl)],
            immediate_size: 0,
        });

        let sprite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("toco-sprite-pipeline"),
            layout: Some(&sprite_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sprite"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sprite"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("toco-ui-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let mut sprite_textures = HashMap::new();
        let brand_img = decode_brand_icon()?;
        sprite_textures.insert(
            SpriteId::BrandIcon,
            upload_rgba_bind_group(
                &device,
                &queue,
                &sprite_bgl,
                &sampler,
                "brand-icon",
                &brand_img,
            ),
        );
        for pose in all_mascot_poses() {
            let img = decode_mascot(pose)?;
            sprite_textures.insert(
                SpriteId::Mascot(pose),
                upload_rgba_bind_group(&device, &queue, &sprite_bgl, &sampler, "toco-mascot", &img),
            );
        }

        let text_atlas = TextAtlas::new(&device, &sprite_bgl, &sampler);

        let rect_capacity = 256;
        let rect_instance_buf =
            create_instance_buffer::<RectInstance>(&device, "toco-rect-instances", rect_capacity);
        let sprite_capacity = 256;
        let sprite_instance_buf = create_instance_buffer::<SpriteInstance>(
            &device,
            "toco-sprite-instances",
            sprite_capacity,
        );

        let phase1_mesh = mesh_section(&ChunkSection::build_phase1_test_chunk());
        let block_textures = load_block_texture_array(None);
        let world_pass = WorldPass::new(
            &device,
            &queue,
            format,
            config.width,
            config.height,
            &phase1_mesh,
            &block_textures,
        );

        Ok(Self {
            surface,
            device,
            queue,
            config,
            globals_buf,
            globals_bg,
            rect_pipeline,
            sprite_pipeline,
            sprite_textures,
            text_atlas,
            rect_instance_buf,
            rect_capacity,
            sprite_instance_buf,
            sprite_capacity,
            world_pass,
        })
    }

    /// Reconfigures the swapchain and depth buffer safely on window resize, minimize, or monitor change.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.world_pass.resize(&self.device, width, height);
    }

    /// Reloads the GPU `Texture2DArray` block textures (e.g. from verified 1.8.9 `client.jar`).
    pub fn reload_world_textures(&mut self, textures: &BlockTextureArray) {
        self.world_pass
            .reload_textures(&self.device, &self.queue, textures);
    }

    /// Uploads or replaces a single 16x16x16 world chunk section mesh on the GPU.
    pub fn upload_world_section(
        &mut self,
        pos: toco_world::SectionPos,
        mesh: &toco_world::ChunkMesh,
    ) {
        self.world_pass
            .upload_section(&self.device, &self.queue, pos, mesh);
    }

    /// Clears all uploaded world chunk sections from the GPU.
    pub fn clear_world_sections(&mut self) {
        self.world_pass.clear_sections();
    }

    /// Restores the Phase 1 standalone 16x16x16 preview chunk mesh.
    pub fn restore_preview_chunk(&mut self) {
        self.world_pass.clear_sections();
        let preview_chunk = toco_world::ChunkSection::build_phase1_test_chunk();
        let preview_mesh = toco_world::mesh_section(&preview_chunk);
        self.world_pass.upload_section(
            &self.device,
            &self.queue,
            toco_world::SectionPos {
                chunk_x: 0,
                section_y: 0,
                chunk_z: 0,
            },
            &preview_mesh,
        );
    }

    /// Number of visible culled faces across all uploaded chunk sections.
    pub fn world_face_count(&self) -> usize {
        self.world_pass.face_count()
    }

    /// Number of active uploaded 16x16x16 world chunk sections.
    pub fn world_section_count(&self) -> usize {
        self.world_pass.section_count()
    }

    /// Whether the active block texture array was loaded from `client.jar`.
    pub fn world_loaded_from_jar(&self) -> bool {
        self.world_pass.loaded_from_jar()
    }

    /// Updates VSync preference without recreating GPU pipelines.
    pub fn set_vsync(&mut self, vsync: bool) {
        let mode = if vsync {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Renders a [`UiDrawList`] alone (2D UI screens).
    pub fn render(
        &mut self,
        draw_list: &UiDrawList,
        logical_width: f32,
        logical_height: f32,
        scale_factor: f32,
    ) -> Result<(), RenderError> {
        self.render_with_world(draw_list, logical_width, logical_height, scale_factor, None)
    }

    /// Renders an optional 3D world pass followed by the 2D [`UiDrawList`] overlay in painter's order.
    pub fn render_with_world(
        &mut self,
        draw_list: &UiDrawList,
        logical_width: f32,
        logical_height: f32,
        scale_factor: f32,
        world_camera: Option<&FreeCamera>,
    ) -> Result<(), RenderError> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(());
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RenderError::SurfaceValidation);
            }
        };

        let globals = GlobalsUniform {
            viewport_size: [logical_width.max(1.0), logical_height.max(1.0)],
            _pad: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut rects: Vec<RectInstance> = Vec::with_capacity(draw_list.commands.len());
        let mut sprites: Vec<SpriteInstance> = Vec::with_capacity(draw_list.commands.len());
        let mut batches: Vec<DrawBatch> = Vec::new();

        for cmd in &draw_list.commands {
            match cmd {
                UiCommand::RoundedRect {
                    rect,
                    radius,
                    fill,
                    border_width,
                    border_color,
                } => {
                    let idx = rects.len() as u32;
                    rects.push(RectInstance {
                        rect: [rect.x, rect.y, rect.w, rect.h],
                        fill: fill.to_linear_array(),
                        border_color: border_color.to_linear_array(),
                        params: [*radius, *border_width, 0.0, 0.0],
                    });
                    if let Some(DrawBatch::Rects(range)) = batches.last_mut() {
                        range.end = idx + 1;
                    } else {
                        batches.push(DrawBatch::Rects(idx..idx + 1));
                    }
                }
                UiCommand::Sprite {
                    rect,
                    sprite,
                    opacity,
                } => {
                    let idx = sprites.len() as u32;
                    sprites.push(SpriteInstance {
                        rect: [rect.x, rect.y, rect.w, rect.h],
                        uv: [0.0, 0.0, 1.0, 1.0],
                        tint: [1.0, 1.0, 1.0, opacity.clamp(0.0, 1.0)],
                    });
                    let source = SpriteSource::Sprite(*sprite);
                    push_sprite_batch(&mut batches, source, idx);
                }
                UiCommand::Text {
                    rect,
                    text,
                    size,
                    color,
                    role,
                    weight,
                    align,
                } => {
                    if let Some(quad) = self.text_atlas.prepare_text(
                        &self.queue,
                        *rect,
                        text,
                        *size,
                        *color,
                        *role,
                        *weight,
                        *align,
                        scale_factor,
                    ) {
                        let idx = sprites.len() as u32;
                        sprites.push(SpriteInstance {
                            rect: [rect.x, rect.y, quad.logical_w, quad.logical_h],
                            uv: quad.uv,
                            tint: [1.0, 1.0, 1.0, 1.0],
                        });
                        push_sprite_batch(&mut batches, SpriteSource::TextAtlas, idx);
                    }
                }
            }
        }

        if rects.len() > self.rect_capacity {
            self.rect_capacity = rects.len().next_power_of_two();
            self.rect_instance_buf = create_instance_buffer::<RectInstance>(
                &self.device,
                "toco-rect-instances",
                self.rect_capacity,
            );
        }
        if !rects.is_empty() {
            self.queue
                .write_buffer(&self.rect_instance_buf, 0, bytemuck::cast_slice(&rects));
        }

        if sprites.len() > self.sprite_capacity {
            self.sprite_capacity = sprites.len().next_power_of_two();
            self.sprite_instance_buf = create_instance_buffer::<SpriteInstance>(
                &self.device,
                "toco-sprite-instances",
                self.sprite_capacity,
            );
        }
        if !sprites.is_empty() {
            self.queue
                .write_buffer(&self.sprite_instance_buf, 0, bytemuck::cast_slice(&sprites));
        }

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("toco-ui-encoder"),
            });

        let ui_load_op = if let Some(camera) = world_camera {
            let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
            self.world_pass
                .record(&mut encoder, &self.queue, &view, camera, aspect);
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: 0.004,
                g: 0.005,
                b: 0.008,
                a: 1.0,
            })
        };

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("toco-ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: ui_load_op,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });

            for batch in batches {
                match batch {
                    DrawBatch::Rects(range) => {
                        pass.set_pipeline(&self.rect_pipeline);
                        pass.set_bind_group(0, &self.globals_bg, &[]);
                        pass.set_vertex_buffer(0, self.rect_instance_buf.slice(..));
                        pass.draw(0..6, range);
                    }
                    DrawBatch::Sprites { source, range } => {
                        let bg = match source {
                            SpriteSource::TextAtlas => Some(self.text_atlas.bind_group()),
                            SpriteSource::Sprite(id) => self.sprite_textures.get(&id),
                        };
                        if let Some(bg) = bg {
                            pass.set_pipeline(&self.sprite_pipeline);
                            pass.set_bind_group(0, &self.globals_bg, &[]);
                            pass.set_bind_group(1, bg, &[]);
                            pass.set_vertex_buffer(0, self.sprite_instance_buf.slice(..));
                            pass.draw(0..6, range);
                        }
                    }
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }
}

fn push_sprite_batch(batches: &mut Vec<DrawBatch>, source: SpriteSource, idx: u32) {
    if let Some(DrawBatch::Sprites {
        source: last_src,
        range,
    }) = batches.last_mut()
        && *last_src == source
    {
        range.end = idx + 1;
        return;
    }
    batches.push(DrawBatch::Sprites {
        source,
        range: idx..idx + 1,
    });
}

async fn select_backend_and_adapter(
    window: Arc<Window>,
) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), RenderError> {
    // Section 6.3: prefer DX12 on Windows, fall back to Vulkan, then any available backend.
    let candidates: &[wgpu::Backends] = if cfg!(target_os = "windows") {
        &[
            wgpu::Backends::DX12,
            wgpu::Backends::VULKAN,
            wgpu::Backends::all(),
        ]
    } else {
        &[
            wgpu::Backends::VULKAN,
            wgpu::Backends::GL,
            wgpu::Backends::all(),
        ]
    };

    for &backends in candidates {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let Ok(surface) = instance.create_surface(Arc::clone(&window)) else {
            continue;
        };
        if let Ok(adapter) = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
        {
            return Ok((surface, adapter));
        }
    }

    Err(RenderError::NoAdapter)
}

fn pick_present_mode(available: &[wgpu::PresentMode], vsync: bool) -> wgpu::PresentMode {
    if vsync {
        return wgpu::PresentMode::Fifo;
    }
    for preferred in [
        wgpu::PresentMode::Mailbox,
        wgpu::PresentMode::Immediate,
        wgpu::PresentMode::FifoRelaxed,
        wgpu::PresentMode::Fifo,
    ] {
        if available.contains(&preferred) {
            return preferred;
        }
    }
    wgpu::PresentMode::Fifo
}

fn create_instance_buffer<T>(device: &wgpu::Device, label: &str, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (capacity.max(1) * std::mem::size_of::<T>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn upload_rgba_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    label: &str,
    img: &DecodedImage,
) -> wgpu::BindGroup {
    let size = wgpu::Extent3d {
        width: img.width.max(1),
        height: img.height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &img.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(img.width * 4),
            rows_per_image: Some(img.height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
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
    })
}
