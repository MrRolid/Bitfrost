//! CPU-built 3D primitives (lines, triangles, discs) for the scenes whose
//! objects change every frame (Planetarium, Collision detector). The scene
//! rebuilds the list from its real state each frame and uploads it into one
//! fixed-size storage buffer (no allocation that depends on the window), so
//! the picture is a pure function of the state: the same input gives the
//! same pixels.

use glam::Vec3;

use crate::gpu::{self, GpuCtx, TrackedBuffer};
use crate::renderer::{Draw3d, GpuShared};

/// Disc styles (see `fs_disc` in scene3d.wgsl).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Style {
    /// Lit sphere.
    Sphere = 0,
    /// Soft glowing dot.
    Dot = 1,
    /// Thin ring.
    Ring = 2,
}

pub fn pack_rgba(c: [f32; 4]) -> u32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | b(c[3]) << 24
}

/// One frame's primitives.
#[derive(Default)]
pub struct Prims {
    lines: Vec<[u32; 8]>,
    tris: Vec<[u32; 8]>,
    discs: Vec<[u32; 8]>,
    cap: usize,
    /// Primitives that did not fit this frame (should stay 0: the scenes
    /// budget themselves).
    pub overflow: usize,
}

fn vtx(p: Vec3, rgb: [f32; 3], intensity: f32, pid: u32) -> [u32; 8] {
    [
        p.x.to_bits(),
        p.y.to_bits(),
        p.z.to_bits(),
        pack_rgba([rgb[0], rgb[1], rgb[2], 1.0]),
        pid,
        intensity.max(0.0).to_bits(),
        0,
        0,
    ]
}

impl Prims {
    /// `cap`: records (2 × vec4 each) the GPU buffer holds.
    pub fn new(cap: usize) -> Prims {
        Prims {
            cap,
            ..Default::default()
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.tris.clear();
        self.discs.clear();
        self.overflow = 0;
    }

    fn room(&mut self, n: usize) -> bool {
        let ok = self.lines.len() + self.tris.len() + self.discs.len() + n <= self.cap;
        if !ok {
            self.overflow += n;
        }
        ok
    }

    pub fn len(&self) -> usize {
        self.lines.len() + self.tris.len() + self.discs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn line(&mut self, a: Vec3, b: Vec3, rgb: [f32; 3], intensity: f32, pid: u32) {
        if intensity <= 0.0 || !self.room(2) {
            return;
        }
        self.lines.push(vtx(a, rgb, intensity, pid));
        self.lines.push(vtx(b, rgb, intensity, pid));
    }

    /// Line with a different intensity at each end (fading tails).
    /// Start of a swept streak from `prev` to `pos`, never longer than
    /// `max` world units (rc5: a position jump – a new layout, a resized
    /// panel, an invalid previous position – must not become a line across
    /// the panel). An invalid `prev` gives no streak (start = `pos`).
    pub fn streak_start(prev: Vec3, pos: Vec3, max: f32) -> Vec3 {
        if !prev.is_finite() || !pos.is_finite() {
            return pos;
        }
        let d = prev.distance(pos);
        if d > max && d > 0.0 {
            pos + (prev - pos) * (max / d)
        } else {
            prev
        }
    }

    pub fn line2(&mut self, a: Vec3, ia: f32, b: Vec3, ib: f32, rgb: [f32; 3], pid: u32) {
        if (ia <= 0.0 && ib <= 0.0) || !self.room(2) {
            return;
        }
        self.lines.push(vtx(a, rgb, ia, pid));
        self.lines.push(vtx(b, rgb, ib, pid));
    }

    /// Circle in the plane spanned by `u` and `v` (unit vectors).
    #[allow(clippy::too_many_arguments)]
    pub fn circle(
        &mut self,
        c: Vec3,
        r: f32,
        u: Vec3,
        v: Vec3,
        segments: u32,
        dashed: bool,
        rgb: [f32; 3],
        intensity: f32,
        pid: u32,
    ) {
        let n = segments.max(3);
        for i in 0..n {
            if dashed && i % 2 == 1 {
                continue;
            }
            let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
            let p0 = c + (u * a0.cos() + v * a0.sin()) * r;
            let p1 = c + (u * a1.cos() + v * a1.sin()) * r;
            self.line(p0, p1, rgb, intensity, pid);
        }
    }

    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, rgb: [f32; 3], intensity: f32, pid: u32) {
        if intensity <= 0.0 || !self.room(3) {
            return;
        }
        for p in [a, b, c] {
            self.tris.push(vtx(p, rgb, intensity, pid));
        }
    }

    pub fn quad(&mut self, q: [Vec3; 4], rgb: [f32; 3], intensity: f32, pid: u32) {
        self.tri(q[0], q[1], q[2], rgb, intensity, pid);
        self.tri(q[0], q[2], q[3], rgb, intensity, pid);
    }

    pub fn disc(
        &mut self,
        p: Vec3,
        radius: f32,
        rgb: [f32; 3],
        intensity: f32,
        pid: u32,
        style: Style,
    ) {
        if intensity <= 0.0 || !self.room(1) {
            return;
        }
        let mut d = vtx(p, rgb, intensity, pid);
        d[6] = radius.max(0.0).to_bits();
        d[7] = style as u32;
        self.discs.push(d);
    }
}

/// GPU side of [`Prims`]: one storage buffer of fixed size + params.
pub struct PrimGpu {
    buf: TrackedBuffer,
    params: TrackedBuffer,
    bg: wgpu::BindGroup,
    counts: [u32; 3],
}

impl PrimGpu {
    pub fn new(ctx: &GpuCtx, shared: &GpuShared, label: &str, cap: usize) -> PrimGpu {
        let d = &ctx.device;
        let buf = gpu::storage_buffer(d, &format!("{label} prims"), (cap * 32).max(32) as u64);
        let params = gpu::uniform_buffer(d, &format!("{label} prim params"), 32);
        let bg = shared.s3_bind_group(d, &buf, &params);
        PrimGpu {
            buf,
            params,
            bg,
            counts: [0; 3],
        }
    }

