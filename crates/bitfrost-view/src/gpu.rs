//! wgpu context creation and small helpers to keep pipeline code short.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};

/// Uncaptured wgpu errors (validation, out of memory, internal) and
/// device loss.
///
/// Validation errors are bugs: debug builds and tests panic on the first
/// one, so a regression cannot slip through. Release builds log each kind
/// of error once (then again at 10, 100, 1000 … occurrences with the
/// count) and ask the viewer to rebuild its render targets once – never a
/// log line per frame. Out of memory is not a bug but a limit of the
/// machine: it never panics, the viewer degrades its quality one step per
/// occurrence (`Viewer` `quality`), never retrying the same allocation.
#[derive(Default)]
pub struct GpuErrors {
    counts: Mutex<HashMap<String, u64>>,
    rebuild: AtomicBool,
    oom: AtomicBool,
    lost: Mutex<Option<String>>,
}

impl GpuErrors {
    /// The kind of an error, so that the same problem with other sizes,
    /// ids or labels counts as one: the first specific line (wgpu puts a
    /// generic "Validation Error" first and the cause below), digits and
    /// quoted labels removed.
    pub fn kind(message: &str) -> String {
        let generic = |l: &str| {
            l.is_empty()
                || l == "Validation Error"
                || l == "Caused by:"
                || l.starts_with("wgpu error")
        };
        let line = message
            .lines()
            .map(str::trim)
            .find(|l| !generic(l))
            .or_else(|| message.lines().map(str::trim).find(|l| !l.is_empty()))
            .unwrap_or("");
        let mut out = String::new();
        let mut quoted = false;
        for c in line.chars() {
            match c {
                '\'' => {
                    quoted = !quoted;
                    out.push(c);
                }
                _ if quoted => {}
                c if c.is_ascii_digit() => {}
                c => out.push(c),
            }
            if out.len() >= 160 {
                break;
            }
        }
        out
    }

    /// Record one error; returns the count of its kind and whether to log.
    pub fn record(&self, message: &str) -> (u64, bool) {
        let mut m = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        let n = m.entry(Self::kind(message)).or_insert(0);
        *n += 1;
        self.rebuild.store(true, Ordering::Relaxed);
        let log = *n == 1 || (n.is_power_of_ten());
        (*n, log)
    }

    /// True once after errors were recorded (the viewer rebuilds targets).
    pub fn take_rebuild(&self) -> bool {
        self.rebuild.swap(false, Ordering::Relaxed)
    }

    /// An allocation failed for lack of GPU memory.
    pub fn record_oom(&self, message: &str) {
        let (n, log) = self.record(message);
        self.oom.store(true, Ordering::Relaxed);
        if log {
            log::error!(
                "wgpu: out of GPU memory (seen {n}×): {}",
                Self::kind(message)
            );
        }
    }

    /// True once after an out-of-memory error (the viewer degrades).
    pub fn take_oom(&self) -> bool {
        self.oom.swap(false, Ordering::Relaxed)
    }

    /// An out-of-memory error is waiting (without taking it).
    pub fn oom_pending(&self) -> bool {
        self.oom.load(Ordering::Relaxed)
    }

    /// Treat as out of memory: the memory guard and the degradation tests.
    pub fn simulate_oom(&self) {
        self.oom.store(true, Ordering::Relaxed);
    }

