// Packet shapes (SPEC 3.2): cubes, spheres, needles, crystals, hexagons,
// rings. One storage buffer, one region (and one draw call) per shape type.

struct Shape {
    p0: vec4<f32>, // pos.xy (px), vel.xy (px/s)
    p1: vec4<f32>, // euler rotation xyz, size (half extent, px)
    p2: vec4<f32>, // angular velocity xyz, age
    p3: vec4<f32>, // life, param (crystal facets), drag, scale mode
    c: vec4<u32>,  // class, kind, flags, pick id
};

const SF_FLASH: u32 = 1u;

@group(1) @binding(0) var<storage, read> shapes: array<Shape>;
@group(1) @binding(1) var<storage, read> mesh: array<vec4<f32>>;

struct SimParams { count: u32, spawn_count: u32, p0: u32, p1: u32 };
@group(2) @binding(0) var<storage, read_write> shapes_rw: array<Shape>;
@group(2) @binding(1) var<storage, read> spawn_slots: array<u32>;
@group(2) @binding(2) var<storage, read> spawn_data: array<Shape>;
@group(2) @binding(3) var<uniform> sp: SimParams;

@compute @workgroup_size(64)
fn cs_scatter(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.spawn_count) { return; }
    shapes_rw[spawn_slots[i]] = spawn_data[i];
}

@compute @workgroup_size(64)
fn cs_update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= sp.count) { return; }
    var s = shapes_rw[i];
    if (s.p2.w >= s.p3.x) { return; }
    let dt = g.dt;
    let damp = exp(-s.p3.z * dt);
    s.p0 = vec4<f32>(s.p0.xy + s.p0.zw * dt, s.p0.zw * damp);
    s.p1 = vec4<f32>(s.p1.xyz + s.p2.xyz * dt, s.p1.w);
    s.p2.w = s.p2.w + dt;
    shapes_rw[i] = s;
}

fn rot_matrix(e: vec3<f32>) -> mat3x3<f32> {
    let cx = cos(e.x); let sx = sin(e.x);
    let cy = cos(e.y); let sy = sin(e.y);
    let cz = cos(e.z); let sz = sin(e.z);
    let rx = mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, cx, sx), vec3<f32>(0.0, -sx, cx));
    let ry = mat3x3<f32>(vec3<f32>(cy, 0.0, -sy), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(sy, 0.0, cy));
    let rz = mat3x3<f32>(vec3<f32>(cz, sz, 0.0), vec3<f32>(-sz, cz, 0.0), vec3<f32>(0.0, 0.0, 1.0));
    return rz * ry * rx;
}

fn life_t(s: Shape) -> f32 {
    return clamp(s.p2.w / max(s.p3.x, 1e-4), 0.0, 1.0);
}

fn scale_of(s: Shape) -> f32 {
    let lt = life_t(s);
    let mode = u32(s.p3.w);
    let size = s.p1.w;
    switch mode {
        case 1u: { return size * pow(1.0 - lt, 0.7); }               // shrink (FIN)
        case 2u: { return size * (0.15 + 2.8 * sqrt(lt)); }          // ring grows
        case 3u: { return size * min(1.0, s.p2.w * 6.0); }           // pop in
        case 4u: { return size * (1.0 - lt) * (1.0 - lt); }          // swallowed
        case 5u: { return size * (2.95 - 2.8 * sqrt(lt)); }          // ring contracts (reply)
        default: { return size; }
    }
}

// Crystal ring vertices (w >= 0) snap to `facets` sides.
fn mesh_pos(idx: u32, facets: f32) -> vec3<f32> {
    let m = mesh[idx];
    var p = m.xyz;
    if (m.w >= 0.0) {
        let n = max(facets, 3.0);
        let a = floor(m.w * n / 12.0) * 6.2831853 / n;
        let r = length(p.xz);
        p = vec3<f32>(cos(a) * r, p.y, sin(a) * r);
    }
    return p;
}

fn intensity(s: Shape) -> f32 {
    let lt = life_t(s);
    var i = pow(1.0 - lt, 1.3) * (1.0 + 2.2 * exp(-s.p2.w * 9.0));
    if ((s.c.z & SF_FLASH) != 0u) {
        i = i * (1.0 + 4.0 * exp(-s.p2.w * 14.0));
    }
    return i;
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) @interpolate(flat) pid: u32,
};

@vertex
fn vs_solid(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out: VOut;
    out.pos = OFFSCREEN;
    out.color = vec3<f32>(0.0);
    out.pid = 0u;
    let s = shapes[ii];
    if (s.p2.w >= s.p3.x) { return out; }

    let r = rot_matrix(s.p1.xyz);
    let base = (vi / 3u) * 3u;
    let a = r * mesh_pos(base, s.p3.y);
    let b = r * mesh_pos(base + 1u, s.p3.y);
    let c = r * mesh_pos(base + 2u, s.p3.y);
    let pr = r * mesh_pos(vi, s.p3.y);
    var n = cross(b - a, c - a);
    let nl = length(n);
    if (nl < 1e-6) { return out; } // degenerate (snapped crystal facet)
    n = n / nl;

    let light = normalize(vec3<f32>(-0.45, -0.7, 0.55));
    let shade = 0.22 + 0.78 * abs(dot(n, light));
    let rim = pow(1.0 - abs(n.z), 2.0) * 0.5;
    let sc = scale_of(s);
    out.pos = to_clip3(s.p0.xy + pr.xy * sc, depth_of(s.c.w) + pr.z * sc);
    out.pid = s.c.w;
    out.color = g.palette[s.c.x].rgb * (shade + rim) * intensity(s) * 0.6;
    return out;
}

@vertex
fn vs_line(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out: VOut;
    out.pos = OFFSCREEN;
    out.color = vec3<f32>(0.0);
    out.pid = 0u;
    let s = shapes[ii];
    if (s.p2.w >= s.p3.x) { return out; }
    let r = rot_matrix(s.p1.xyz);
    let p = r * mesh_pos(vi, s.p3.y);
    let sc = scale_of(s);
    out.pos = to_clip3(s.p0.xy + p.xy * sc, depth_of(s.c.w) + p.z * sc);
    out.pid = s.c.w;
    out.color = g.palette[s.c.x].rgb * intensity(s) * 1.5;
    return out;
}

@fragment
fn fs_shape(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}

@fragment
fn fs_pick(in: VOut) -> @location(0) u32 {
    if (in.pid == 0u) { discard; }
    return in.pid;
}
