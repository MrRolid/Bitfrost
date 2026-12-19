//! Panel cameras (SPEC 3.3, 5.5): every panel has its own orbit camera for
//! 3D scenes and its bullet-time angle (SCENES 7.1).
//!
//! The camera is presentation (SCENES 0.1/9): it moves only when the user
//! drags or zooms, while bullet time circles around a frozen moment, or when
//! automatic framing follows a change of the content (`fit`): the scene's
//! bounding box is fitted into the panel and the camera glides there and
//! stops. Content that does not change does not move the camera, so a scene
//! without data stands still.

use glam::{Mat4, Vec3};

use crate::renderer::CameraGpu;

/// Bullet time: radians per second around the frozen moment.
pub const BULLET_SPEED: f32 = 0.22;
/// After unfreezing the camera returns to its place (1/e in this many s).
pub const BULLET_RETURN_S: f32 = 0.35;
/// The 2D rain gets a depth spread (from the flow identity) while seen from
/// the side, as a fraction of the panel's smaller side.
pub const RAIN_DEPTH: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCam {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: Vec3,
    pub fov_y: f32,
    /// Default pose (restored by `reset`).
    home: (f32, f32, f32),
    /// Default target (the kiosk director camera returns to it).
    home_target: Vec3,
    /// Automatic framing (`fit`): the user's zoom on top of the fitted
    /// distance, the box last fitted and the pose the camera glides to.
    zoom_k: f32,
    fit_box: Option<(Vec3, Vec3)>,
    goal: Option<(Vec3, f32)>,
}

/// Automatic framing: share of the panel the content may fill.
pub const FIT_FILL: f32 = 0.86;
/// A content box that moved or grew by less than this share of its size is
/// not refitted (no creeping camera from small changes).
pub const FIT_HYSTERESIS: f32 = 0.08;
/// Glide toward the fitted pose: 1/e in this many seconds.
pub const FIT_GLIDE_S: f32 = 0.6;
/// Kiosk director camera without automatic framing: distance to a
/// followed object as a share of the default distance.
pub const FOLLOW_ZOOM: f32 = 0.5;

impl OrbitCam {
    pub fn new(yaw: f32, pitch: f32, dist: f32, target: Vec3) -> OrbitCam {
        OrbitCam {
            yaw,
            pitch,
            dist,
            target,
            fov_y: 40f32.to_radians(),
            home: (yaw, pitch, dist),
            home_target: target,
            zoom_k: 1.0,
            fit_box: None,
            goal: None,
        }
    }

    /// New default distance (the scene changed its extent); the current
    /// distance keeps its ratio to it.
    pub fn set_home_dist(&mut self, dist: f32) {
        if self.goal.is_some() {
            // Automatic framing decides the distance: refit now.
            self.fit_box = None;
            return;
        }
        let k = self.dist / self.home.2.max(1e-6);
        self.home.2 = dist;
        self.dist = dist * k;
    }

    pub fn home_dist(&self) -> f32 {
        self.home.2
    }

    pub fn reset(&mut self) {
        (self.yaw, self.pitch, self.dist) = self.home;
        self.zoom_k = 1.0;
        // Refit from the current content at once.
        self.fit_box = None;
    }