    /// The device was lost (driver reset, GPU gone): the reason.
    pub fn lost(&self) -> Option<String> {
        self.lost.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_lost(&self, why: String) {
        *self.lost.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
    }

    /// Total errors of all kinds.
    pub fn total(&self) -> u64 {
        self.counts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .sum()
    }
}

trait PowerOfTen {
    fn is_power_of_ten(&self) -> bool;
}

impl PowerOfTen for u64 {
    fn is_power_of_ten(&self) -> bool {
        let mut n = *self;
        if n < 10 {
            return false;
        }
        while n.is_multiple_of(10) {
            n /= 10;
        }
        n == 1
    }
}

/// Panic on uncaptured validation errors (debug builds, tests) instead of
/// logging.
pub fn panic_on_errors() -> bool {
    cfg!(debug_assertions)
}

/// Instance options shared by the window and headless paths: wgpu's memory
/// budget thresholds stay off (device and resource creation). They refused
/// to create a device on cards whose small BAR heap is over budget; the
/// [`MemGuard`] replaces them.
pub fn instance_desc(mut desc: wgpu::InstanceDescriptor) -> wgpu::InstanceDescriptor {
    desc.memory_budget_thresholds = wgpu::MemoryBudgetThresholds {
        for_resource_creation: None,
        for_device_loss: None,
    };
    desc
}

// ---------------------------------------------------------------------------
// Memory guard
// ---------------------------------------------------------------------------

/// Our tracked bytes may use at most this share of the guarded heap's
/// budget before the viewer steps quality down (see [`MemGuard`]).
pub const GUARD_PERCENT: u64 = 85;

/// One GPU memory heap as the driver reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heap {
    pub size: u64,
    /// VK_EXT_memory_budget: what this process may use now (if known).
    pub budget: Option<u64>,
    /// VK_EXT_memory_budget: what this process uses now (if known).
    pub usage: Option<u64>,
    pub device_local: bool,
    /// Some memory type of the heap is host-visible (BAR / ReBAR window).
    pub host_visible: bool,
}

/// Our own VRAM guard, replacing wgpu's memory budget thresholds.
///
/// wgpu's thresholds check *every* heap an allocation may land in against
/// the driver's budget. Without ReBAR the host-visible device-local BAR
/// window is ~100–256 MB, shared by the whole desktop and routinely over
/// its budget, so wgpu refused even a 208-byte allocation during device
/// creation (v0.7.3 did not start on a GTX 1050 Ti). The guard instead
/// compares the bytes we track ([`MEM`]) with the largest device-local
/// heap only and never blocks start-up; exceeding it triggers the normal
/// out-of-memory degradation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemGuard {
    /// Index of the guarded heap.
    pub heap: usize,
    pub size: u64,
    /// Budget at start-up (heap size when the driver reports none).
    pub budget: u64,
}

impl MemGuard {
    /// Guard the largest device-local heap. Ties go to the heap that is not
    /// host-visible; small host-visible windows never win against the real
    /// VRAM heap. `None` when no heap is device-local.
    pub fn pick(heaps: &[Heap]) -> Option<MemGuard> {
        let (heap, h) = heaps
            .iter()
            .enumerate()
            .filter(|(_, h)| h.device_local && h.size > 0)
            .max_by_key(|(_, h)| (h.size, !h.host_visible))?;
        let budget = h.budget.filter(|&b| b > 0).unwrap_or(h.size).min(h.size);
        Some(MemGuard {
            heap,
            size: h.size,
            budget,
        })
    }

    /// Bytes we may hold before degrading.
    pub fn limit(&self) -> u64 {
        self.budget / 100 * GUARD_PERCENT
    }

    /// Our tracked allocations (`tracked` bytes) fit under the limit. Never
    /// consulted for device creation – start-up always proceeds.
    pub fn allows(&self, tracked: i64) -> bool {
        tracked <= 0 || (tracked as u64) <= self.limit()
    }

    /// The guard for this adapter, or `None` (no heap information: rely on
    /// the out-of-memory degradation alone).
    pub fn for_adapter(adapter: &wgpu::Adapter) -> Option<MemGuard> {
        let heaps = adapter_heaps(adapter)?;
        let g = MemGuard::pick(&heaps)?;
        log::info!(
            "memory guard: heap {} of {} (device-local), size {:.0} MB, budget {:.0} MB, \
             limit {:.0} MB ({GUARD_PERCENT} %)",
            g.heap,
            heaps.len(),
            mib(g.size as i64),
            mib(g.budget as i64),
            mib(g.limit() as i64)
        );
        Some(g)
    }
}

