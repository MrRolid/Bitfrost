//! Choosing the GPU adapter: an ordered fallback chain per platform, every
//! attempt logged with the reason it was rejected.
//!
//! - Windows: Direct3D 12, then Vulkan, then OpenGL, then the Direct3D 12
//!   WARP software adapter (also requested with `force_fallback_adapter`
//!   when nothing else is left).
//! - Linux and the rest: Vulkan, then OpenGL, then a software adapter
//!   (lavapipe, llvmpipe) if one is installed.
//!
//! An adapter without what the scenes cannot do without (compute shaders,
//! storage buffers in vertex shaders) is skipped. One that has them but
//! lacks some default limits, or renders in software in a window, is used
//! in *reduced mode* (half render scale, no bloom, no trails, fewer
//! particles; the HUD says why) instead of the program exiting.

use wgpu::{Backend, DeviceType, DownlevelFlags, Limits};

/// What the renderer needs at least (the shaders: compute particles,
/// storage buffers read in vertex shaders, three bind groups, workgroups of
/// 64).
pub const NEEDED_FLAGS: DownlevelFlags =
    DownlevelFlags::COMPUTE_SHADERS.union(DownlevelFlags::VERTEX_STORAGE);
const MIN_STORAGE_BUFFERS: u32 = 4;
const MIN_BIND_GROUPS: u32 = 3;
const MIN_WORKGROUP: u32 = 64;

/// The platform whose order applies (a parameter so both are testable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Other,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else {
            Os::Other
        }
    }
}

/// How an adapter would be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Full,
    /// Usable in reduced mode, for this reason.
    Reduced(String),
    /// Not usable, for this reason.
    Rejected(String),
}

impl Verdict {
    pub fn usable(&self) -> bool {
        !matches!(self, Verdict::Rejected(_))
    }

    pub fn describe(&self) -> String {
        match self {
            Verdict::Full => "usable".into(),
            Verdict::Reduced(r) => format!("usable in reduced mode: {r}"),
            Verdict::Rejected(r) => format!("rejected: {r}"),
        }
    }
}

/// Position in the fallback chain (lower first); None = this backend is
/// not tried on this platform.
pub fn rank(os: Os, backend: Backend, ty: DeviceType) -> Option<u32> {
    let software = ty == DeviceType::Cpu;
    let tier = match (os, backend, software) {
        (Os::Windows, Backend::Dx12, false) => 0,
        (Os::Windows, Backend::Vulkan, false) => 1,
        (Os::Windows, Backend::Gl, false) => 2,
        (Os::Windows, Backend::Dx12, true) => 3,
        (Os::Windows, Backend::Vulkan | Backend::Gl, true) => 4,
        (Os::Other, Backend::Vulkan | Backend::Metal, false) => 0,
        (Os::Other, Backend::Gl, false) => 1,
        (Os::Other, Backend::Vulkan, true) => 2,
        (Os::Other, Backend::Gl, true) => 3,
        _ => return None,
    };
    let within = match ty {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::VirtualGpu => 2,
        DeviceType::Other => 3,
        DeviceType::Cpu => 4,
    };
    Some(tier * 10 + within)
}

/// The limits to request: the WebGPU defaults when the adapter has them,
/// else what the adapter has (reduced mode).
pub fn wanted_limits(adapter: &Limits) -> Limits {
    let full = Limits::default().using_resolution(adapter.clone());
    if full.check_limits(adapter) {
        full
    } else {
        adapter.clone()
    }
}

/// Decide about one adapter. `surface_ok`: it can present to the window
/// (None: no window, nothing to present to).
pub fn assess(
    info: &wgpu::AdapterInfo,
    limits: &Limits,
    flags: DownlevelFlags,
    surface_ok: Option<bool>,
    window: bool,
) -> Verdict {
    if surface_ok == Some(false) {
        return Verdict::Rejected("cannot present to the window".into());
    }
    if !flags.contains(DownlevelFlags::COMPUTE_SHADERS) {
        return Verdict::Rejected("no compute shaders".into());
    }
    if !flags.contains(DownlevelFlags::VERTEX_STORAGE) {
        return Verdict::Rejected("no storage buffers in vertex shaders".into());
    }
    let mut short = Vec::new();
    for (name, have, need) in [
        (
            "max_storage_buffers_per_shader_stage",
            limits.max_storage_buffers_per_shader_stage,
            MIN_STORAGE_BUFFERS,
        ),
        ("max_bind_groups", limits.max_bind_groups, MIN_BIND_GROUPS),
        (
            "max_compute_invocations_per_workgroup",
            limits.max_compute_invocations_per_workgroup,
            MIN_WORKGROUP,
        ),
        (
            "max_compute_workgroup_size_x",
            limits.max_compute_workgroup_size_x,
            MIN_WORKGROUP,
        ),
    ] {
        if have < need {
            short.push(format!("{name} {have} < {need}"));
        }
    }
    if !short.is_empty() {
        return Verdict::Rejected(short.join(", "));
    }
    let mut below = Vec::new();
    Limits::default()
        .using_resolution(limits.clone())
        .check_limits_with_fail_fn(limits, false, |name, want, have| {
            below.push(format!("{name} {have} < {want}"))
        });
    if !below.is_empty() {
        let more = if below.len() > 2 {
            format!(" and {} more", below.len() - 2)
        } else {
            String::new()
        };
        below.truncate(2);
        return Verdict::Reduced(format!(
            "limits below the defaults ({}{more})",
            below.join(", ")
        ));
    }
    if window && info.device_type == DeviceType::Cpu {
        return Verdict::Reduced(format!("software renderer ({})", info.name));
    }
    Verdict::Full
}