    /// Upload this frame's primitives; `focal` = 1 / tan(fov_y / 2).
    pub fn upload(&mut self, ctx: &GpuCtx, p: &Prims, focal: f32) {
        let q = &ctx.queue;
        let mut off = 0u64;
        for part in [&p.lines, &p.tris, &p.discs] {
            if !part.is_empty() {
                q.write_buffer(&self.buf, off, bytemuck::cast_slice(part));
                off += (part.len() * 32) as u64;
            }
        }
        self.counts = [
            p.lines.len() as u32,
            p.tris.len() as u32,
            p.discs.len() as u32,
        ];
        let params: [u32; 8] = [
            self.counts[0],
            self.counts[1],
            self.counts[2],
            0,
            focal.to_bits(),
            0,
            0,
            0,
        ];
        q.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
    }

    fn encode(&self, rp: &mut wgpu::RenderPass<'_>, pipes: [&wgpu::RenderPipeline; 3]) {
        let [l, t, d] = self.counts;
        if l + t + d == 0 {
            return;
        }
        rp.set_bind_group(1, &self.bg, &[]);
        if l > 0 {
            rp.set_pipeline(pipes[0]);
            rp.draw(0..l, 0..1);
        }
        if t > 0 {
            rp.set_pipeline(pipes[1]);
            rp.draw(0..t, 0..1);
        }
        if d > 0 {
            rp.set_pipeline(pipes[2]);
            rp.draw(0..6, 0..d);
        }
    }
}

impl Draw3d for PrimGpu {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        self.encode(rp, [&s.prim_line, &s.prim_tri, &s.prim_disc]);
    }

    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        self.encode(rp, [&s.prim_line_pick, &s.prim_tri_pick, &s.prim_disc_pick]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prims_respect_the_capacity() {
        let mut p = Prims::new(5);
        p.line(Vec3::ZERO, Vec3::X, [1.0; 3], 1.0, 1);
        p.tri(Vec3::ZERO, Vec3::X, Vec3::Y, [1.0; 3], 1.0, 1);
        assert_eq!(p.len(), 5);
        p.disc(Vec3::ZERO, 0.1, [1.0; 3], 1.0, 2, Style::Dot);
        assert_eq!((p.len(), p.overflow), (5, 1));
        // Nothing invisible is stored.
        let mut q = Prims::new(10);
        q.line(Vec3::ZERO, Vec3::X, [1.0; 3], 0.0, 1);
        assert!(q.is_empty());
    }
}
