// Shared by all scene / overlay shaders (prepended at load time).

struct Globals {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
    cell: vec2<f32>,
    rows: f32,
    glyph_scale: f32,
    // kana_start, kana_count, digit_start, glyph_ring_mask
    info: vec4<u32>,
    palette: array<vec4<f32>, 16>,
    // Camera of the panel (3D scenes, bullet time).
    view_proj: mat4x4<f32>,
    // x: 1 = 2D scene seen through the camera (bullet time), y: depth
    // spread of flows in px (from the flow identity), z, w: unused
    cam: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

const OFFSCREEN: vec4<f32> = vec4<f32>(-10.0, -10.0, 0.0, 1.0);
const ATLAS_GRID: f32 = 32.0;

fn hash_u32(x: u32) -> u32 {
    var v = x;
    v = v ^ (v >> 16u);
    v = v * 0x7feb352du;
    v = v ^ (v >> 15u);
    v = v * 0x846ca68bu;
    v = v ^ (v >> 16u);
    return v;
}

fn to_clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x / g.resolution.x * 2.0 - 1.0, 1.0 - p.y / g.resolution.y * 2.0, 0.0, 1.0);
}

// A 2D scene point (px) at depth `z`: flat as before, or seen through the
// panel camera while bullet time circles around the frozen moment.
fn to_clip3(p: vec2<f32>, z: f32) -> vec4<f32> {
    if (g.cam.x < 0.5) {
        return to_clip(p);
    }
    let w = vec3<f32>(p.x - g.resolution.x * 0.5, g.resolution.y * 0.5 - p.y, z);
    return g.view_proj * vec4<f32>(w, 1.0);
}

// Depth of a flow's objects from its identity (pick id), SCENES 0.1/4.
fn depth_of(pid: u32) -> f32 {
    if (pid == 0u) { return 0.0; }
    return (f32(hash_u32(pid) & 1023u) / 1023.0 - 0.5) * g.cam.y;
}

fn world_clip(p: vec3<f32>) -> vec4<f32> {
    return g.view_proj * vec4<f32>(p, 1.0);
}

// Corners of two triangles: (0,0) (1,0) (0,1) (0,1) (1,0) (1,1), from bit
// masks. No dynamically indexed local array: drivers place those in
// scratch memory, which is slow on integrated GPUs, and some (Intel HD
// Graphics on DX12) returned garbage corners – long streaks across the
// panel (rc5). Indices of 6 and above give (0,0).
fn quad_corner(i: u32) -> vec2<f32> {
    let k = min(i, 6u);
    return vec2<f32>(f32((0x32u >> k) & 1u), f32((0x2cu >> k) & 1u));
}

// UV inside the atlas for glyph `glyph` and local cell coordinate `local`.
fn atlas_uv(glyph: u32, local: vec2<f32>) -> vec2<f32> {
    let cx = f32(glyph % 32u);
    let cy = f32(glyph / 32u);
    return (vec2<f32>(cx, cy) + local) / ATLAS_GRID;
}

fn sdf_alpha(d: f32) -> f32 {
    let w = clamp(fwidth(d) * 0.75, 0.004, 0.25);
    return smoothstep(0.5 - w, 0.5 + w, d);
}
