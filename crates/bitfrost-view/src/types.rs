//! GPU-side data layouts (must match the WGSL structs).

use bytemuck::{Pod, Zeroable};

pub const MAX_TRAIL: u32 = 48;

pub mod drop_flags {
    pub const TEXT: u32 = 1;
    pub const WHITE_HEAD: u32 = 2;
    pub const ALL: [u32; 2] = [TEXT, WHITE_HEAD];
}

pub mod shape_flags {
    pub const FLASH: u32 = 1;
    pub const ALL: [u32; 1] = [FLASH];
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct DropGpu {
    /// x px, head0 (rows), speed (rows/s), trail (cells)
    pub a: [f32; 4],
    /// age, life, brightness, start row
    pub b: [f32; 4],
    /// glyph offset, len | class << 8 | flags << 16, seed, pick id
    pub c: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ShapeGpu {
    /// pos.xy, vel.xy
    pub p0: [f32; 4],
    /// rotation xyz, size (half extent px)
    pub p1: [f32; 4],
    /// angular velocity xyz, age
    pub p2: [f32; 4],
    /// life, param, drag, scale mode
    pub p3: [f32; 4],
    /// class, kind, flags, pick id
    pub c: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct SparkGpu {
    /// pos.xy, vel.xy
    pub a: [f32; 4],
    /// age, life, size, drag
    pub b: [f32; 4],
    /// class, flags, pick id, 0
    pub c: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct TextItem {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    /// glyph, mode (0 glyph / 1 solid), mirror, outline
    pub info: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GlobalsGpu {
    pub resolution: [f32; 2],
    pub time: f32,
    pub dt: f32,
    pub cell: [f32; 2],
    pub rows: f32,
    pub glyph_scale: f32,
    pub info: [u32; 4],
    pub palette: [[f32; 4]; 16],
    pub view_proj: [[f32; 4]; 4],
    /// x: 2D scene through the camera, y: depth spread px.
    pub cam: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct PostGpu {
    pub decay: f32,
    pub threshold: f32,
    pub knee: f32,
    pub bloom: f32,
    pub exposure: f32,
    pub scanlines: f32,
    pub vignette: f32,
    pub glitch: f32,
    pub glitch_seed: f32,
    pub crt: f32,
    pub chroma: f32,
    pub trails_on: f32,
    /// Output brightness (kiosk quiet hours; 1 = normal).
    pub brightness: f32,
    pub _pad: [f32; 3],
    pub bg: [f32; 4],
}

pub const MAX_WAVES: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct WavesGpu {
    pub count: u32,
    pub pad: [u32; 3],
    /// born, direction, amplitude, phase
    pub w: [[f32; 4]; MAX_WAVES],
}

/// Shape types (SPEC 3.2). Each has its own buffer region and draw call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ShapeKind {
    /// TCP data segment.
    CubeSolid = 0,
    /// TCP SYN.
    CubeWire = 1,
    /// UDP datagram.
    Sphere = 2,
    /// QUIC.
    Needle = 3,
    /// TLS record.
    Crystal = 4,
    /// VPN tunnel.
    Hex = 5,
    /// ICMP.
    Ring = 6,
}

impl ShapeKind {
    pub const COUNT: usize = 7;
    pub const ALL: [ShapeKind; Self::COUNT] = [
        ShapeKind::CubeSolid,
        ShapeKind::CubeWire,
        ShapeKind::Sphere,
        ShapeKind::Needle,
        ShapeKind::Crystal,
        ShapeKind::Hex,
        ShapeKind::Ring,
    ];

    pub fn is_line(self) -> bool {
        matches!(self, ShapeKind::CubeWire | ShapeKind::Hex | ShapeKind::Ring)
    }
}

pub mod scale_mode {
    pub const CONST: f32 = 0.0;
    pub const SHRINK: f32 = 1.0;
    pub const RING: f32 = 2.0;
    pub const POP: f32 = 3.0;
    pub const SWALLOW: f32 = 4.0;
    /// Ring contracting from large to small (ICMP echo reply).
    pub const RING_IN: f32 = 5.0;
    pub const ALL: [f32; 6] = [CONST, SHRINK, RING, POP, SWALLOW, RING_IN];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_wgsl() {
        assert_eq!(std::mem::size_of::<DropGpu>(), 48);
        assert_eq!(std::mem::size_of::<ShapeGpu>(), 80);
        assert_eq!(std::mem::size_of::<SparkGpu>(), 48);
        assert_eq!(std::mem::size_of::<TextItem>(), 48);
        assert_eq!(std::mem::size_of::<GlobalsGpu>(), 48 + 256 + 64 + 16);
        assert_eq!(std::mem::size_of::<PostGpu>(), 80);
        assert_eq!(std::mem::size_of::<WavesGpu>(), 16 + 128);
    }
}
