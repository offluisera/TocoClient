//! 3D chunk render pass with `Depth32Float`, `Texture2DArray` mipmaps, and 16-byte `ChunkVertex`.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use toco_assets::BlockTextureArray;
use toco_world::{ChunkMesh, ChunkVertex, SectionPos};

use crate::camera::FreeCamera;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
}

struct GpuSectionMesh {
    vertex_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,
    index_count: u32,
    face_count: usize,
}

/// GPU resources for rendering single or multi-chunk voxel worlds with smooth AO and mipmaps.
pub struct WorldPass {
    pipeline: wgpu::RenderPipeline,
    camera_buf: wgpu::Buffer,
    camera_bg: wgpu::BindGroup,
    texture_bgl: wgpu::BindGroupLayout,
    texture_sampler: wgpu::Sampler,
    texture_bg: wgpu::BindGroup,
    depth_view: wgpu::TextureView,
    sections: HashMap<SectionPos, GpuSectionMesh>,
    total_face_count: usize,
    loaded_from_jar: bool,
}

impl WorldPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        preview_mesh: &ChunkMesh,
        textures: &BlockTextureArray,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("toco-world-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("world_shader.wgsl").into()),
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("toco-world-camera-bgl"),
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

        let texture_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("toco-world-tex-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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

        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("toco-world-camera-buf"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("toco-world-camera-bg"),
            layout: &camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            }],
        });

        // Nearest magnification preserves crisp pixel-art texels; linear mipmap smooths distant terrain with zero tile bleed.
        let texture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("toco-world-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let texture_bg =
            upload_block_texture_array(device, queue, &texture_bgl, &texture_sampler, textures);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("toco-world-pipeline-layout"),
            bind_group_layouts: &[Some(&camera_bgl), Some(&texture_bgl)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("toco-world-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_world"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ChunkVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Uint32,
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_world"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let depth_view = create_depth_view(device, width, height);
        let mut pass = Self {
            pipeline,
            camera_buf,
            camera_bg,
            texture_bgl,
            texture_sampler,
            texture_bg,
            depth_view,
            sections: HashMap::new(),
            total_face_count: 0,
            loaded_from_jar: textures.loaded_from_jar,
        };
        pass.upload_section(
            device,
            queue,
            SectionPos {
                chunk_x: 0,
                section_y: 0,
                chunk_z: 0,
            },
            preview_mesh,
        );
        pass
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        self.depth_view = create_depth_view(device, width, height);
    }

    /// Removes all uploaded chunk section buffers (e.g. when entering or leaving a server).
    pub fn clear_sections(&mut self) {
        self.sections.clear();
        self.total_face_count = 0;
    }

    /// Uploads or replaces one 16x16x16 chunk section mesh on the GPU (empty meshes unload it).
    pub fn upload_section(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pos: SectionPos,
        mesh: &ChunkMesh,
    ) {
        if let Some(prev) = self.sections.remove(&pos) {
            self.total_face_count = self.total_face_count.saturating_sub(prev.face_count);
        }
        if mesh.indices.is_empty() {
            return;
        }
        let (vertex_buf, index_buf, index_count) = upload_chunk_mesh(device, queue, mesh);
        self.total_face_count += mesh.face_count;
        self.sections.insert(
            pos,
            GpuSectionMesh {
                vertex_buf,
                index_buf,
                index_count,
                face_count: mesh.face_count,
            },
        );
    }

    /// Replaces the GPU `Texture2DArray` (for example after `client.jar` finishes downloading).
    pub fn reload_textures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &BlockTextureArray,
    ) {
        self.texture_bg = upload_block_texture_array(
            device,
            queue,
            &self.texture_bgl,
            &self.texture_sampler,
            textures,
        );
        self.loaded_from_jar = textures.loaded_from_jar;
    }

    pub fn face_count(&self) -> usize {
        self.total_face_count
    }

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    pub fn loaded_from_jar(&self) -> bool {
        self.loaded_from_jar
    }

    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        color_view: &wgpu::TextureView,
        camera: &FreeCamera,
        aspect: f32,
    ) {
        let uniform = CameraUniform {
            view_proj: camera.view_projection(aspect).to_cols_array_2d(),
            camera_pos: [camera.position.x, camera.position.y, camera.position.z, 1.0],
        };
        queue.write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&uniform));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("toco-world-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.20,
                        g: 0.40,
                        b: 0.78,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });

        if !self.sections.is_empty() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_bg, &[]);
            pass.set_bind_group(1, &self.texture_bg, &[]);

            const MAX_RENDER_DIST_SQ: f32 = 192.0 * 192.0;
            for (pos, gpu_mesh) in &self.sections {
                if gpu_mesh.index_count == 0 {
                    continue;
                }
                let center_x = (pos.chunk_x * 16 + 8) as f32;
                let center_z = (pos.chunk_z * 16 + 8) as f32;
                let dx = center_x - camera.position.x;
                let dz = center_z - camera.position.z;
                if dx * dx + dz * dz > MAX_RENDER_DIST_SQ {
                    continue;
                }
                pass.set_vertex_buffer(0, gpu_mesh.vertex_buf.slice(..));
                pass.set_index_buffer(gpu_mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..gpu_mesh.index_count, 0, 0..1);
            }
        }
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("toco-world-depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn upload_chunk_mesh(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mesh: &ChunkMesh,
) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    let v_bytes = bytemuck::cast_slice(&mesh.vertices);
    let i_bytes = bytemuck::cast_slice(&mesh.indices);
    let v_size = (v_bytes.len() as u64).max(16);
    let i_size = (i_bytes.len() as u64).max(16);

    let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("toco-chunk-vertices"),
        size: v_size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !v_bytes.is_empty() {
        queue.write_buffer(&vertex_buf, 0, v_bytes);
    }

    let index_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("toco-chunk-indices"),
        size: i_size,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !i_bytes.is_empty() {
        queue.write_buffer(&index_buf, 0, i_bytes);
    }

    (vertex_buf, index_buf, mesh.indices.len() as u32)
}

fn upload_block_texture_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    array: &BlockTextureArray,
) -> wgpu::BindGroup {
    let layer_count = (array.layers.len() as u32).max(1);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("toco-block-texture-array"),
        size: wgpu::Extent3d {
            width: array.tile_size.max(1),
            height: array.tile_size.max(1),
            depth_or_array_layers: layer_count,
        },
        mip_level_count: array.mip_level_count.max(1),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
    });

    for (layer_idx, layer) in array.layers.iter().enumerate() {
        for (mip_idx, mip) in layer.mips.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: mip_idx as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer_idx as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &mip.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.size * 4),
                    rows_per_image: Some(mip.size),
                },
                wgpu::Extent3d {
                    width: mip.size,
                    height: mip.size,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("toco-block-texture-array-bg"),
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
