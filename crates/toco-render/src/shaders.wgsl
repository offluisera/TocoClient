struct Globals {
    viewport_size: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0)
var<uniform> globals: Globals;

// --- SDF Rounded Rectangle Pipeline ---

struct RectInstance {
    @location(0) rect: vec4<f32>,         // x, y, w, h (logical px)
    @location(1) fill: vec4<f32>,         // linear RGBA
    @location(2) border_color: vec4<f32>, // linear RGBA
    @location(3) params: vec4<f32>,       // radius, border_width, 0, 0
}

struct RectOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) radius: f32,
    @location(5) border_width: f32,
}

@vertex
fn vs_rect(
    @builtin(vertex_index) vid: u32,
    inst: RectInstance,
) -> RectOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let uv = corners[vid];
    let px = inst.rect.xy + uv * inst.rect.zw;
    let ndc = vec2<f32>(
        (px.x / globals.viewport_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.viewport_size.y) * 2.0,
    );

    let half_size = inst.rect.zw * 0.5;
    var out: RectOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_pos = uv * inst.rect.zw - half_size;
    out.half_size = half_size;
    out.fill = inst.fill;
    out.border_color = inst.border_color;
    out.radius = min(inst.params.x, min(half_size.x, half_size.y));
    out.border_width = inst.params.y;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

@fragment
fn fs_rect(in: RectOut) -> @location(0) vec4<f32> {
    let dist = sd_rounded_box(in.local_pos, in.half_size, in.radius);
    let aa = max(fwidth(dist), 0.5);
    let outer_alpha = 1.0 - smoothstep(-aa, aa, dist);
    if outer_alpha <= 0.001 {
        discard;
    }

    var color = in.fill;
    if in.border_width > 0.01 {
        let inner_mask = 1.0 - smoothstep(-aa, aa, dist + in.border_width);
        let border_mix = clamp(1.0 - inner_mask, 0.0, 1.0);
        color = mix(in.fill, in.border_color, border_mix);
    }

    return vec4<f32>(color.rgb, color.a * outer_alpha);
}

// --- Textured Quad Pipeline (Mascot Sprites & Text Atlas) ---

@group(1) @binding(0)
var sprite_tex: texture_2d<f32>;
@group(1) @binding(1)
var sprite_sampler: sampler;

struct SpriteInstance {
    @location(0) rect: vec4<f32>,  // x, y, w, h (logical px)
    @location(1) uv: vec4<f32>,    // u0, v0, u1, v1
    @location(2) tint: vec4<f32>,  // RGBA tint
}

struct SpriteOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
}

@vertex
fn vs_sprite(
    @builtin(vertex_index) vid: u32,
    inst: SpriteInstance,
) -> SpriteOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    let px = inst.rect.xy + c * inst.rect.zw;
    let ndc = vec2<f32>(
        (px.x / globals.viewport_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.viewport_size.y) * 2.0,
    );

    var out: SpriteOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(inst.uv.xy, inst.uv.zw, c);
    out.tint = inst.tint;
    return out;
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
    let sample = textureSample(sprite_tex, sprite_sampler, in.uv);
    return sample * in.tint;
}
