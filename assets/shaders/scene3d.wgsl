// 3D scenes (M3): axes, Waterfall (3D spectrogram) and Trigram cube.
// Positions are world units seen through the panel camera (g.view_proj).
// Everything drawn here is data or a static axis: no decoration that moves.

struct Params3 {
    // waterfall: cols, rows, head row, unused
    // trigram:   count, filter, filter flow (pick id), side | slot << 8
    // axes:      vertex count, 0, 0, 0
    u: vec4<u32>,
    // waterfall: width, depth, height, scroll fraction of the newest row
    // trigram:   cube size, fade seconds, now, point size (share of height)
    f: vec4<f32>,
};

@group(1) @binding(0) var<storage, read> data: array<vec4<u32>>;
@group(1) @binding(1) var<uniform> pr: Params3;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) pid: u32,
};

fn hidden() -> VOut {
    var out: VOut;
    out.pos = OFFSCREEN;
    out.color = vec3<f32>(0.0);
    out.local = vec2<f32>(0.0);
    out.pid = 0u;
    return out;
}

// --- axes: line list, vertex = (x, y, z as f32 bits, rgba8) ---

@vertex
fn vs_axes(@builtin(vertex_index) vi: u32) -> VOut {
    var out = hidden();
    if (vi >= pr.u.x) { return out; }
    let v = data[vi];
    let p = vec3<f32>(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z));
    out.pos = world_clip(p);
    out.color = unpack4x8unorm(v.w).rgb * unpack4x8unorm(v.w).a;
    return out;
}

// --- waterfall: one line strip per time row (line list), cell = (height
// f32 bits, palette index, pick id of the top flow, 0) ---

fn wf_cell(row: u32, col: u32) -> vec4<u32> {
    return data[row * pr.u.x + col];
}

@vertex
fn vs_waterfall(@builtin(vertex_index) vi: u32, @builtin(instance_index) k: u32) -> VOut {
    var out = hidden();
    let cols = pr.u.x;
    let rows = pr.u.y;
    if (k >= rows || cols < 2u) { return out; }
    let seg = vi / 2u;
    if (seg + 1u >= cols) { return out; }
    let row = (pr.u.z + rows - k) % rows;
    let a = wf_cell(row, seg);
    let b = wf_cell(row, seg + 1u);
    let ha = bitcast<f32>(a.x);
    let hb = bitcast<f32>(b.x);
    // Nothing happened on either end: nothing is drawn.
    if (ha <= 0.0 && hb <= 0.0) { return out; }
    let col = seg + (vi % 2u);
    let c = wf_cell(row, col);
    let h = bitcast<f32>(c.x);
    let x = (f32(col) / f32(cols - 1u) - 0.5) * pr.f.x;
    // Row 0 (newest) at the back, older rows come toward the viewer.
    let t = (f32(k) + pr.f.w) / f32(rows);
    let z = -0.5 * pr.f.y + t * pr.f.y;
    out.pos = world_clip(vec3<f32>(x, h * pr.f.z, z));
    var top = a;
    if (hb > ha) { top = b; }
    let hh = max(ha, hb);
    // Older rows dim toward the front edge (their place on the time axis).
    // Blended with max (rows overlap on screen), so this is the brightness
    // of the line itself.
    out.color = g.palette[top.y].rgb * (0.35 + 0.9 * hh) * (1.0 - 0.6 * t);
    out.pid = top.z;
    return out;
}

// --- trigram cube: point = (a | b << 8 | c << 16 | palette << 24, birth
// f32 bits, pick id, payload class | origin << 8) ---
// Origin: 0 LAN unicast, 1 multicast / broadcast, 2 Internet, 3 unknown.
// Side (split view): 1 = the LAN cube (origins 0, 1), 2 = the Internet cube.

fn tri_visible(p: vec4<u32>) -> bool {
    let cls = p.w & 0xffu;
    let origin = (p.w >> 8u) & 0xffu;
    let side = pr.u.w & 0xffu;
    if (side == 1u && origin > 1u) { return false; }
    if (side == 2u && origin != 2u) { return false; }
    switch pr.u.y {
        case 1u: { return cls == 1u; }                // text
        case 2u: { return cls == 5u; }                // encrypted
        case 3u: { return cls == 3u || cls == 4u; }   // compressed / media
        case 4u: { return p.z == pr.u.z; }            // one flow
        default: { return true; }
    }
}

// Split view: cube slot 1 left, 2 right (SPLIT_X in trigram.rs).
fn tri_offset() -> f32 {
    let slot = (pr.u.w >> 8u) & 0xffu;
    if (slot == 1u) { return -0.68 * pr.f.x; }
    if (slot == 2u) { return 0.68 * pr.f.x; }
    return 0.0;
}