/// One adapter with its place in the chain and the verdict.
pub struct Candidate {
    pub adapter: wgpu::Adapter,
    pub info: wgpu::AdapterInfo,
    /// None: not tried on this platform.
    pub rank: Option<u32>,
    pub verdict: Verdict,
}

impl Candidate {
    /// "NVIDIA GeForce … (Vulkan, DiscreteGpu, driver …)".
    pub fn title(&self) -> String {
        title(&self.info)
    }
}

pub fn title(info: &wgpu::AdapterInfo) -> String {
    let mut s = format!("{} ({:?}, {:?}", info.name, info.backend, info.device_type);
    let driver = format!("{} {}", info.driver, info.driver_info);
    if !driver.trim().is_empty() {
        s.push_str(&format!(", driver {}", driver.trim()));
    }
    s.push(')');
    s
}

/// Every adapter of `instance`, in the order they are tried (adapters not
/// tried on this platform last), each with its verdict.
pub fn candidates(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
    window: bool,
) -> Vec<Candidate> {
    let os = Os::current();
    let mut v: Vec<Candidate> =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
            .into_iter()
            .map(|adapter| {
                let info = adapter.get_info();
                let rank = rank(os, info.backend, info.device_type);
                let verdict = if rank.is_none() {
                    Verdict::Rejected(format!("{:?} is not used on this platform", info.backend))
                } else {
                    assess(
                        &info,
                        &adapter.limits(),
                        adapter.get_downlevel_capabilities().flags,
                        surface.map(|s| adapter.is_surface_supported(s)),
                        window,
                    )
                };
                Candidate {
                    adapter,
                    info,
                    rank,
                    verdict,
                }
            })
            .collect();
    v.sort_by_key(|c| c.rank.unwrap_or(u32::MAX));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(backend: Backend, ty: DeviceType) -> wgpu::AdapterInfo {
        wgpu::AdapterInfo {
            name: "test adapter".into(),
            vendor: 0,
            device: 0,
            device_type: ty,
            device_pci_bus_id: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            backend,
            subgroup_min_size: 4,
            subgroup_max_size: 128,
            transient_saves_memory: None,
            limit_bucket: None,
        }
    }

    #[test]
    fn windows_order_ends_with_warp() {
        let os = Os::Windows;
        let r = |b, t| rank(os, b, t).unwrap();
        let dx12 = r(Backend::Dx12, DeviceType::IntegratedGpu);
        let vk = r(Backend::Vulkan, DeviceType::DiscreteGpu);
        let gl = r(Backend::Gl, DeviceType::Other);
        let warp = r(Backend::Dx12, DeviceType::Cpu);
        let soft_vk = r(Backend::Vulkan, DeviceType::Cpu);
        assert!(dx12 < vk && vk < gl && gl < warp && warp < soft_vk);
        assert!(r(Backend::Dx12, DeviceType::DiscreteGpu) < dx12);
        assert_eq!(rank(os, Backend::Metal, DeviceType::IntegratedGpu), None);
    }

    #[test]
    fn linux_order_ends_with_lavapipe() {
        let os = Os::Other;
        let r = |b, t| rank(os, b, t).unwrap();
        let vk = r(Backend::Vulkan, DeviceType::IntegratedGpu);
        let gl = r(Backend::Gl, DeviceType::IntegratedGpu);
        let lavapipe = r(Backend::Vulkan, DeviceType::Cpu);
        let llvmpipe = r(Backend::Gl, DeviceType::Cpu);
        assert!(vk < gl && gl < lavapipe && lavapipe < llvmpipe);
        assert_eq!(rank(os, Backend::Dx12, DeviceType::DiscreteGpu), None);
    }

    #[test]
    fn verdicts() {
        let hw = info(Backend::Vulkan, DeviceType::DiscreteGpu);
        let all = DownlevelFlags::all();
        let full = Limits::default();
        assert_eq!(assess(&hw, &full, all, Some(true), true), Verdict::Full);
        assert!(matches!(
            assess(&hw, &full, all, Some(false), true),
            Verdict::Rejected(r) if r.contains("present")
        ));
        let no_compute = all - DownlevelFlags::COMPUTE_SHADERS;
        assert!(matches!(
            assess(&hw, &full, no_compute, None, false),
            Verdict::Rejected(r) if r.contains("compute")
        ));
        // OpenGL ES 3.0-like limits: no storage buffers at all.
        let webgl = Limits::downlevel_webgl2_defaults();
        assert!(matches!(
            assess(&hw, &webgl, all, None, false),
            Verdict::Rejected(r) if r.contains("max_storage_buffers_per_shader_stage")
        ));
        // The downlevel defaults are enough for the scenes, not for the
        // full defaults: reduced mode, with the reason.
        let low = Limits::downlevel_defaults();
        match assess(&hw, &low, all, None, false) {
            Verdict::Reduced(r) => assert!(r.starts_with("limits below the defaults"), "{r}"),
            v => panic!("{v:?}"),
        }
        assert_eq!(wanted_limits(&low), low);
        assert_eq!(
            wanted_limits(&full),
            Limits::default().using_resolution(full.clone())
        );
        // A software adapter is reduced in a window, full offscreen.
        let warp = info(Backend::Dx12, DeviceType::Cpu);
        assert!(matches!(
            assess(&warp, &full, all, Some(true), true),
            Verdict::Reduced(r) if r.contains("software")
        ));
        assert_eq!(assess(&warp, &full, all, None, false), Verdict::Full);
    }
}