    /// Mouse drag in pixels.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.006;
        self.pitch = (self.pitch + dy * 0.005).clamp(-1.45, 1.45);
        // The fit depends on the view direction.
        if self.goal.is_some() {
            self.fit_box = None;
        }
    }

    /// Mouse wheel steps (positive = closer).
    pub fn zoom(&mut self, steps: f32) {
        let f = 0.9f32.powf(steps);
        if let Some((t, d)) = self.goal {
            // Automatic framing: the zoom is relative to the fitted distance.
            let k = (self.zoom_k * f).clamp(0.3, 3.0);
            let base = d / self.zoom_k;
            self.zoom_k = k;
            self.goal = Some((t, base * k));
            self.dist = base * k;
            return;
        }
        let (lo, hi) = (self.home.2 * 0.3, self.home.2 * 3.0);
        self.dist = (self.dist * f).clamp(lo, hi);
    }

    /// The pose that fits `bounds` (world-space min, max) into a panel of
    /// `aspect` from the current view direction: target at the box centre,
    /// distance so that every corner lies inside [`FIT_FILL`] of the panel.
    pub fn fit_pose(&self, bounds: (Vec3, Vec3), aspect: f32) -> (Vec3, f32) {
        let (lo, hi) = bounds;
        let c = (lo + hi) * 0.5;
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        let back = Vec3::new(sy * cp, sp, cy * cp);
        let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
        let up = back.cross(right);
        let ty = (self.fov_y * 0.5).tan() * FIT_FILL;
        let tx = ty * aspect.max(0.05);
        let mut dist: f32 = 0.0;
        for i in 0..8 {
            let p = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let v = p - c;
            let z = v.dot(back);
            dist = dist
                .max(z + v.dot(right).abs() / tx)
                .max(z + v.dot(up).abs() / ty);
        }
        // Never closer than a third of the default distance (one tiny host
        // does not fill the panel) and never inside the box.
        (c, dist.max(self.home.2 * 0.33).max(1e-3))
    }

    /// Automatic framing, called every frame with the current content box
    /// (None = nothing to show: the camera stays where it is). A changed box
    /// sets a new goal; the camera glides there (interpolation between two
    /// real states) and stops exactly on it.
    pub fn fit(&mut self, bounds: Option<(Vec3, Vec3)>, aspect: f32, dt: f32) {
        self.fit_glide(bounds, aspect, dt, FIT_GLIDE_S);
    }

    /// [`OrbitCam::fit`] with its own glide time (the kiosk director camera
    /// moves slower, readable from across a room).
    pub fn fit_glide(&mut self, bounds: Option<(Vec3, Vec3)>, aspect: f32, dt: f32, glide_s: f32) {
        let Some(b) = bounds else { return };
        let changed = match self.fit_box {
            None => true,
            Some((lo, hi)) => {
                let size = (hi - lo)
                    .max_element()
                    .max((b.1 - b.0).max_element())
                    .max(1e-3);
                (b.0 - lo)
                    .abs()
                    .max_element()
                    .max((b.1 - hi).abs().max_element())
                    > size * FIT_HYSTERESIS
            }
        };
        if changed {
            let first = self.goal.is_none();
            self.fit_box = Some(b);
            let (t, d) = self.fit_pose(b, aspect);
            self.goal = Some((t, d * self.zoom_k));
            if first {
                // The first fit is the starting pose, not a move.
                self.target = t;
                self.dist = d * self.zoom_k;
                self.home.2 = d;
            }
        }
        let Some((t, d)) = self.goal else { return };
        let k = 1.0 - (-dt.max(0.0) / glide_s.max(1e-3)).exp();
        self.target += (t - self.target) * k;
        self.dist += (d - self.dist) * k;
        if (t - self.target).length() < d * 1e-4 && (d - self.dist).abs() < d * 1e-4 {
            self.target = t;
            self.dist = d;
        }
    }

    /// Kiosk director camera in a scene without automatic framing (the
    /// planetarium): the target glides to `goal` and the distance to
    /// [`FOLLOW_ZOOM`] of the default, or both back to the default pose
    /// (None); then the camera stops exactly there.
    pub fn follow(&mut self, goal: Option<Vec3>, dt: f32, glide_s: f32) {
        let (t, d) = match goal.filter(|g| g.is_finite()) {
            Some(g) => (g, self.home.2 * FOLLOW_ZOOM),
            None => (self.home_target, self.home.2),
        };
        let k = 1.0 - (-dt.max(0.0) / glide_s.max(1e-3)).exp();
        self.target += (t - self.target) * k;
        self.dist += (d - self.dist) * k;
        if (t - self.target).length() < d * 1e-4 && (d - self.dist).abs() < d * 1e-4 {
            self.target = t;
            self.dist = d;
        }
    }

    /// Automatic framing is active (a box has been fitted).
    pub fn fitting(&self) -> bool {
        self.goal.is_some()
    }

    /// The camera has reached its fitted pose (or does not fit at all).
    pub fn at_rest(&self) -> bool {
        self.goal
            .is_none_or(|(t, d)| self.target == t && self.dist == d)
    }

    pub fn eye(&self, extra_yaw: f32) -> Vec3 {
        let yaw = self.yaw + extra_yaw;
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = yaw.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.dist
    }

    pub fn view_proj(&self, aspect: f32, extra_yaw: f32) -> Mat4 {
        let eye = self.eye(extra_yaw);
        let view = glam::camera::rh::view::look_at_mat4(eye, self.target, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(
            self.fov_y,
            aspect.max(0.05),
            self.dist * 0.02,
            self.dist * 20.0,
        );
        proj * view
    }

    pub fn gpu(&self, aspect: f32, extra_yaw: f32) -> CameraGpu {
        CameraGpu {
            view_proj: self.view_proj(aspect, extra_yaw),
            through_2d: false,
            depth_spread: 0.0,
        }
    }
}

