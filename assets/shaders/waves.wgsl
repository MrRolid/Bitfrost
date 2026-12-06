// ARP / broadcast: a pale green horizontal wave sweeping the whole panel.

struct Waves {
    count: u32,
    p0: u32,
    p1: u32,
    p2: u32,
    // born time, direction (+1 down, -1 up), amplitude px, phase
    w: array<vec4<f32>, 8>,
};

@group(1) @binding(0) var<uniform> waves: Waves;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_wave(@builtin(vertex_index) vi: u32) -> VOut {
    var out: VOut;
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    out.pos = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

const WAVE_TIME: f32 = 2.6;

@fragment
fn fs_wave(in: VOut) -> @location(0) vec4<f32> {
    let px = in.uv * g.resolution;
    var acc = 0.0;
    for (var i = 0u; i < waves.count; i = i + 1u) {
        let w = waves.w[i];
        let t = (g.time - w.x) / WAVE_TIME;
        if (t < 0.0 || t > 1.0) { continue; }
        var y = t * (g.resolution.y + 80.0) - 40.0;
        if (w.y < 0.0) { y = g.resolution.y - y; }
        let k = 6.2831853 / (g.resolution.x * 0.23);
        let disp = w.z * sin(px.x * k + w.w + g.time * 3.0) * (0.6 + 0.4 * sin(px.x * k * 0.37 + w.w));
        let dy = abs(px.y - (y + disp));
        let fade = pow(1.0 - t, 0.6) * smoothstep(0.0, 0.08, t);
        acc = acc + (exp(-dy / 1.4) * 0.75 + exp(-dy / 26.0) * 0.12) * fade;
    }
    return vec4<f32>(g.palette[7u].rgb * acc, 1.0);
}