/// Memory heaps of a Vulkan adapter (sizes, flags and, with
/// VK_EXT_memory_budget, budgets). `None` on other backends.
#[cfg(target_os = "linux")]
fn adapter_heaps(adapter: &wgpu::Adapter) -> Option<Vec<Heap>> {
    use ash::vk;
    // SAFETY: only queries properties of the physical device; nothing is
    // created or destroyed through the hal handle.
    let hal = unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }?;
    let shared = hal.shared_instance();
    let inst = shared.raw_instance();
    let phd = hal.raw_physical_device();
    // SAFETY: valid instance and physical device owned by wgpu.
    let props = unsafe { inst.get_physical_device_memory_properties(phd) };
    let n = props.memory_heap_count as usize;
    let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
    let has_budget = shared.instance_api_version() >= vk::API_VERSION_1_1
        && hal
            .physical_device_capabilities()
            .supports_extension(ash::ext::memory_budget::NAME);
    if has_budget {
        let mut p2 = vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
        // SAFETY: Vulkan 1.1 instance, extension supported by the device.
        unsafe { inst.get_physical_device_memory_properties2(phd, &mut p2) };
    }
    let types = &props.memory_types[..props.memory_type_count as usize];
    Some(
        props.memory_heaps[..n]
            .iter()
            .enumerate()
            .map(|(i, h)| Heap {
                size: h.size,
                budget: has_budget.then_some(budget.heap_budget[i]),
                usage: has_budget.then_some(budget.heap_usage[i]),
                device_local: h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL),
                host_visible: types.iter().any(|t| {
                    t.heap_index as usize == i
                        && t.property_flags
                            .contains(vk::MemoryPropertyFlags::HOST_VISIBLE)
                }),
            })
            .collect(),
    )
}

#[cfg(not(target_os = "linux"))]
fn adapter_heaps(_adapter: &wgpu::Adapter) -> Option<Vec<Heap>> {
    None
}

// ---------------------------------------------------------------------------
// GPU memory registry
// ---------------------------------------------------------------------------

/// Live GPU memory we allocated (created minus destroyed), process-wide.
///
/// Every texture goes through [`TrackedTexture`] and every buffer through
/// [`TrackedBuffer`], so the F3 overlay and the leak test see the truth.
/// A dropped texture is not destroyed at once: it waits in the graveyard
/// until the GPU has finished the last submission that could use it
/// ([`frame_submitted`] / [`collect`]), then `destroy()` frees its memory
/// even if some forgotten reference still holds the handle.
///
/// One process has one device in practice; tests that use the GPU hold a
/// lock, so the process-wide numbers belong to the running test.
pub struct GpuMem {
    textures: AtomicI64,
    texture_bytes: AtomicI64,
    buffers: AtomicI64,
    buffer_bytes: AtomicI64,
    peak: AtomicI64,
    /// Serial of the last submitted frame and of the last one the GPU
    /// finished.
    submitted: AtomicU64,
    completed: AtomicU64,
    graveyard: Mutex<Vec<(u64, wgpu::Texture, u64)>>,
}

pub static MEM: GpuMem = GpuMem {
    textures: AtomicI64::new(0),
    texture_bytes: AtomicI64::new(0),
    buffers: AtomicI64::new(0),
    buffer_bytes: AtomicI64::new(0),
    peak: AtomicI64::new(0),
    submitted: AtomicU64::new(0),
    completed: AtomicU64::new(0),
    graveyard: Mutex::new(Vec::new()),
};

/// A snapshot of [`MEM`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemStats {
    /// Live textures (not yet destroyed, graveyard included).
    pub textures: i64,
    pub texture_bytes: i64,
    pub buffers: i64,
    pub buffer_bytes: i64,
    /// Highest `texture_bytes + buffer_bytes` since the last reset.
    pub peak: i64,
    /// Textures waiting for the GPU before they are destroyed.
    pub graveyard: usize,
}

impl MemStats {
    pub fn bytes(&self) -> i64 {
        self.texture_bytes + self.buffer_bytes
    }
}