/// Bounding box of `points` for automatic framing, grown by `pad` of its
/// size on every side and to at least `min_half` around its centre (room
/// for labels; a single object does not fill the panel). None when empty.
pub fn bounds_of(
    points: impl IntoIterator<Item = Vec3>,
    pad: f32,
    min_half: f32,
) -> Option<(Vec3, Vec3)> {
    let mut it = points.into_iter().filter(|p| p.is_finite());
    let first = it.next()?;
    let (mut lo, mut hi) = (first, first);
    for p in it {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let c = (lo + hi) * 0.5;
    let half = ((hi - lo) * (0.5 + pad)).max(Vec3::splat(min_half));
    Some((c - half, c + half))
}

/// Wrap an angle to (-pi, pi].
pub fn wrap_angle(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    let mut a = a % t;
    if a > std::f32::consts::PI {
        a -= t;
    } else if a <= -std::f32::consts::PI {
        a += t;
    }
    a
}

/// Bullet-time angle of one panel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BulletTime {
    pub angle: f32,
}

impl BulletTime {
    /// `orbit`: the simulation is frozen and this is the active panel.
    pub fn step(&mut self, orbit: bool, wall_dt: f32) {
        if orbit {
            self.angle += BULLET_SPEED * wall_dt;
        } else if self.angle != 0.0 {
            self.angle = wrap_angle(self.angle) * (-wall_dt / BULLET_RETURN_S).exp();
            if self.angle.abs() < 1e-3 {
                self.angle = 0.0;
            }
        }
    }

    pub fn active(&self) -> bool {
        self.angle != 0.0
    }

    /// Camera for a 2D scene of `w`×`h` px: flat while the angle is zero,
    /// else a perspective view of the panel plane from the circling eye.
    pub fn camera_2d(&self, w: f32, h: f32) -> CameraGpu {
        if self.angle == 0.0 {
            return CameraGpu::default();
        }
        let fov = 40f32.to_radians();
        let d = (h * 0.5) / (fov * 0.5).tan();
        // Ramp in so that starting bullet time does not jump.
        let s = (wrap_angle(self.angle).abs() / 0.35).min(1.0);
        let pitch = 0.16 * s;
        let mut cam = OrbitCam::new(self.angle, pitch, d, Vec3::ZERO);
        cam.fov_y = fov;
        CameraGpu {
            view_proj: cam.view_proj(w / h.max(1.0), 0.0),
            through_2d: true,
            depth_spread: RAIN_DEPTH * w.min(h) * s,
        }
    }
}

