//! `bitfrost diag`: version, OS, every GPU adapter with backend, driver,
//! features and limits, which one the viewer would choose and why, the
//! addresses and gateway of this host from the system, the sound devices
//! and a check of the built-in files. On Windows run it as
//! `bitfrost-console.exe diag` to see the output.

use std::time::Instant;

use anyhow::Result;
use bitfrost_view::adapter::{self, Verdict};

fn os_version() -> String {
    #[cfg(target_os = "linux")]
    {
        let pretty = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        });
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|k| k.trim().to_string())
            .unwrap_or_default();
        format!(
            "{} (kernel {kernel})",
            pretty.unwrap_or_else(|| "Linux".into())
        )
    }
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Windows".into())
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        std::env::consts::OS.to_string()
    }
}

/// The limits that matter for the scenes, in one line.
fn limits_line(l: &wgpu::Limits) -> String {
    format!(
        "texture 2D {}, storage buffers/stage {}, storage binding {} MB, buffer {} MB, \
         bind groups {}, workgroup invocations {}",
        l.max_texture_dimension_2d,
        l.max_storage_buffers_per_shader_stage,
        l.max_storage_buffer_binding_size >> 20,
        l.max_buffer_size >> 20,
        l.max_bind_groups,
        l.max_compute_invocations_per_workgroup
    )
}

fn features_line(f: wgpu::Features) -> String {
    let names: Vec<String> = f.iter_names().map(|(n, _)| n.to_string()).collect();
    if names.is_empty() {
        "none".into()
    } else if names.len() > 12 {
        format!("{} … ({} in all)", names[..12].join(" "), names.len())
    } else {
        names.join(" ")
    }
}

pub fn run() -> Result<()> {
    println!("Bitfrost {}", bitfrost_view::VERSION);
    println!(
        "OS:        {} ({} {})",
        os_version(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!(
        "log file:  {}",
        crate::fatal::log_path().map_or("(none)".into(), |p| p.display().to_string())
    );
    println!(
        "config:    {}",
        match crate::config::default_path() {
            Some(p) if p.exists() => format!("{} (present)", p.display()),
            Some(p) => format!("{} (none – defaults are used)", p.display()),
            None => "no config directory".into(),
        }
    );
    let (n_as, r4, r6) = bitfrost_core::asn::size();
    println!(
        "asn:       snapshot {} – {n_as} AS, {r4} IPv4 / {r6} IPv6 ranges ({})",
        bitfrost_core::asn::snapshot_date(),
        bitfrost_core::asn::ATTRIBUTION
    );
    if let Ok(b) = std::env::var("WGPU_BACKEND") {
        println!("WGPU_BACKEND={b} limits the backends");
    }
    println!();
    println!("GPU adapters, in the order the viewer tries them:");
    let instance = wgpu::Instance::new(bitfrost_view::gpu::instance_desc(
        wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
    ));
    let cands = adapter::candidates(&instance, None, true);
    if cands.is_empty() {
        println!("  none found on any backend");
    }
    let mut chosen = None;
    for (i, c) in cands.iter().enumerate() {
        println!("  {}. {}", i + 1, c.title());
        println!("     verdict:  {}", c.verdict.describe());
        let dl = c.adapter.get_downlevel_capabilities();
        println!(
            "     shader:   {:?}, compute {}, vertex storage {}",
            dl.shader_model,
            dl.flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS),
            dl.flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
        );
        println!("     limits:   {}", limits_line(&c.adapter.limits()));
        println!("     features: {}", features_line(c.adapter.features()));
        if chosen.is_none() && c.verdict.usable() {
            chosen = Some(i);
        }
    }
    println!();
    match chosen {
        Some(i) => {
            let c = &cands[i];
            let why = match &c.verdict {
                Verdict::Reduced(r) => format!(" in reduced mode ({r})"),
                _ => String::new(),
            };
            let skipped = cands[..i].len();
            println!(
                "Would choose: {}{why} – the first usable adapter of the fallback order{}.",
                c.title(),
                if skipped > 0 {
                    format!(" ({skipped} before it rejected)")
                } else {
                    String::new()
                }
            );
        }
        None => println!(
            "Would choose: none of them – the viewer then asks for the platform's software \
             adapter (WARP on Windows)."
        ),
    }
    println!(
        "Fallback order: {}",
        if cfg!(windows) {
            "Direct3D 12, Vulkan, OpenGL, then Direct3D 12 WARP (software)"
        } else {
            "Vulkan, OpenGL, then a software adapter (lavapipe / llvmpipe)"
        }
    );
    drop(cands);
    let t = Instant::now();
    let ctx = match bitfrost_view::gpu::GpuCtx::new(instance, None, true) {
        Ok(ctx) => {
            println!(
                "Device:    opened on {} in {:.0} ms{}",
                adapter::title(&ctx.info),
                t.elapsed().as_secs_f64() * 1e3,
                ctx.reduced
                    .as_ref()
                    .map(|r| format!(" – reduced mode: {r}"))
                    .unwrap_or_default()
            );
            Some(ctx)
        }
        Err(e) => {
            println!("Device:    cannot be opened: {e:#}");
            None
        }
    };
    println!();
    println!("This host (from the operating system, not from traffic):");
    let ids = crate::netid::system_identities();
    for l in crate::netid::diag_lines(&ids) {
        println!("{l}");
    }
    println!();
    println!("Capture mode (live capture; the HUD shows the mode in effect):");
    let capture = crate::config::load(None)
        .map(|c| c.watch.capture)
        .unwrap_or_default();
    for l in crate::netid::mode_lines(&capture, &ids, &crate::netid::addressless()) {
        println!("{l}");
    }
    println!();
    println!("Sound:");
    match bitfrost_audio::Audio::devices() {
        Ok(lines) => {
            for l in lines {
                println!("  {l}");
            }
        }
        Err(e) => println!("  {e} (the viewer runs muted)"),
    }
    println!();
    println!("Built-in files (compiled into the executable, nothing is read from the working directory):");
    let mut bad = 0;
    for (name, r) in bitfrost_view::diag::asset_checks(ctx.as_ref().map(|c| &c.device)) {
        match r {
            Ok(s) => println!("  ok    {name}: {s}"),
            Err(e) => {
                bad += 1;
                println!("  FAIL  {name}: {e}");
            }
        }
    }
    println!();
    match (&ctx, bad) {
        (Some(_), 0) => println!("Result: ready."),
        (None, _) => println!(
            "Result: no GPU device – the window cannot open. Update the graphics driver or \
             enable 3D acceleration (virtual machine)."
        ),
        (_, n) => println!("Result: {n} check(s) failed."),
    }
    if ctx.is_none() || bad > 0 {
        anyhow::bail!("diag found problems (see above)");
    }
    Ok(())
}
