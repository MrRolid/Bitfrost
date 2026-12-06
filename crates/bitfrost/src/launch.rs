//! The launcher menu's side in the program: starting the chosen mode,
//! listing interfaces for the live picker and saving the Settings page.

use anyhow::Result;
use bitfrost_probe::Feed;
use bitfrost_probe::synth::DemoOptions;
use bitfrost_view::menu::{IfaceRow, LaunchReq, Launcher, UiSettings};

use crate::{cmd, config};

pub struct AppLauncher {
    pub watch: bitfrost_core::watch::WatchConfig,
    pub snaplen: u32,
    pub promisc: bool,
    /// Seed, intensity and traffic of a demo started from the menu.
    pub demo: DemoOptions,
}

impl Launcher for AppLauncher {
    fn launch(&mut self, req: &LaunchReq) -> Result<Feed> {
        match req {
            LaunchReq::Demo(p) => Ok(bitfrost_probe::synth::spawn_demo(&DemoOptions {
                profile: *p,
                scan: false,
                ..self.demo
            })),
            LaunchReq::Live(iface) => cmd::start_capture(
                std::slice::from_ref(iface),
                self.snaplen,
                self.promisc,
                self.watch.clone(),
            ),
            LaunchReq::Replay(path) => bitfrost_probe::replay::spawn_replay(
                path,
                bitfrost_probe::replay::ReplayOptions {
                    speed: 1.0,
                    watch: self.watch.clone(),
                    ..Default::default()
                },
            ),
        }
    }

    fn interfaces(&self) -> Vec<IfaceRow> {
        interfaces()
    }

    fn save_settings(&mut self, s: &UiSettings) -> Result<()> {
        let p = config::save_settings(s)?;
        log::info!("settings saved to {}", p.display());
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn interfaces() -> Vec<IfaceRow> {
    use bitfrost_probe::sysinfo;
    let def = sysinfo::default_route_iface();
    let mut v: Vec<IfaceRow> = sysinfo::interfaces()
        .into_iter()
        .map(|i| {
            let state = match (i.up, i.carrier) {
                (false, _) => "down",
                (true, Some(false)) => "no link",
                _ => "up",
            };
            let addrs: Vec<String> = i.addrs.iter().map(|a| a.to_string()).collect();
            let mut detail = format!("{} · {state}", i.kind_label());
            if let Some(s) = i.speed_mbps {
                detail.push_str(&format!(" · {s} Mb/s"));
            }
            if !addrs.is_empty() {
                detail.push_str(&format!(" · {}", addrs.join(" ")));
            }
            IfaceRow {
                default_route: def.as_deref() == Some(i.name.as_str()),
                name: i.name,
                detail,
            }
        })
        .collect();
    // The default route first, then the others as the system lists them.
    v.sort_by_key(|r| !r.default_route);
    v
}

#[cfg(not(target_os = "linux"))]
fn interfaces() -> Vec<IfaceRow> {
    Vec::new()
}
