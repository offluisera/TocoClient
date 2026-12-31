struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;
@group(1) @binding(1)
var block_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) packed: u32,
}

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) light: f32,
    @location(3) tint: vec3<f32>,
    @location(4) dist: f32,
}

@vertex
fn vs_world(in: VertexIn) -> VertexOut {
    let layer = in.packed & 0x3FFu;
    let uv_corner = (in.packed >> 10u) & 0x3u;
    let light = f32((in.packed >> 15u) & 0xFFu) / 255.0;
    let tint_id = (in.packed >> 23u) & 0xFu;

    var uvs = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(1.0, 0.0),
    );

    var tint = vec3<f32>(1.0, 1.0, 1.0);
    if tint_id == 1u {
        // Plains grass tint (linearized)
        tint = vec3<f32>(0.24, 0.56, 0.16);
    } else if tint_id == 2u {
        // Oak foliage tint (linearized)
        tint = vec3<f32>(0.15, 0.44, 0.10);
    }

    var out: VertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.uv = uvs[uv_corner];
    out.layer = layer;
    out.light = light;
    out.tint = tint;
    out.dist = length(in.position - camera.camera_pos.xyz);
    return out;
}

@fragment
fn fs_world(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(block_textures, block_sampler, in.uv, i32(in.layer));
    if texel.a < 0.5 {
        discard;
    }

    let lit = texel.rgb * in.tint * in.light;
    let sky = vec3<f32>(0.20, 0.40, 0.78);
    let fog = clamp((in.dist - 36.0) / 56.0, 0.0, 1.0);
    let final_rgb = mix(lit, sky, fog * 0.65);
    return vec4<f32>(final_rgb, 1.0);
}