@vertex
fn vs_trigram(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out = hidden();
    if (ii >= pr.u.x) { return out; }
    let p = data[ii];
    let age = pr.f.z - bitcast<f32>(p.y);
    if (age < 0.0 || age >= pr.f.y || !tri_visible(p)) { return out; }
    let abc = vec3<f32>(f32(p.x & 0xffu), f32((p.x >> 8u) & 0xffu), f32((p.x >> 16u) & 0xffu));
    let w = (abc / 255.0 - vec3<f32>(0.5)) * pr.f.x + vec3<f32>(tri_offset(), 0.0, 0.0);
    let corner = quad_corner(vi % 6u) - vec2<f32>(0.5);
    var clip = world_clip(w);
    // Point size: pr.f.w is a share of the panel height (scales with the
    // panel and the display, trigram.rs point_frac). Behind the eye the
    // point is not drawn (no inverted, stretched quad).
    if (clip.w <= 1e-4) { return out; }
    let px = pr.f.w * g.resolution.y;
    clip = vec4<f32>(clip.xy + corner * 2.0 * px / g.resolution * clip.w, clip.zw);
    out.pos = clip;
    out.local = corner * 2.0;
    // Slow fade-out with age (SCENES 2.2).
    let fade = 1.0 - age / pr.f.y;
    out.color = g.palette[(p.x >> 24u) & 0xfu].rgb * 0.32 * fade * fade;
    out.pid = p.z;
    return out;
}

@fragment
fn fs_color(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}

@fragment
fn fs_point(in: VOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.local, in.local);
    return vec4<f32>(in.color * exp(-r2 * 2.5), 1.0);
}

@fragment
fn fs_pick(in: VOut) -> @location(0) u32 {
    if (in.pid == 0u) { discard; }
    return in.pid;
}

// --- primitives of the Planetarium and the Collision detector (M3b) ---
// Built on the CPU every frame from real state. Layout (vec4<u32> units):
// lines (2 per vertex), then triangles (2 per vertex), then discs (2 each).
// pr.u = (line vertices, triangle vertices, discs, 0), pr.f.x = focal
// length of the projection (1 / tan(fov_y / 2)).
// Vertex: (x, y, z as f32 bits, rgba8), (pick id, intensity f32 bits, 0, 0).
// Disc:   (x, y, z as f32 bits, rgba8), (pick id, intensity, radius world,
//          style: 0 = lit sphere, 1 = soft dot, 2 = ring).

fn prim_vertex(base: u32) -> VOut {
    var out = hidden();
    let a = data[base];
    let b = data[base + 1u];
    let p = vec3<f32>(bitcast<f32>(a.x), bitcast<f32>(a.y), bitcast<f32>(a.z));
    let c = unpack4x8unorm(a.w);
    out.pos = world_clip(p);
    out.color = c.rgb * c.a * bitcast<f32>(b.y);
    out.pid = b.x;
    return out;
}

@vertex
fn vs_prim_line(@builtin(vertex_index) vi: u32) -> VOut {
    if (vi >= pr.u.x) { return hidden(); }
    return prim_vertex(vi * 2u);
}

@vertex
fn vs_prim_tri(@builtin(vertex_index) vi: u32) -> VOut {
    if (vi >= pr.u.y) { return hidden(); }
    return prim_vertex((pr.u.x + vi) * 2u);
}

@vertex
fn vs_prim_disc(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out = hidden();
    if (ii >= pr.u.z) { return out; }
    let base = (pr.u.x + pr.u.y + ii) * 2u;
    let a = data[base];
    let b = data[base + 1u];
    let p = vec3<f32>(bitcast<f32>(a.x), bitcast<f32>(a.y), bitcast<f32>(a.z));
    let c = unpack4x8unorm(a.w);
    let corner = quad_corner(vi % 6u) - vec2<f32>(0.5);
    var clip = world_clip(p);
    // World radius projected, at least 1.5 px so a small body stays visible.
    let r_ndc = bitcast<f32>(b.z) * pr.f.x;
    let min_ndc = 3.0 / max(g.resolution.y, 1.0) * clip.w;
    let r = max(r_ndc, min_ndc);
    let aspect = g.resolution.y / max(g.resolution.x, 1.0);
    clip = vec4<f32>(clip.xy + corner * 2.0 * vec2<f32>(r * aspect, r), clip.zw);
    out.pos = clip;
    out.local = corner * 2.0;
    out.color = c.rgb * c.a * bitcast<f32>(b.y);
    out.pid = b.x | (b.w << 30u);
    return out;
}

@fragment
fn fs_disc(in: VOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.local, in.local);
    let style = in.pid >> 30u;
    if (r2 > 1.0) { discard; }
    if (style == 2u) {
        // Thin ring.
        let r = sqrt(r2);
        let k = 1.0 - smoothstep(0.0, 0.12, abs(r - 0.88));
        return vec4<f32>(in.color * k, 1.0);
    }
    if (style == 1u) {
        return vec4<f32>(in.color * exp(-r2 * 3.0), 1.0);
    }
    // Lit sphere: light from the upper left, soft limb.
    let n = vec3<f32>(in.local.x, -in.local.y, sqrt(max(1.0 - r2, 0.0)));
    let l = normalize(vec3<f32>(-0.5, 0.6, 0.65));
    let lit = 0.25 + 0.75 * max(dot(n, l), 0.0);
    let edge = 1.0 - smoothstep(0.85, 1.0, sqrt(r2));
    return vec4<f32>(in.color * lit * edge, 1.0);
}

@fragment
fn fs_disc_pick(in: VOut) -> @location(0) u32 {
    let id = in.pid & 0x3fffffffu;
    if (id == 0u || dot(in.local, in.local) > 1.0) { discard; }
    return id;
}
