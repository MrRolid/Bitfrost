// Sparks: tiny glowing particles (FIN disintegration, RST flash).

struct Spark {
    a: vec4<f32>, // pos.xy, vel.xy
    b: vec4<f32>, // age, life, size px, drag
    c: vec4<u32>, // class, flags, pick id, 0
};

@group(1) @binding(0) var<storage, read> sparks: array<Spark>;

struct SimParams { count: u32, spawn_count: u32, p0: u32, p1: u32 };
@group(2) @binding(0) var<storage, read_write> sparks_rw: array<Spark>;
@group(2) @binding(1) var<storage, read> spawn_slots: array<u32>;
@group(2) @binding(2) var<storage, read> spawn_data: array<Spark>;
@group(2) @binding(3) var<uniform> sp: SimParams;

@compute @workgroup_size(64)
fn cs_scatter(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.spawn_count) { return; }
    sparks_rw[spawn_slots[i]] = spawn_data[i];
}

@compute @workgroup_size(64)
fn cs_update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.count) { return; }
    var s = sparks_rw[i];
    if (s.b.x >= s.b.y) { return; }
    let dt = g.dt;
    let damp = exp(-s.b.w * dt);
    s.a = vec4<f32>(s.a.xy + s.a.zw * dt, s.a.zw * damp + vec2<f32>(0.0, 30.0) * dt);
    s.b.x = s.b.x + dt;
    sparks_rw[i] = s;
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) @interpolate(flat) pid: u32,
    // Half-length of the swept segment in units of the spark size.
    @location(3) @interpolate(flat) half: f32,
};

@vertex
fn vs_spark(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out: VOut;
    out.pos = OFFSCREEN;
    out.local = vec2<f32>(0.0);
    out.color = vec3<f32>(0.0);
    out.pid = 0u;
    out.half = 0.0;
    let s = sparks[ii];
    if (s.b.x >= s.b.y) { return out; }
    let lt = s.b.x / s.b.y;
    let corner = quad_corner(vi % 6u) - vec2<f32>(0.5);
    let size = s.b.z * (1.0 - 0.5 * lt);
    // Swept streak: the quad covers the path since the last frame, so a
    // fast spark draws one continuous line with trails on, not copies.
    let step = s.a.zw * g.dt;
    let slen = length(step);
    var ax = vec2<f32>(1.0, 0.0);
    if (slen > 1e-4) { ax = step / slen; }
    let ay = vec2<f32>(-ax.y, ax.x);
    let half = 0.5 * slen / max(size, 1e-3);
    let centre = s.a.xy - step * 0.5;
    let lx = corner.x * 2.0 * (1.0 + half);
    let ly = corner.y * 2.0;
    out.pos = to_clip3(centre + (ax * lx + ay * ly) * size, depth_of(s.c.z));
    out.pid = s.c.z;
    out.local = vec2<f32>(lx, ly);
    out.half = half;
    out.color = g.palette[s.c.x].rgb * (1.0 - lt) * (1.0 - lt) * 2.2;
    return out;
}

@fragment
fn fs_spark(in: VOut) -> @location(0) vec4<f32> {
    // Distance to the swept segment (a point when the spark stands still).
    let d = vec2<f32>(max(abs(in.local.x) - in.half, 0.0), in.local.y);
    let r2 = dot(d, d);
    let a = exp(-r2 * 5.0);
    return vec4<f32>(in.color * a, 1.0);
}

@fragment
fn fs_pick(in: VOut) -> @location(0) u32 {
    let d = vec2<f32>(max(abs(in.local.x) - in.half, 0.0), in.local.y);
    if (in.pid == 0u || dot(d, d) > 0.6) { discard; }
    return in.pid;
}
