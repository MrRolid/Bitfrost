// Post-processing: trails (feedback buffer), dual-kawase bloom, composite.

struct Post {
    decay: f32,
    threshold: f32,
    knee: f32,
    bloom: f32,
    exposure: f32,
    scanlines: f32,
    vignette: f32,
    glitch: f32,
    // Identity of the anomaly behind the glitch (band pattern), as f32 bits.
    glitch_seed: f32,
    crt: f32,
    chroma: f32,
    trails_on: f32,
    // Output brightness (kiosk quiet hours; 1 = normal).
    brightness: f32,
    _p0: f32,
    _p1: f32,
    _p2: f32,
    bg: vec4<f32>,
};

@group(0) @binding(0) var<uniform> pp: Post;
@group(0) @binding(1) var samp: sampler;
@group(1) @binding(0) var tex_a: texture_2d<f32>;
@group(1) @binding(1) var tex_b: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> VOut {
    var out: VOut;
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    out.pos = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_trail(in: VOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let cur = textureLoad(tex_a, px, 0);
    if (pp.trails_on < 0.5) { return cur; }
    let prev = textureLoad(tex_b, px, 0);
    return max(cur, prev * pp.decay);
}

fn s(t: texture_2d<f32>, uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(t, samp, uv, 0.0).rgb;
}

fn down4(uv: vec2<f32>) -> vec3<f32> {
    let ts = 1.0 / vec2<f32>(textureDimensions(tex_a));
    var c = s(tex_a, uv) * 4.0;
    c = c + s(tex_a, uv - ts);
    c = c + s(tex_a, uv + ts);
    c = c + s(tex_a, uv + vec2<f32>(ts.x, -ts.y));
    c = c + s(tex_a, uv + vec2<f32>(-ts.x, ts.y));
    return c / 8.0;
}

@fragment
fn fs_down_first(in: VOut) -> @location(0) vec4<f32> {
    let c = down4(in.uv);
    let l = max(c.r, max(c.g, c.b));
    // Soft-knee threshold.
    var soft = clamp(l - pp.threshold + pp.knee, 0.0, 2.0 * pp.knee);
    soft = soft * soft / (4.0 * pp.knee + 1e-4);
    let contrib = max(soft, l - pp.threshold) / max(l, 1e-4);
    return vec4<f32>(c * contrib, 1.0);
}

@fragment
fn fs_down(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(down4(in.uv), 1.0);
}

@fragment
fn fs_up(in: VOut) -> @location(0) vec4<f32> {
    let o = 1.0 / vec2<f32>(textureDimensions(tex_a));
    let uv = in.uv;
    var c = s(tex_a, uv + vec2<f32>(-2.0 * o.x, 0.0));
    c = c + s(tex_a, uv + vec2<f32>(-o.x, o.y)) * 2.0;
    c = c + s(tex_a, uv + vec2<f32>(0.0, 2.0 * o.y));
    c = c + s(tex_a, uv + vec2<f32>(o.x, o.y)) * 2.0;
    c = c + s(tex_a, uv + vec2<f32>(2.0 * o.x, 0.0));
    c = c + s(tex_a, uv + vec2<f32>(o.x, -o.y)) * 2.0;
    c = c + s(tex_a, uv + vec2<f32>(0.0, -2.0 * o.y));
    c = c + s(tex_a, uv + vec2<f32>(-o.x, -o.y)) * 2.0;
    return vec4<f32>(c / 12.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

@fragment
fn fs_composite(in: VOut) -> @location(0) vec4<f32> {
    var uv = in.uv;
    let res = vec2<f32>(textureDimensions(tex_a));

    if (pp.crt > 0.5) {
        let cc = uv * 2.0 - 1.0;
        let warp = cc * (1.0 + 0.045 * dot(cc.yx, cc.yx));
        uv = warp * 0.5 + 0.5;
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
            return vec4<f32>(0.0, 0.0, 0.0, 1.0);
        }
    }

    // Anomaly glitch (a reaction, SCENES 0.1/7): horizontal band
    // displacement. Which bands move comes from the anomaly's identity and
    // the glitch strength as it decays, not from the clock.
    var red = 0.0;
    if (pp.glitch > 0.001) {
        let step = floor(pp.glitch * 12.0);
        let band = floor(uv.y * 38.0 + step * 7.0);
        let h = hash21(vec2<f32>(band, pp.glitch_seed + step));
        if (h < pp.glitch * 0.35) {
            uv.x = uv.x + (hash21(vec2<f32>(band, 3.1)) - 0.5) * 0.06 * pp.glitch;
            red = pp.glitch;
        }
    }

    var hdr: vec3<f32>;
    let ca = pp.chroma * 0.0025 + red * 0.004;
    if (ca > 0.0) {
        let dir = (uv - 0.5) * ca;
        hdr.r = s(tex_a, uv + dir).r + s(tex_b, uv + dir).r * pp.bloom;
        hdr.g = s(tex_a, uv).g + s(tex_b, uv).g * pp.bloom;
        hdr.b = s(tex_a, uv - dir).b + s(tex_b, uv - dir).b * pp.bloom;
    } else {
        hdr = s(tex_a, uv) + s(tex_b, uv) * pp.bloom;
    }
    hdr = hdr + pp.bg.rgb;
    hdr = hdr + vec3<f32>(1.0, 0.08, 0.15) * red * 0.08;

    var col = aces(hdr * pp.exposure);

    // Scanlines (subtle) and vignette.
    let period = max(2.0, res.y / 360.0);
    let sl = 0.5 + 0.5 * cos(in.pos.y * 6.2831853 / period);
    col = col * (1.0 - pp.scanlines * sl);
    let v = uv - 0.5;
    col = col * (1.0 - pp.vignette * dot(v, v) * 1.6);

    // Static dither against banding in dark gradients (fixed per pixel:
    // no moving grain).
    col = col + (hash21(in.pos.xy) - 0.5) / 255.0;
    col = col * pp.brightness;
    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