pub fn mib(bytes: i64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

impl GpuMem {
    pub fn stats(&self) -> MemStats {
        MemStats {
            textures: self.textures.load(Ordering::Relaxed),
            texture_bytes: self.texture_bytes.load(Ordering::Relaxed),
            buffers: self.buffers.load(Ordering::Relaxed),
            buffer_bytes: self.buffer_bytes.load(Ordering::Relaxed),
            peak: self.peak.load(Ordering::Relaxed),
            graveyard: self.graveyard.lock().map(|g| g.len()).unwrap_or(0),
        }
    }

    /// Start a new peak measurement at the current level.
    pub fn reset_peak(&self) {
        let now =
            self.texture_bytes.load(Ordering::Relaxed) + self.buffer_bytes.load(Ordering::Relaxed);
        self.peak.store(now, Ordering::Relaxed);
    }

    fn bump_peak(&self) {
        let now =
            self.texture_bytes.load(Ordering::Relaxed) + self.buffer_bytes.load(Ordering::Relaxed);
        self.peak.fetch_max(now, Ordering::Relaxed);
    }

    fn add_texture(&self, bytes: u64) {
        self.textures.fetch_add(1, Ordering::Relaxed);
        self.texture_bytes
            .fetch_add(bytes as i64, Ordering::Relaxed);
        self.bump_peak();
    }

    fn add_buffer(&self, bytes: u64) {
        self.buffers.fetch_add(1, Ordering::Relaxed);
        self.buffer_bytes.fetch_add(bytes as i64, Ordering::Relaxed);
        self.bump_peak();
    }

    fn sub_buffer(&self, bytes: u64) {
        self.buffers.fetch_sub(1, Ordering::Relaxed);
        self.buffer_bytes.fetch_sub(bytes as i64, Ordering::Relaxed);
    }

    /// Destroy graveyard textures whose last possible use the GPU finished
    /// (`all`: every one – the caller has waited for the GPU).
    fn sweep(&self, all: bool) {
        let done = self.completed.load(Ordering::Acquire);
        let dead: Vec<(u64, wgpu::Texture, u64)> = {
            let mut g = self.graveyard.lock().unwrap_or_else(|e| e.into_inner());
            if all {
                std::mem::take(&mut *g)
            } else {
                let (dead, keep) = std::mem::take(&mut *g)
                    .into_iter()
                    .partition(|(tag, _, _)| *tag <= done);
                *g = keep;
                dead
            }
        };
        for (_, tex, bytes) in dead {
            tex.destroy();
            self.textures.fetch_sub(1, Ordering::Relaxed);
            self.texture_bytes
                .fetch_sub(bytes as i64, Ordering::Relaxed);
        }
    }
}

/// Bytes per texel of the formats we create.
pub fn texel_bytes(format: wgpu::TextureFormat) -> u64 {
    format.block_copy_size(None).unwrap_or(4) as u64
}

/// Create a texture that is counted in [`MEM`] and destroyed (after the
/// GPU is done with it) when dropped.
pub fn create_texture(device: &wgpu::Device, desc: &wgpu::TextureDescriptor) -> TrackedTexture {
    let tex = device.create_texture(desc);
    let s = desc.size;
    let bytes = s.width as u64
        * s.height as u64
        * s.depth_or_array_layers as u64
        * texel_bytes(desc.format)
        * desc.sample_count as u64;
    // Mip chains: at most a third more.
    let bytes = if desc.mip_level_count > 1 {
        bytes * 4 / 3
    } else {
        bytes
    };
    MEM.add_texture(bytes);
    TrackedTexture {
        tex: Some(tex),
        bytes,
    }
}

/// A texture owned by us; see [`GpuMem`].
pub struct TrackedTexture {
    tex: Option<wgpu::Texture>,
    bytes: u64,
}

impl TrackedTexture {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl std::ops::Deref for TrackedTexture {
    type Target = wgpu::Texture;
    fn deref(&self) -> &wgpu::Texture {
        self.tex.as_ref().expect("texture present until drop")
    }
}

impl Drop for TrackedTexture {
    fn drop(&mut self) {
        if let Some(tex) = self.tex.take() {
            let tag = MEM.submitted.load(Ordering::Acquire);
            MEM.graveyard
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((tag, tex, self.bytes));
        }
    }
}

/// A buffer counted in [`MEM`] (freed by wgpu when its last user drops).
pub struct TrackedBuffer {
    buf: wgpu::Buffer,
    bytes: u64,
}

impl std::ops::Deref for TrackedBuffer {
    type Target = wgpu::Buffer;
    fn deref(&self) -> &wgpu::Buffer {
        &self.buf
    }
}

impl Drop for TrackedBuffer {
    fn drop(&mut self) {
        MEM.sub_buffer(self.bytes);
    }
}

pub fn create_buffer(device: &wgpu::Device, desc: &wgpu::BufferDescriptor) -> TrackedBuffer {
    let buf = device.create_buffer(desc);
    MEM.add_buffer(desc.size);
    TrackedBuffer {
        buf,
        bytes: desc.size,
    }
}

/// Call right after each `queue.submit` of a frame: tags the submission,
/// and destroys graveyard textures the GPU has finished with (a
/// non-blocking poll runs the completion callbacks).
pub fn frame_submitted(device: &wgpu::Device, queue: &wgpu::Queue) {
    let serial = MEM.submitted.fetch_add(1, Ordering::AcqRel) + 1;
    queue.on_submitted_work_done(move || {
        MEM.completed.fetch_max(serial, Ordering::AcqRel);
    });
    let _ = device.poll(wgpu::PollType::Poll);
    MEM.sweep(false);
}

/// Wait for the GPU and destroy every texture in the graveyard (out of
/// memory recovery, tests, shutdown).
pub fn collect(device: &wgpu::Device, queue: &wgpu::Queue) {
    queue.submit([]);
    frame_submitted(device, queue);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    MEM.sweep(true);
}

pub struct GpuCtx {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    pub timestamps: bool,
    pub errors: Arc<GpuErrors>,
    /// Our VRAM guard (largest device-local heap), if the backend tells.
    pub guard: Option<MemGuard>,
    /// Reduced mode and why (adapter limits, software renderer): half
    /// render scale, no bloom, no trails, fewer particles.
    pub reduced: Option<String>,
}

/// `request_device` failed for lack of memory (any wording the backends use).
fn is_memory_error(e: &wgpu::RequestDeviceError) -> bool {
    let s = format!("{e} {e:?}").to_ascii_lowercase();
    s.contains("memory") || s.contains("oom")
}

impl GpuCtx {
    /// Open a device on the first usable adapter of the fallback chain
    /// ([`crate::adapter`]); every rejected adapter is logged with the
    /// reason. `window`: rendering into a window (software adapters run in
    /// reduced mode there).
    pub fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        window: bool,
    ) -> Result<GpuCtx> {
        let mut tried = Vec::new();
        for c in crate::adapter::candidates(&instance, surface, window) {
            let title = c.title();
            let reduced = match &c.verdict {
                crate::adapter::Verdict::Rejected(r) => {
                    log::info!("adapter {title}: rejected – {r}");
                    tried.push(format!("{title}: {r}"));
                    continue;
                }
                crate::adapter::Verdict::Reduced(r) => Some(r.clone()),
                crate::adapter::Verdict::Full => None,
            };
            match Self::open(&c.adapter) {
                Ok((device, queue)) => {
                    return Ok(Self::finish(instance, c.adapter, device, queue, reduced));
                }
                Err(e) => {
                    log::warn!("adapter {title}: cannot open a device – {e:#}");
                    tried.push(format!("{title}: {e:#}"));
                }
            }
        }
        // Last resort: the platform's software adapter (WARP on Windows),
        // whether or not it was enumerated.
        match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: true,
            compatible_surface: surface,
            apply_limit_buckets: false,
        })) {
            Ok(adapter) => {
                let title = crate::adapter::title(&adapter.get_info());
                match Self::open(&adapter) {
                    Ok((device, queue)) => {
                        let reduced = window.then(|| format!("software renderer ({title})"));
                        return Ok(Self::finish(instance, adapter, device, queue, reduced));
                    }
                    Err(e) => {
                        log::warn!("fallback adapter {title}: cannot open a device – {e:#}");
                        tried.push(format!("fallback {title}: {e:#}"));
                    }
                }
            }
            Err(e) => {
                log::info!("no fallback (software) adapter: {e}");
                tried.push(format!("software fallback: {e}"));
            }
        }
        if tried.is_empty() {
            tried.push("no adapter found on any backend".into());
        }
        Err(anyhow!(
            "no usable GPU adapter. Tried:\n  - {}",
            tried.join("\n  - ")
        ))
    }

    /// Request the device: the default limits when the adapter has them
    /// (else its own), optional timestamps; one retry with the smallest
    /// limits when the first attempt runs out of memory.
    fn open(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue)> {
        let timestamps = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let mut features = wgpu::Features::empty();
        if timestamps {
            features |= wgpu::Features::TIMESTAMP_QUERY;
        }
        let full = wgpu::DeviceDescriptor {
            label: Some("bitfrost"),
            required_features: features,
            required_limits: crate::adapter::wanted_limits(&adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        };
        match pollster::block_on(adapter.request_device(&full)) {
            Ok(dq) => Ok(dq),
            Err(e) if is_memory_error(&e) => {
                // Retry once with the smallest limits, no optional features
                // and memory-saving allocation; only then give up.
                log::warn!("request_device failed ({e}); retrying once with minimal limits");
                let minimal = wgpu::DeviceDescriptor {
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    ..full
                };
                pollster::block_on(adapter.request_device(&minimal)).map_err(|e2| {
                    anyhow!(
                        "the GPU has not enough free memory to start ({e2}; first attempt: {e}). \
                         Close other GPU-heavy programs (browser, OBS, games) and try again."
                    )
                })
            }
            Err(e) => Err(e).context("request_device"),
        }
    }

    fn finish(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        reduced: Option<String>,
    ) -> GpuCtx {
        let info = adapter.get_info();
        log::info!("adapter: {}", crate::adapter::title(&info));
        if let Some(r) = &reduced {
            log::warn!("reduced mode: {r}");
        }
        let timestamps = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let timestamps = timestamps && device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let guard = MemGuard::for_adapter(&adapter);
        if guard.is_none() {
            log::info!(
                "memory guard: no heap information on this backend, relying on \
                 out-of-memory degradation"
            );
        }
        let errors = Arc::new(GpuErrors::default());
        let sink = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e| {
            let msg = format!("{e}");
            if matches!(e, wgpu::Error::OutOfMemory { .. }) {
                sink.record_oom(&msg);
                return;
            }
            if panic_on_errors() {
                panic!("wgpu error (debug builds and tests panic): {msg}");
            }
            let (n, log) = sink.record(&msg);
            if log && n == 1 {
                log::error!("wgpu error: {msg}");
            } else if log {
                log::error!("wgpu error seen {n} times: {}", GpuErrors::kind(&msg));
            }
        }));
        let lost = errors.clone();
        device.set_device_lost_callback(move |reason, msg| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                log::error!("GPU device lost ({reason:?}): {msg}");
                lost.set_lost(format!("{reason:?}: {msg}"));
            }
        });
        GpuCtx {
            instance,
            adapter,
            device,
            queue,
            info,
            timestamps,
            errors,
            guard,
            reduced,
        }
    }

    pub fn headless() -> Result<GpuCtx> {
        let instance = wgpu::Instance::new(instance_desc(
            wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
        ));
        GpuCtx::new(instance, None, false)
    }

    pub fn is_software(&self) -> bool {
        self.info.device_type == wgpu::DeviceType::Cpu
    }
}

