// Rain: one instance per falling drop, MAX_TRAIL glyph quads per instance.

struct Drop {
    // x px, head0 (rows), speed (rows/s), trail (cells)
    a: vec4<f32>,
    // age s, life s, brightness, start row
    b: vec4<f32>,
    // glyph offset, len | class << 8 | flags << 16, flow hash, pick id
    c: vec4<u32>,
};

const MAX_TRAIL: u32 = 48u;
const F_TEXT: u32 = 1u;
const F_WHITE_HEAD: u32 = 2u;

@group(1) @binding(0) var<storage, read> drops: array<Drop>;
@group(1) @binding(1) var<storage, read> glyphs: array<u32>;

struct SimParams { count: u32, spawn_count: u32, p0: u32, p1: u32 };
@group(2) @binding(0) var<storage, read_write> drops_rw: array<Drop>;
@group(2) @binding(1) var<storage, read> spawn_slots: array<u32>;
@group(2) @binding(2) var<storage, read> spawn_data: array<Drop>;
@group(2) @binding(3) var<uniform> sp: SimParams;

@compute @workgroup_size(64)
fn cs_scatter(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.spawn_count) { return; }
    drops_rw[spawn_slots[i]] = spawn_data[i];
}

@compute @workgroup_size(64)
fn cs_update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.count) { return; }
    let b = drops_rw[i].b;
    if (b.x < b.y) {
        drops_rw[i].b.x = b.x + g.dt;
    }
}

fn glyph_at(idx: u32) -> u32 {
    let i = idx & g.info.w;
    let word = glyphs[i >> 1u];
    return (word >> ((i & 1u) * 16u)) & 0xffffu;
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) @interpolate(flat) pid: u32,
};

@vertex
fn vs_rain(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out: VOut;
    out.pos = OFFSCREEN;
    out.uv = vec2<f32>(0.0);
    out.color = vec3<f32>(0.0);
    out.pid = 0u;

    let d = drops[ii];
    let age = d.b.x;
    let life = d.b.y;
    if (life <= 0.0 || age >= life) { return out; }

    let k = vi / 6u;
    let corner = quad_corner(vi % 6u);
    let trail = d.a.w;
    if (f32(k) > trail) { return out; }

    let head = d.a.y + d.a.z * age;
    let row = floor(head) - f32(k);
    let start = d.b.w;
    if (row < start || row < 0.0 || row >= g.rows) { return out; }

    let len = max(d.c.y & 0xffu, 1u);
    let cls = (d.c.y >> 8u) & 0xffu;
    let fl = d.c.y >> 16u;
    let seq = u32(row - start) % len;
    // The glyphs are the packet's bytes; they change only with a new packet
    // (a new drop), never on their own (SCENES 0.1/4).
    let glyph = glyph_at(d.c.x + seq);

    // Brightness falls off along the trail; continuous so it glides.
    let dist = head - row;
    let t = clamp((dist - 1.0) / max(trail, 1.0), 0.0, 1.0);
    var inten = pow(1.0 - t, 1.6) * d.b.z;
    var col = g.palette[cls].rgb;
    if (k == 0u) {
        if ((fl & F_WHITE_HEAD) != 0u) {
            col = vec3<f32>(1.0, 1.0, 1.0);
        } else {
            col = mix(col, vec3<f32>(1.0), 0.55);
        }
        inten = d.b.z * 1.75;
    } else if (k == 1u) {
        inten = inten * 1.35;
    }
    // Soft fade-in of the very first frames of a drop.
    inten = inten * clamp(age * 12.0, 0.0, 1.0);

    let s = g.cell.y * g.glyph_scale;
    let center = vec2<f32>(d.a.x, (row + 0.5) * g.cell.y);
    let p = center + (corner - vec2<f32>(0.5)) * s;
    out.pos = to_clip3(p, depth_of(d.c.w));
    out.pid = d.c.w;

    var local = corner;
    let is_kana = glyph >= g.info.x && glyph < g.info.x + g.info.y;
    if (is_kana && (fl & F_TEXT) == 0u) {
        local.x = 1.0 - local.x; // mirrored katakana
    }
    out.uv = atlas_uv(glyph, local);
    out.color = col * inten;
    return out;
}

@fragment
fn fs_rain(in: VOut) -> @location(0) vec4<f32> {
    let d = textureSample(atlas, atlas_samp, in.uv).r;
    let a = sdf_alpha(d);
    let halo = smoothstep(0.25, 0.5, d) * 0.1;
    return vec4<f32>(in.color * (a + halo), 1.0);
}

// Picking (info card): the flow's pick id where the drop is drawn.
@fragment
fn fs_pick(in: VOut) -> @location(0) u32 {
    if (in.pid == 0u) { discard; }
    return in.pid;
}