/// Project a world point to panel pixels (labels on 3D axes); None when
/// behind the camera or outside the panel.
pub fn project(view_proj: Mat4, p: Vec3, w: f32, h: f32) -> Option<(f32, f32)> {
    let c = view_proj * p.extend(1.0);
    if c.w <= 1e-4 {
        return None;
    }
    let n = c.truncate() / c.w;
    if n.x.abs() > 1.05 || n.y.abs() > 1.05 || n.z < 0.0 || n.z > 1.0 {
        return None;
    }
    Some(((n.x * 0.5 + 0.5) * w, (0.5 - n.y * 0.5) * h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bullet_time_circles_and_returns() {
        let mut b = BulletTime::default();
        assert!(!b.active());
        for _ in 0..60 {
            b.step(true, 1.0 / 60.0);
        }
        assert!((b.angle - BULLET_SPEED).abs() < 1e-4);
        for _ in 0..600 {
            b.step(false, 1.0 / 60.0);
        }
        assert_eq!(b.angle, 0.0);
        assert_eq!(b.camera_2d(800.0, 600.0), CameraGpu::default());
    }

    #[test]
    fn the_2d_camera_starts_where_the_flat_view_is() {
        // A tiny angle maps the panel corners (almost) onto the screen corners.
        let b = BulletTime { angle: 1e-4 };
        let c = b.camera_2d(800.0, 600.0);
        let p = c.view_proj * glam::Vec4::new(400.0, 300.0, 0.0, 1.0);
        assert!((p.x / p.w - 1.0).abs() < 0.01 && (p.y / p.w - 1.0).abs() < 0.01);
    }

    #[test]
    fn fit_puts_the_box_inside_the_panel_and_stops() {
        let mut cam = OrbitCam::new(0.4, 0.5, 3.0, Vec3::ZERO);
        let b = (Vec3::new(4.0, -1.0, -2.0), Vec3::new(10.0, 1.0, 2.0));
        let aspect = 16.0 / 9.0;
        cam.fit(Some(b), aspect, 1.0 / 60.0);
        let check = |cam: &OrbitCam| {
            let vp = cam.view_proj(aspect, 0.0);
            let mut ext: f32 = 0.0;
            for i in 0..8 {
                let p = Vec3::new(
                    if i & 1 == 0 { b.0.x } else { b.1.x },
                    if i & 2 == 0 { b.0.y } else { b.1.y },
                    if i & 4 == 0 { b.0.z } else { b.1.z },
                );
                let c = vp * p.extend(1.0);
                assert!(c.w > 0.0);
                ext = ext.max((c.x / c.w).abs()).max((c.y / c.w).abs());
            }
            ext
        };
        let e = check(&cam);
        // Inside the panel and filling most of it.
        assert!(e <= FIT_FILL + 1e-3 && e > FIT_FILL * 0.8, "{e}");
        assert!(cam.at_rest());
        // The same box again: nothing moves.
        let before = cam;
        for _ in 0..100 {
            cam.fit(Some(b), aspect, 1.0 / 60.0);
        }
        assert_eq!(cam, before);
        // No content: the camera stays.
        cam.fit(None, aspect, 1.0 / 60.0);
        assert_eq!(cam, before);
        // A small wobble below the hysteresis does not refit.
        let w = (b.0 + Vec3::splat(0.05), b.1);
        cam.fit(Some(w), aspect, 1.0 / 60.0);
        assert_eq!(cam, before);
        // A grown box: the camera glides out over several frames and stops.
        let g = (b.0 - Vec3::splat(3.0), b.1 + Vec3::splat(3.0));
        cam.fit(Some(g), aspect, 1.0 / 60.0);
        assert!(!cam.at_rest());
        let d0 = cam.dist;
        for _ in 0..600 {
            cam.fit(Some(g), aspect, 1.0 / 60.0);
        }
        assert!(cam.at_rest() && cam.dist > d0);
    }

    /// Automatic framing of degenerate content (rc9): one node, two nodes
    /// on top of each other, nodes very far apart, a NaN position, a zero
    /// aspect. The camera stays finite and every node lies in the panel.
    #[test]
    fn framing_degenerate_content_stays_finite_and_in_view() {
        let far = 1.0e4;
        let cases: Vec<(&str, Vec<Vec3>, f32)> = vec![
            ("one node", vec![Vec3::ZERO], 0.6),
            ("one node, no room", vec![Vec3::new(3.0, 1.0, -2.0)], 0.0),
            ("two on top", vec![Vec3::ONE, Vec3::ONE], 0.6),
            ("two on top, no room", vec![Vec3::ONE, Vec3::ONE], 0.0),
            ("far apart", vec![Vec3::splat(-far), Vec3::splat(far)], 0.6),
            (
                "far on one axis",
                vec![Vec3::ZERO, Vec3::new(far, 0.0, 0.0)],
                0.0,
            ),
            ("with a NaN", vec![Vec3::ZERO, Vec3::NAN, Vec3::X], 0.6),
        ];
        let hints = [
            crate::yggdrasil::yggdrasil_hint(),
            crate::topology::topology_hint(),
            crate::flocks::flocks_hint(),
        ];
        for (name, pts, min_half) in cases {
            for h in &hints {
                for aspect in [16.0 / 9.0, 0.5, 0.0] {
                    let mut cam = h.cam();
                    let b = bounds_of(pts.iter().copied(), 0.1, min_half);
                    for _ in 0..600 {
                        cam.fit(b, aspect, 1.0 / 60.0);
                    }
                    let vp = cam.view_proj(aspect, 0.0);
                    assert!(
                        vp.to_cols_array().iter().all(|v| v.is_finite()),
                        "{name}, aspect {aspect}: {vp:?}"
                    );
                    for p in pts.iter().filter(|p| p.is_finite()) {
                        let c = vp * p.extend(1.0);
                        assert!(c.w > 0.0, "{name}: behind the eye");
                        let (x, y) = (c.x / c.w, c.y / c.w);
                        assert!(x.abs() <= 1.0 && y.abs() <= 1.0, "{name}: {x} {y}");
                        assert!((0.0..=1.0).contains(&(c.z / c.w)), "{name}: clipped");
                    }
                }
            }
        }
    }

    /// The director camera's glide: toward the object, slowly, then still;
    /// back to the default pose without an object.
    #[test]
    fn follow_glides_to_the_object_and_back_and_stops() {
        let mut cam = OrbitCam::new(0.3, 0.4, 10.0, Vec3::ZERO);
        let p = Vec3::new(3.0, 0.0, -2.0);
        cam.follow(Some(p), 1.0 / 60.0, 2.5);
        // Slow: a frame moves it a little.
        assert!((cam.target - p).length() > 3.4 && cam.dist > 9.9);
        for _ in 0..60 * 60 {
            cam.follow(Some(p), 1.0 / 60.0, 2.5);
        }
        assert_eq!((cam.target, cam.dist), (p, 10.0 * FOLLOW_ZOOM));
        let still = cam;
        cam.follow(Some(p), 1.0 / 60.0, 2.5);
        assert_eq!(cam, still);
        for _ in 0..60 * 60 {
            cam.follow(None, 1.0 / 60.0, 2.5);
        }
        assert_eq!((cam.target, cam.dist), (Vec3::ZERO, 10.0));
        cam.follow(Some(Vec3::NAN), 1.0, 2.5);
        assert_eq!((cam.target, cam.dist), (Vec3::ZERO, 10.0));
    }

    #[test]
    fn projection_of_the_target_is_the_centre() {
        let cam = OrbitCam::new(0.3, 0.4, 5.0, Vec3::ZERO);
        let (x, y) = project(cam.view_proj(1.5, 0.0), Vec3::ZERO, 300.0, 200.0).unwrap();
        assert!((x - 150.0).abs() < 0.5 && (y - 100.0).abs() < 0.5);
    }
}
