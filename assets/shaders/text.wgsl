// Screen-space HUD / overlay quads: SDF glyphs and solid rectangles,
// premultiplied alpha, drawn on top of the tonemapped image.

struct Item {
    rect: vec4<f32>,  // x, y, w, h (px)
    color: vec4<f32>, // linear rgb, alpha
    info: vec4<f32>,  // glyph, mode (0 glyph, 1 solid, 2 rounded solid), mirror / radius, outline
};

@group(1) @binding(0) var<storage, read> items: array<Item>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) info: vec4<f32>,
    // Rounded rectangles: position inside the rectangle (px from its centre)
    // and its half size.
    @location(3) local_px: vec2<f32>,
    @location(4) half: vec2<f32>,
};

@vertex
fn vs_text(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var out: VOut;
    let it = items[ii];
    let corner = quad_corner(vi % 6u);
    out.pos = to_clip(it.rect.xy + corner * it.rect.zw);
    var local = corner;
    if (it.info.z > 0.5) { local.x = 1.0 - local.x; }
    out.uv = atlas_uv(u32(it.info.x), local);
    out.color = it.color;
    out.info = it.info;
    out.half = it.rect.zw * 0.5;
    out.local_px = (corner - vec2<f32>(0.5, 0.5)) * it.rect.zw;
    return out;
}

@fragment
fn fs_text(in: VOut) -> @location(0) vec4<f32> {
    let d = textureSample(atlas, atlas_samp, in.uv).r;
    let w = clamp(fwidth(d) * 0.75, 0.004, 0.25);
    if (in.info.y > 1.5) {
        // Rounded rectangle (label backing): signed distance to the edge,
        // one pixel of antialiasing.
        let r = min(in.info.z, min(in.half.x, in.half.y));
        let q = abs(in.local_px) - (in.half - vec2<f32>(r, r));
        let dist = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
        let a = clamp(0.5 - dist, 0.0, 1.0) * in.color.a;
        return vec4<f32>(in.color.rgb * a, a);
    }
    if (in.info.y > 0.5) {
        return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
    }
    let a = smoothstep(0.5 - w, 0.5 + w, d) * in.color.a;
    // Dark outline keeps HUD text legible over bright rain.
    let o = smoothstep(0.5 - w - 0.16, 0.5 - w - 0.02, d) * in.info.w * in.color.a;
    let rgb = in.color.rgb * a;
    let alpha = max(a, o * 0.85);
    return vec4<f32>(rgb, alpha);
}