pub fn uniform_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub fn storage_entry(
    binding: u32,
    vis: wgpu::ShaderStages,
    read_only: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub fn texture_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub fn sampler_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub fn layout(
    device: &wgpu::Device,
    label: &str,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    })
}

pub fn bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    resources: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry<'_>> = resources
        .iter()
        .enumerate()
        .map(|(i, r)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: r.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

pub fn shader(device: &wgpu::Device, label: &str, src: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    })
}

/// Crossfade: `src · c + dst · (1 − c)` with the pass's blend constant c.
pub const CONSTANT_MIX: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::OneMinusConstant,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::OneMinusConstant,
        operation: wgpu::BlendOperation::Add,
    },
};

pub const ADDITIVE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

pub struct PipeDesc<'a> {
    pub label: &'a str,
    pub layout: &'a wgpu::PipelineLayout,
    pub module: &'a wgpu::ShaderModule,
    pub vs: &'a str,
    pub fs: &'a str,
    pub format: wgpu::TextureFormat,
    pub blend: Option<wgpu::BlendState>,
    pub topology: wgpu::PrimitiveTopology,
}

pub fn render_pipeline(device: &wgpu::Device, d: PipeDesc<'_>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(d.label),
        layout: Some(d.layout),
        vertex: wgpu::VertexState {
            module: d.module,
            entry_point: Some(d.vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: d.topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: d.module,
            entry_point: Some(d.fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: d.format,
                blend: d.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub fn compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entry: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub fn pipeline_layout(
    device: &wgpu::Device,
    label: &str,
    groups: &[Option<&wgpu::BindGroupLayout>],
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: groups,
        immediate_size: 0,
    })
}

pub fn storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> TrackedBuffer {
    create_buffer(
        device,
        &wgpu::BufferDescriptor {
            label: Some(label),
            size: size.max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        },
    )
}

pub fn uniform_buffer(device: &wgpu::Device, label: &str, size: u64) -> TrackedBuffer {
    create_buffer(
        device,
        &wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        },
    )
}

pub fn hdr_texture(
    device: &wgpu::Device,
    label: &str,
    w: u32,
    h: u32,
) -> (TrackedTexture, wgpu::TextureView) {
    let tex = create_texture(
        device,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some(&format!("{label} view")),
        ..Default::default()
    });
    (tex, view)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    /// Heaps of the GTX 1050 Ti that v0.7.3 refused to start on: the small
    /// device-local + host-visible BAR window is at 150 % of its size.
    fn gtx_1050_ti() -> Vec<Heap> {
        vec![
            Heap {
                size: 4096 * MB,
                budget: Some(3700 * MB),
                usage: Some(300 * MB),
                device_local: true,
                host_visible: false,
            },
            Heap {
                size: 16384 * MB,
                budget: Some(12000 * MB),
                usage: Some(100 * MB),
                device_local: false,
                host_visible: true,
            },
            Heap {
                size: 100 * MB,
                budget: Some(60 * MB),
                usage: Some(150 * MB),
                device_local: true,
                host_visible: true,
            },
        ]
    }

    #[test]
    fn guard_uses_the_vram_heap_and_allows_startup() {
        let g = MemGuard::pick(&gtx_1050_ti()).expect("a device-local heap");
        assert_eq!(
            g.heap, 0,
            "guard must use the 4 GB heap, not the BAR window"
        );
        assert_eq!(g.size, 4096 * MB);
        assert_eq!(g.budget, 3700 * MB);
        // Start-up: nothing tracked yet, a 208-byte allocation must pass
        // although heap 2 is far over its budget.
        assert!(g.allows(0));
        assert!(g.allows(208));
        // A 2×2 grid at 1440p (peak ~230 MB) is fine; 4 GB is not.
        assert!(g.allows((230 * MB) as i64));
        assert!(!g.allows((4096 * MB) as i64));
        assert_eq!(g.limit(), 3700 * MB / 100 * GUARD_PERCENT);
    }

    #[test]
    fn guard_without_heap_info_or_budget() {
        assert_eq!(MemGuard::pick(&[]), None);
        let host_only = [Heap {
            size: 8192 * MB,
            budget: None,
            usage: None,
            device_local: false,
            host_visible: true,
        }];
        assert_eq!(MemGuard::pick(&host_only), None);
        // No VK_EXT_memory_budget: the heap size is the budget.
        let mut heaps = gtx_1050_ti();
        for h in &mut heaps {
            h.budget = None;
        }
        let g = MemGuard::pick(&heaps).unwrap();
        assert_eq!((g.heap, g.budget), (0, 4096 * MB));
        // Same size: prefer the heap that is not host-visible (ReBAR).
        let rebar = [
            Heap {
                host_visible: true,
                ..heaps[0]
            },
            Heap {
                host_visible: false,
                ..heaps[0]
            },
        ];
        assert_eq!(MemGuard::pick(&rebar).unwrap().heap, 1);
    }

    #[test]
    fn errors_are_counted_per_kind_and_logged_sparsely() {
        let e = GpuErrors::default();
        let a = "Validation Error\n  In a pass parameter: TextureView with 'panel 1 trail0 view' label is invalid";
        assert_eq!(e.record(a), (1, true));
        assert!(e.take_rebuild());
        assert!(!e.take_rebuild(), "rebuild is requested once");
        for n in 2..=9 {
            assert_eq!(e.record(a), (n, false));
        }
        assert_eq!(e.record(a), (10, true));
        // Same first line with other numbers: the same kind.
        assert_eq!(
            GpuErrors::kind("Texture 1280x720 too big"),
            GpuErrors::kind("Texture 333x217 too big")
        );
        // wgpu puts "Validation Error" first: the cause decides the kind,
        // labels with sizes do not.
        let view = |l: &str| {
            format!(
                "Validation Error\n\nCaused by:\n  In Texture::create_view, label = '{l}'\n    x"
            )
        };
        assert_eq!(
            GpuErrors::kind(&view("panel 1 trail0 2560x1368 view")),
            GpuErrors::kind(&view("panel 3 scene 640x360 view"))
        );
        assert_ne!(
            GpuErrors::kind(&view("a")),
            GpuErrors::kind("Validation Error\n\nCaused by:\n  In Queue::submit\n")
        );
        assert_eq!(e.record("Out of memory").0, 1);
        assert_eq!(e.total(), 11);
    }
}
