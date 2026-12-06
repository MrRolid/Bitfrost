//! Procedural meshes for packet shapes. Solids are non-indexed triangle
//! lists (normals are computed per face in the vertex shader), wireframes are
//! line lists. `w` is -1 except for crystal ring vertices, where it holds the
//! ring index 0..12 used for facet snapping.

use crate::types::ShapeKind;

#[derive(Clone, Copy, Debug, Default)]
pub struct MeshRange {
    pub first: u32,
    pub count: u32,
}

pub struct Meshes {
    pub vertices: Vec<[f32; 4]>,
    pub ranges: [MeshRange; ShapeKind::COUNT],
}

type V = [f32; 3];

fn push(out: &mut Vec<[f32; 4]>, v: V, w: f32) {
    out.push([v[0], v[1], v[2], w]);
}

const CUBE: [V; 8] = [
    [-1.0, -1.0, -1.0],
    [1.0, -1.0, -1.0],
    [1.0, 1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0],
    [1.0, 1.0, 1.0],
    [-1.0, 1.0, 1.0],
];

fn cube_solid(out: &mut Vec<[f32; 4]>) {
    let faces = [
        [0, 1, 2, 3],
        [5, 4, 7, 6],
        [4, 0, 3, 7],
        [1, 5, 6, 2],
        [3, 2, 6, 7],
        [4, 5, 1, 0],
    ];
    for f in faces {
        for i in [f[0], f[1], f[2], f[0], f[2], f[3]] {
            push(out, CUBE[i], -1.0);
        }
    }
}

fn cube_wire(out: &mut Vec<[f32; 4]>) {
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        push(out, CUBE[a], -1.0);
        push(out, CUBE[b], -1.0);
    }
}

fn normalize(v: V) -> V {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn mid(a: V, b: V) -> V {
    normalize([
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ])
}

fn icosphere(out: &mut Vec<[f32; 4]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let v: Vec<V> = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ]
    .into_iter()
    .map(normalize)
    .collect();
    let f = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for tri in f {
        let (a, b, c) = (v[tri[0]], v[tri[1]], v[tri[2]]);
        let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
        for t in [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]] {
            for p in t {
                push(out, p, -1.0);
            }
        }
    }
}

/// Bipyramid with `n` ring vertices. With `snap` the ring index is stored in
/// `w` so the shader can reduce the facet count.
fn bipyramid(out: &mut Vec<[f32; 4]>, n: usize, r: f32, h: f32, snap: bool) {
    let top = [0.0, -h, 0.0];
    let bottom = [0.0, h, 0.0];
    for i in 0..n {
        let j = (i + 1) % n;
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = j as f32 / n as f32 * std::f32::consts::TAU;
        let p0 = [a0.cos() * r, 0.0, a0.sin() * r];
        let p1 = [a1.cos() * r, 0.0, a1.sin() * r];
        let (w0, w1) = if snap {
            (i as f32, j as f32)
        } else {
            (-1.0, -1.0)
        };
        // For the wrap-around edge the snapped index must be n (full circle),
        // not 0, so the last facet closes correctly.
        let w1 = if snap && j == 0 { n as f32 } else { w1 };
        push(out, top, -1.0);
        push(out, p0, w0);
        push(out, p1, w1);
        push(out, bottom, -1.0);
        push(out, p1, w1);
        push(out, p0, w0);
    }
}

fn hex_wire(out: &mut Vec<[f32; 4]>) {
    let hz = 0.35;
    let p = |i: usize, z: f32| -> V {
        let a = i as f32 / 6.0 * std::f32::consts::TAU + std::f32::consts::FRAC_PI_6;
        [a.cos(), a.sin(), z]
    };
    for i in 0..6 {
        let j = (i + 1) % 6;
        for z in [-hz, hz] {
            push(out, p(i, z), -1.0);
            push(out, p(j, z), -1.0);
        }
        push(out, p(i, -hz), -1.0);
        push(out, p(i, hz), -1.0);
        // inner hexagon: the tunnel mouth
        push(out, scale(p(i, 0.0), 0.55), -1.0);
        push(out, scale(p(j, 0.0), 0.55), -1.0);
    }
}

fn scale(v: V, s: f32) -> V {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn ring(out: &mut Vec<[f32; 4]>) {
    let n = 64;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        push(out, [a0.cos(), a0.sin(), 0.0], -1.0);
        push(out, [a1.cos(), a1.sin(), 0.0], -1.0);
    }
}

impl Meshes {
    pub fn build() -> Meshes {
        let mut vertices = Vec::new();
        let mut ranges = [MeshRange::default(); ShapeKind::COUNT];
        for kind in ShapeKind::ALL {
            let first = vertices.len() as u32;
            match kind {
                ShapeKind::CubeSolid => cube_solid(&mut vertices),
                ShapeKind::CubeWire => cube_wire(&mut vertices),
                ShapeKind::Sphere => icosphere(&mut vertices),
                ShapeKind::Needle => bipyramid(&mut vertices, 6, 0.22, 1.7, false),
                ShapeKind::Crystal => bipyramid(&mut vertices, 12, 0.8, 1.15, true),
                ShapeKind::Hex => hex_wire(&mut vertices),
                ShapeKind::Ring => ring(&mut vertices),
            }
            ranges[kind as usize] = MeshRange {
                first,
                count: vertices.len() as u32 - first,
            };
        }
        Meshes { vertices, ranges }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_counts() {
        let m = Meshes::build();
        for k in ShapeKind::ALL {
            let r = m.ranges[k as usize];
            assert!(r.count > 0);
            if k.is_line() {
                assert_eq!(r.count % 2, 0);
            } else {
                assert_eq!(r.count % 3, 0);
            }
        }
        assert_eq!(m.ranges[ShapeKind::CubeSolid as usize].count, 36);
        assert_eq!(m.ranges[ShapeKind::CubeWire as usize].count, 24);
    }
}
