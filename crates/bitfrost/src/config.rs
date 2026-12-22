//! Config file (SPEC 9.2). Read so far: `[general] language`, `[privacy]`,
//! `[audio]`, `[watch]`, `[capture]`, `[kiosk]` and `[layout]` (with `[[source]]` ids as names for the panes;
//! the viewer reloads `[layout]` while running). Other source settings
//! belong to later milestones and are ignored here.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use bitfrost_audio::{AudioSettings, Scale};
use bitfrost_core::promo::{PromoConfig, PromoDomains, PromoIp};
use bitfrost_core::watch::{Detector, WatchConfig};
use bitfrost_view::i18n::Lang;
use bitfrost_view::kiosk::KioskConfig;
use bitfrost_view::panel::{LayoutConfig, parse_layout};
use bitfrost_view::ui::Privacy;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub audio: AudioSettings,
    pub language: Option<Lang>,
    pub privacy: Option<Privacy>,
    pub promo: PromoConfig,
    /// `[layout]`, None when the file has none.
    pub layout: Option<LayoutConfig>,
    /// `[watch]`: the anomaly detectors.
    pub watch: WatchConfig,
    /// The file it was read from (watched for `[layout]` changes).
    pub path: Option<PathBuf>,
    /// `[devices]`: the user's names by MAC.
    pub devices: Vec<([u8; 6], String)>,
    /// `[view] quality`.
    pub quality: Option<QualityChoice>,
    /// From the launcher's `settings.toml`: the start mode and the last
    /// demo profile.
    pub start: bitfrost_view::menu::StartMode,
    pub profile: Option<bitfrost_probe::synth::DemoProfile>,
    /// `[kiosk]`: the scene rotation of kiosk mode.
    pub kiosk: KioskConfig,
    /// `settings.toml` had a `[kiosk]` (saved from the Kiosk page).
    pub kiosk_set: bool,
    /// `settings.toml` had a detector list (saved from the Detectors page).
    pub detectors_set: bool,
}

/// `[view] quality` / `--quality`: automatic or a fixed preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityChoice {
    Auto,
    Fixed(bitfrost_view::quality::Preset),
}

impl QualityChoice {
    pub fn parse(s: &str) -> Option<QualityChoice> {
        if s.trim().eq_ignore_ascii_case("auto") {
            return Some(QualityChoice::Auto);
        }
        bitfrost_view::quality::Preset::parse(s).map(QualityChoice::Fixed)
    }

    pub fn fixed(self) -> Option<bitfrost_view::quality::Preset> {
        match self {
            QualityChoice::Auto => None,
            QualityChoice::Fixed(p) => Some(p),
        }
    }
}

/// `settings.toml` beside the config file: written by the launcher menu's
/// Settings page. Its values override `bitfrost.toml`; the command line
/// overrides both.
pub fn settings_path() -> Option<PathBuf> {
    Some(config_base()?.join("bitfrost").join("settings.toml"))
}

/// The launcher's saved settings (every field optional).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuSettings {
    pub lang: Option<Lang>,
    pub privacy: Option<Privacy>,
    pub scheme: Option<bitfrost_audio::Scheme>,
    pub volume: Option<f32>,
    pub quality: Option<QualityChoice>,
    pub layout: Option<bitfrost_view::panel::Preset>,
    pub start: Option<bitfrost_view::menu::StartMode>,
    pub profile: Option<bitfrost_probe::synth::DemoProfile>,
    /// `[kiosk]` as saved from the Kiosk page (only once changed there).
    pub kiosk: Option<toml::Table>,
    /// `[watch] disable` as saved from the Detectors page (only once
    /// changed there).
    pub detectors_off: Option<Vec<Detector>>,
}

/// Read `settings.toml`; a bad value is skipped with a warning (the file
/// is written by the program, a damaged one must not stop the start).
pub fn parse_settings(text: &str) -> MenuSettings {
    let mut s = MenuSettings::default();
    let root: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            log::warn!("settings.toml is not valid TOML ({e}) – ignored");
            return s;
        }
    };
    for (k, v) in &root {
        if k == "kiosk" {
            // Checked here, applied over the config's `[kiosk]` later.
            let mut t = toml::Table::new();
            t.insert(k.clone(), v.clone());
            match parse_kiosk(&t) {
                Ok(_) => s.kiosk = Some(t),
                Err(e) => log::warn!("settings.toml: ignored [kiosk]: {e:#}"),
            }
            continue;
        }
        if k == "watch" {
            let list = v.get("disable").and_then(|l| l.as_array()).map(|l| {
                l.iter()
                    .filter_map(|x| x.as_str().and_then(Detector::from_key))
                    .collect::<Vec<_>>()
            });
            match list {
                Some(l) => s.detectors_off = Some(l),
                None => log::warn!("settings.toml: ignored [watch]"),
            }
            continue;
        }
        let text = v.as_str().map(str::to_string);
        let ok = match (k.as_str(), &text) {
            ("language", Some(t)) => Lang::parse(t).map(|x| s.lang = Some(x)).is_some(),
            ("privacy", Some(t)) => Privacy::parse(t).map(|x| s.privacy = Some(x)).is_some(),
            ("sound_scheme", Some(t)) => bitfrost_audio::Scheme::parse(t)
                .map(|x| s.scheme = Some(x))
                .is_some(),
            ("volume", _) => v
                .as_float()
                .or_else(|| v.as_integer().map(|i| i as f64))
                .filter(|f| (0.0..=1.0).contains(f))
                .map(|f| s.volume = Some(f as f32))
                .is_some(),
            ("quality", Some(t)) => QualityChoice::parse(t).map(|x| s.quality = Some(x)).is_some(),
            ("layout", Some(t)) => bitfrost_view::panel::Preset::parse(t)
                .map(|x| s.layout = Some(x))
                .is_some(),
            ("start", Some(t)) => bitfrost_view::menu::StartMode::parse(t)
                .map(|x| s.start = Some(x))
                .is_some(),
            ("demo_profile", Some(t)) => match t.as_str() {
                "home" => {
                    s.profile = Some(bitfrost_probe::synth::DemoProfile::Home);
                    true
                }
                "office" => {
                    s.profile = Some(bitfrost_probe::synth::DemoProfile::Office);
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if !ok {
            log::warn!("settings.toml: ignored {k} = {v:?}");
        }
    }
    s
}

/// The saved settings. The language is written only when it was chosen:
/// one taken from the system locale must follow a later change of it.
pub fn format_settings(s: &bitfrost_view::menu::UiSettings) -> String {
    let quality = s.quality.map_or("auto", |q| q.id());
    let language = if s.lang_set {
        format!("language = \"{}\"\n", s.lang.code())
    } else {
        String::new()
    };
    let kiosk = if s.kiosk_set {
        let k = &s.kiosk;
        let list: Vec<String> = k.playlist.iter().map(|p| format!("\"{}\"", p.id())).collect();
        format!(
            "\n[kiosk]\nplaylist = [{}]\ndwell = {}\nanomaly_hold = {}\n\
             director_camera = {}\nquiet_hours = \"{}\"\nquiet_brightness = {:.2}\n",
            list.join(", "),
            k.dwell_s,
            k.anomaly_hold_s,
            k.director_camera,
            bitfrost_view::kiosk::quiet_text(k.quiet_hours),
            k.quiet_brightness,
        )
    } else {
        String::new()
    };
    let watch = if s.detectors_set {
        let list: Vec<String> = s
            .detectors_off
            .iter()
            .map(|d| format!("\"{}\"", d.key()))
            .collect();
        format!("\n[watch]\ndisable = [{}]\n", list.join(", "))
    } else {
        String::new()
    };
    format!(
        "# Saved by the Bitfrost launcher menu (Settings). Overrides bitfrost.toml;\n\
         # command-line options override both. Delete the file to go back.\n\
         {language}privacy = \"{}\"\nsound_scheme = \"{}\"\nvolume = {:.1}\n\
         quality = \"{}\"\nlayout = \"{}\"\nstart = \"{}\"\ndemo_profile = \"{}\"\n{kiosk}{watch}",
        s.privacy.id(),
        s.scheme.id(),
        s.volume,
        quality,
        s.layout.id(),
        s.start.id(),
        bitfrost_view::menu::profile_id(s.profile),
    )
}

pub fn load_settings() -> MenuSettings {
    let Some(p) = settings_path() else {
        return MenuSettings::default();
    };
    match std::fs::read_to_string(&p) {
        Ok(t) => parse_settings(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => MenuSettings::default(),
        Err(e) => {
            log::warn!("cannot read {}: {e}", p.display());
            MenuSettings::default()
        }
    }
}

/// Write `settings.toml` (temporary file + rename).
pub fn save_settings(s: &bitfrost_view::menu::UiSettings) -> Result<PathBuf> {
    let p = settings_path().context("no config directory (HOME / APPDATA not set)")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).with_context(|| format!("cannot create {}", d.display()))?;
    }
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, format_settings(s))
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, &p).with_context(|| format!("cannot write {}", p.display()))?;
    Ok(p)
}

impl Config {
    /// Overlay the launcher's saved settings.
    pub fn apply_settings(&mut self, s: &MenuSettings) {
        if let Some(l) = s.lang {
            self.language = Some(l);
        }
        if let Some(p) = s.privacy {
            self.privacy = Some(p);
        }
        if let Some(sc) = s.scheme {
            self.audio.scheme = sc;
        }
        if let Some(v) = s.volume {
            self.audio.volume = v;
        }
        if let Some(q) = s.quality {
            self.quality = Some(q);
        }
        if let Some(l) = s.layout {
            let mut lc = self.layout.clone().unwrap_or_default();
            lc.preset = l;
            self.layout = Some(lc);
        }
        if let Some(m) = s.start {
            self.start = m;
        }
        if s.profile.is_some() {
            self.profile = s.profile;
        }
        if let Some(off) = &s.detectors_off {
            self.watch.disabled = off.clone();
            self.watch.ret.enabled = !off.contains(&Detector::Return);
            self.detectors_set = true;
        }
        if let Some(t) = &s.kiosk {
            // Checked when read; a key it does not name keeps the config's.
            if let Ok(k) = parse_kiosk_over(t, self.kiosk.clone()) {
                self.kiosk = k;
                self.kiosk_set = true;
            }
        }
    }

    /// The detectors that are off (`[watch] disable`, `[watch.return]
    /// enabled`, the Detectors page).
    pub fn detectors_off(&self) -> Vec<Detector> {
        let mut off = self.watch.disabled.clone();
        if !self.watch.ret.enabled && !off.contains(&Detector::Return) {
            off.push(Detector::Return);
        }
        off
    }

    /// Put the `[devices]` names into the process-wide name table.
    pub fn apply_device_names(&self) {
        for (mac, name) in &self.devices {
            bitfrost_core::devnames::set(*mac, name, bitfrost_core::devnames::Origin::Config);
        }
    }
}

/// The project's name before the rename to Bitfrost: a config left in the
/// old directory is still read (with a warning) until the user moves it.
/// This is the only place in the code that spells the old name.
const LEGACY_NAME: &str = "bifrost";

/// `$XDG_CONFIG_HOME` or `~/.config`; `%APPDATA%` on Windows.
fn config_base() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn path_in(base: &Path, name: &str) -> PathBuf {
    base.join(name).join(format!("{name}.toml"))
}

/// `$XDG_CONFIG_HOME/bitfrost/bitfrost.toml` or
/// `~/.config/bitfrost/bitfrost.toml` (`%APPDATA%\bitfrost\bitfrost.toml` on
/// Windows).
pub fn default_path() -> Option<PathBuf> {
    Some(path_in(&config_base()?, "bitfrost"))
}

/// The config to read without `--config`: the new path when it exists, else
/// the one under the old name (true = legacy), else none.
fn find_default(base: &Path) -> Option<(PathBuf, bool)> {
    let new = path_in(base, "bitfrost");
    if new.exists() {
        return Some((new, false));
    }
    let old = path_in(base, LEGACY_NAME);
    old.exists().then_some((old, true))
}

/// `bitfrost.toml` next to the executable (a portable install, e.g. the
/// unpacked Windows zip), if there is one.
pub fn beside_exe() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.join("bitfrost.toml");
    p.is_file().then_some(p)
}

/// Load from `explicit`, or from the default path when it exists (falling
/// back to the pre-rename path with a warning), else from `bitfrost.toml`
/// next to the executable.
pub fn load(explicit: Option<&Path>) -> Result<Config> {
    let path = match explicit {
        Some(p) => p.to_path_buf(),
        None => match config_base().and_then(|b| find_default(&b)) {
            Some((p, legacy)) => {
                if legacy {
                    static WARNED: std::sync::Once = std::sync::Once::new();
                    WARNED.call_once(|| {
                        let new = default_path().unwrap_or_default();
                        log::warn!(
                            "reading the config from the old location {}; please move it to {} \
                             (the project is now called Bitfrost)",
                            p.display(),
                            new.display()
                        );
                    });
                }
                p
            }
            None => match beside_exe() {
                Some(p) => p,
                None => {
                    let mut c = Config::default();
                    c.apply_settings(&load_settings());
                    return Ok(c);
                }
            },
        },
    };
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read config {}", path.display()))?;
    let mut c = parse(&text).with_context(|| format!("config {}", path.display()))?;
    // What the launcher's Settings page saved wins over the file.
    c.apply_settings(&load_settings());
    c.path = Some(path);
    c.apply_device_names();
    Ok(c)
}

fn table<'a>(root: &'a toml::Table, name: &str) -> Result<Option<&'a toml::Table>> {
    match root.get(name) {
        None => Ok(None),
        Some(v) => v
            .as_table()
            .map(Some)
            .with_context(|| format!("[{name}] must be a table")),
    }
}

pub fn parse(text: &str) -> Result<Config> {
    let root: toml::Table = text.parse().context("invalid TOML")?;
    let (layout, warnings) = parse_layout(text).map_err(anyhow::Error::msg)?;
    for w in warnings {
        log::warn!("{w}");
    }
    let mut watch = parse_watch(&root)?;
    watch.capture = parse_capture(&root)?;
    let mut c = Config {
        audio: parse_audio(&root)?,
        watch,
        devices: parse_devices(&root)?,
        layout,
        kiosk: parse_kiosk(&root)?,
        ..Config::default()
    };
    if let Some(g) = table(&root, "general")?
        && let Some(v) = g.get("language")
    {
        let s = v.as_str().context("general.language must be a string")?;
        c.language = Some(Lang::parse(s).with_context(|| {
            format!("general.language '{s}': known are en, cs, ja, de, zh-CN, es")
        })?);
    }
    if let Some(v) = table(&root, "view")? {
        for (k, val) in v {
            match k.as_str() {
                "quality" => {
                    let s = val.as_str().context("view.quality must be a string")?;
                    c.quality = Some(QualityChoice::parse(s).with_context(|| {
                        format!("view.quality '{s}': known are auto, low, medium, high, ultra")
                    })?);
                }
                other => log::warn!("config: unknown key view.{other} – ignored"),
            }
        }
    }
    if let Some(p) = table(&root, "privacy")? {
        for (k, v) in p {
            let s = v
                .as_str()
                .map(str::to_string)
                .or_else(|| v.as_integer().map(|i| i.to_string()))
                .with_context(|| format!("privacy.{k} must be a string"))?;
            match k.as_str() {
                "level" => {
                    c.privacy = Some(Privacy::parse(&s).with_context(|| {
                        format!("privacy.level '{s}': known are lab, office, stealth, promo")
                    })?)
                }
                "promo_ip" => {
                    c.promo.ip = PromoIp::parse(&s)
                        .with_context(|| format!("privacy.promo_ip '{s}': partial or full"))?
                }
                "promo_domains" => {
                    c.promo.domains = PromoDomains::parse(&s)
                        .with_context(|| format!("privacy.promo_domains '{s}': keep or fake"))?
                }
                other => log::warn!("config: unknown key privacy.{other} – ignored"),
            }
        }
    }
    Ok(c)
}

const NS: f64 = 1e9;

/// `[kiosk]`: `playlist` (scene names), `dwell` and `anomaly_hold`
/// (seconds), `director_camera`, `quiet_hours` ("22:00-07:00", empty =
/// off) and `quiet_brightness` (0.05–1).
fn parse_kiosk(root: &toml::Table) -> Result<KioskConfig> {
    parse_kiosk_over(root, KioskConfig::default())
}

/// `[kiosk]` over `base` (the keys it does not name keep their values).
fn parse_kiosk_over(root: &toml::Table, base: KioskConfig) -> Result<KioskConfig> {
    let mut k = base;
    let Some(t) = table(root, "kiosk")? else {
        return Ok(k);
    };
    let secs = |key: &str, v: &toml::Value, min: f64| -> Result<f64> {
        let x = v
            .as_float()
            .or_else(|| v.as_integer().map(|i| i as f64))
            .with_context(|| format!("kiosk.{key} must be a number of seconds"))?;
        if !(min..=86_400.0).contains(&x) {
            bail!("kiosk.{key} must be {min}–86400 seconds");
        }
        Ok(x)
    };
    for (key, v) in t {
        match key.as_str() {
            "playlist" => {
                let list = v
                    .as_array()
                    .context("kiosk.playlist must be a list of scene names")?;
                let mut out = Vec::new();
                for x in list {
                    let s = x
                        .as_str()
                        .context("kiosk.playlist must be a list of scene names")?;
                    let scene = bitfrost_view::kiosk::parse_scene(s).with_context(|| {
                        format!(
                            "kiosk.playlist: unknown scene '{s}' (rain, waterfall, trigram, \
                             planetarium, collider, yggdrasil, flocks, topology)"
                        )
                    })?;
                    if !out.contains(&scene) {
                        out.push(scene);
                    }
                }
                if out.is_empty() {
                    bail!("kiosk.playlist must name at least one scene");
                }
                k.playlist = out;
            }
            "dwell" => k.dwell_s = secs(key, v, 5.0)?,
            "anomaly_hold" => k.anomaly_hold_s = secs(key, v, 0.0)?,
            "director_camera" => {
                k.director_camera = v
                    .as_bool()
                    .context("kiosk.director_camera must be true or false")?;
            }
            "quiet_hours" => {
                let s = v
                    .as_str()
                    .context("kiosk.quiet_hours must be a time range like \"22:00-07:00\" or \"\"")?;
                k.quiet_hours = bitfrost_view::kiosk::QuietHours::parse(s)
                    .map_err(|e| anyhow::anyhow!("kiosk.quiet_hours: {e}"))?;
            }
            "quiet_brightness" => {
                let x = v
                    .as_float()
                    .or_else(|| v.as_integer().map(|i| i as f64))
                    .context("kiosk.quiet_brightness must be a number")?;
                if !(0.05..=1.0).contains(&x) {
                    bail!("kiosk.quiet_brightness must be 0.05–1");
                }
                k.quiet_brightness = x as f32;
            }
            other => log::warn!("config: unknown key kiosk.{other} – ignored"),
        }
    }
    Ok(k)
}

/// `[capture]` (rc7): `mode`, `mirror_share`, `gateway`, `local_nets`.
fn parse_capture(root: &toml::Table) -> Result<bitfrost_core::netmodel::NetConfig> {
    use bitfrost_core::netmodel::{Cidr, GatewaySpec, Mode, NetConfig};
    let mut n = NetConfig::default();
    let Some(t) = table(root, "capture")? else {
        return Ok(n);
    };
    // A string or a list of strings.
    let list = |k: &str, v: &toml::Value| -> Result<Vec<String>> {
        if let Some(s) = v.as_str() {
            return Ok(vec![s.to_string()]);
        }
        v.as_array()
            .with_context(|| format!("capture.{k} must be a string or a list of strings"))?
            .iter()
            .map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .with_context(|| format!("capture.{k} must be a list of strings"))
            })
            .collect()
    };
    for (k, v) in t {
        match k.as_str() {
            "mode" => {
                let s = v.as_str().context("capture.mode must be a string")?;
                n.mode = Mode::parse(s)
                    .with_context(|| format!("capture.mode '{s}': known are auto, host, mirror"))?;
            }
            "mirror_share" => {
                let x = v
                    .as_float()
                    .or_else(|| v.as_integer().map(|i| i as f64))
                    .context("capture.mirror_share must be a number (0.02 = 2 %)")?;
                if !(0.0..=0.5).contains(&x) {
                    bail!("capture.mirror_share must be 0–0.5 (0.02 = 2 %)");
                }
                n.mirror_share = x as f32;
            }
            "gateway" => {
                for s in list(k, v)? {
                    n.gateways.push(GatewaySpec::parse(&s).with_context(|| {
                        format!("capture.gateway '{s}' is neither an IP nor a MAC address")
                    })?);
                }
            }
            "local_nets" => {
                for s in list(k, v)? {
                    n.local_nets.push(Cidr::parse(&s).with_context(|| {
                        format!("capture.local_nets '{s}' is not a network like 10.0.0.0/8")
                    })?);
                }
            }
            other => log::warn!("config: unknown key capture.{other} – ignored"),
        }
    }
    Ok(n)
}

/// `[devices]`: `"aa:bb:cc:dd:ee:ff" = "Living room TV"`.
fn parse_devices(root: &toml::Table) -> Result<Vec<([u8; 6], String)>> {
    let Some(t) = table(root, "devices")? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (k, v) in t {
        let mac = parse_mac(k)
            .with_context(|| format!("devices: '{k}' is not a MAC address (aa:bb:cc:dd:ee:ff)"))?;
        let name = v
            .as_str()
            .with_context(|| format!("devices.\"{k}\" must be a string (the device's name)"))?;
        let name = bitfrost_core::devnames::clean(name);
        if !name.is_empty() {
            out.push((mac, name));
        }
    }
    out.sort();
    Ok(out)
}

/// A duration: a number of seconds, or text like "2h", "90m", "1h30m",
/// "45s".
fn parse_duration(k: &str, v: &toml::Value) -> Result<u64> {
    if let Some(n) = v.as_integer() {
        if n <= 0 {
            bail!("{k} must be positive");
        }
        return Ok(n as u64 * 1_000_000_000);
    }
    let s = v
        .as_str()
        .with_context(|| format!("{k} must be a duration like \"2h\" or seconds"))?;
    let mut total = 0u64;
    let mut num = String::new();
    let bad = || anyhow::anyhow!("{k}: '{s}' is not a duration (e.g. \"2h\", \"90m\", \"1h30m\")");
    for c in s.trim().chars() {
        match c {
            '0'..='9' => num.push(c),
            ' ' => {}
            'h' | 'm' | 's' => {
                let n: u64 = num.parse().map_err(|_| bad())?;
                num.clear();
                total += n * match c {
                    'h' => 3600,
                    'm' => 60,
                    _ => 1,
                };
            }
            _ => return Err(bad()),
        }
    }
    if !num.is_empty() {
        total += num.parse::<u64>().map_err(|_| bad())?;
    }
    if total == 0 {
        return Err(bad());
    }
    Ok(total * 1_000_000_000)
}

fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let mut m = [0u8; 6];
    let mut parts = s.split([':', '-']);
    for b in &mut m {
        *b = u8::from_str_radix(parts.next()?, 16).ok()?;
    }
    parts.next().is_none().then_some(m)
}

/// `[watch]` (SPEC 2.7): thresholds, the learning time and what the
/// network is known to look like (else learned while learning).
fn parse_watch(root: &toml::Table) -> Result<WatchConfig> {
    use std::net::IpAddr;
    let mut w = WatchConfig::default();
    let Some(t) = table(root, "watch")? else {
        return Ok(w);
    };
    let strings = |k: &str, v: &toml::Value| -> Result<Vec<String>> {
        v.as_array()
            .with_context(|| format!("watch.{k} must be a list of strings"))?
            .iter()
            .map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .with_context(|| format!("watch.{k} must be a list of strings"))
            })
            .collect()
    };
    let ip = |k: &str, s: &str| -> Result<IpAddr> {
        s.parse::<IpAddr>()
            .with_context(|| format!("watch.{k}: '{s}' is not an IP address"))
    };
    let v4 = |k: &str, s: &str| -> Result<[u8; 4]> {
        match ip(k, s)? {
            IpAddr::V4(a) => Ok(a.octets()),
            IpAddr::V6(_) => bail!("watch.{k}: '{s}' must be an IPv4 address"),
        }
    };
    let number = |k: &str, v: &toml::Value, lo: f64, hi: f64| -> Result<f64> {
        let x = v
            .as_float()
            .or_else(|| v.as_integer().map(|i| i as f64))
            .with_context(|| format!("watch.{k} must be a number"))?;
        if !(lo..=hi).contains(&x) {
            bail!("watch.{k} must be {lo}–{hi}");
        }
        Ok(x)
    };
    for (k, v) in t {
        match k.as_str() {
            "return" => {
                let r = v.as_table().context("[watch.return] must be a table")?;
                for (rk, rv) in r {
                    match rk.as_str() {
                        "enabled" => {
                            w.ret.enabled = rv
                                .as_bool()
                                .context("watch.return.enabled must be true or false")?
                        }
                        "absent_after" => {
                            w.ret.absent_ns = parse_duration("watch.return.absent_after", rv)?
                        }
                        "watch" => {
                            for x in strings("return.watch", rv)? {
                                match parse_mac(&x) {
                                    Some(m) => w.ret.watch_macs.push(m),
                                    None => w.ret.watch_names.push(x),
                                }
                            }
                        }
                        other => log::warn!("config: unknown key watch.return.{other} – ignored"),
                    }
                }
            }
            "disable" => {
                for d in strings(k, v)? {
                    let det = Detector::from_key(&d).with_context(|| {
                        let known: Vec<_> = Detector::ALL
                            .iter()
                            .map(|d| d.key())
                            .collect();
                        format!(
                            "watch.disable: unknown detector '{d}' (known: {})",
                            known.join(", ")
                        )
                    })?;
                    w.disabled.push(det);
                }
            }
            "learn_seconds" => w.learn_ns = (number(k, v, 0.0, 86_400.0)? * NS) as u64,
            "known_macs" => {
                for m in strings(k, v)? {
                    w.known_macs.push(
                        parse_mac(&m)
                            .with_context(|| format!("watch.known_macs: '{m}' is not a MAC"))?,
                    );
                }
            }
            "remember_devices" => {
                w.remember_devices = v
                    .as_bool()
                    .context("watch.remember_devices must be true or false")?;
            }
            "gateway" => {
                let s = v.as_str().context("watch.gateway must be a string")?;
                w.gateway = Some(v4(k, s)?);
            }
            "dhcp_servers" => {
                for a in strings(k, v)? {
                    w.dhcp_servers.push(v4(k, &a)?);
                }
            }
            "ipv6_routers" => {
                for a in strings(k, v)? {
                    match ip(k, &a)? {
                        IpAddr::V6(x) => w.ipv6_routers.push(x.octets()),
                        IpAddr::V4(_) => bail!("watch.ipv6_routers: '{a}' must be IPv6"),
                    }
                }
            }
            "resolvers" => {
                for a in strings(k, v)? {
                    w.resolvers.push(match ip(k, &a)? {
                        IpAddr::V4(x) => {
                            let mut b = [0u8; 16];
                            b[..4].copy_from_slice(&x.octets());
                            (b, false)
                        }
                        IpAddr::V6(x) => (x.octets(), true),
                    });
                }
            }
            "scan_ports" => w.scan_ports = number(k, v, 2.0, 1024.0)? as usize,
            "scan_window_seconds" => w.scan_window_ns = (number(k, v, 0.5, 600.0)? * NS) as u64,
            "arp_quiet_seconds" => w.arp_quiet_ns = (number(k, v, 1.0, 86_400.0)? * NS) as u64,
            "mac_flood_rate" => w.mac_flood_rate = number(k, v, 1.0, 1e6)? as u32,
            "syn_flood_rate" => w.syn_flood_rate = number(k, v, 1.0, 1e7)? as u32,
            "rst_storm_rate" => w.rst_storm_rate = number(k, v, 1.0, 1e7)? as u32,
            "flood_factor" => w.flood_factor = number(k, v, 1.0, 1000.0)? as f32,
            "dns_tunnel_names" => w.tunnel_names = number(k, v, 20.0, 256.0)? as u32,
            "dns_tunnel_bytes" => w.tunnel_bytes = number(k, v, 1024.0, 1e9)? as u64,
            "dns_tunnel_ignore" => {
                w.tunnel_ignore = strings(k, v)?
                    .iter()
                    .map(|s| s.trim().trim_matches('.').to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "llmnr_names" => w.llmnr_names = number(k, v, 1.0, 64.0)? as usize,
            other => log::warn!("config: unknown key watch.{other} – ignored"),
        }
    }
    Ok(w)
}

fn parse_audio(root: &toml::Table) -> Result<AudioSettings> {
    let mut s = AudioSettings::default();
    let Some(audio) = table(root, "audio")? else {
        return Ok(s);
    };
    for (k, v) in audio {
        match k.as_str() {
            "enabled" => s.enabled = v.as_bool().context("audio.enabled must be true/false")?,
            "volume" => {
                let x = v
                    .as_float()
                    .or_else(|| v.as_integer().map(|i| i as f64))
                    .context("audio.volume must be a number 0–1")?;
                if !(0.0..=1.0).contains(&x) {
                    bail!("audio.volume must be 0–1, is {x}");
                }
                s.volume = x as f32;
            }
            "scale" => {
                let name = v.as_str().context("audio.scale must be a string")?;
                s.scale = Scale::parse(name).with_context(|| {
                    format!("audio.scale '{name}': known are minor_pentatonic, dorian, phrygian")
                })?;
            }
            "bpm" => {
                let x = v
                    .as_integer()
                    .map(|i| i as f64)
                    .or_else(|| v.as_float())
                    .context("audio.bpm must be a number")?;
                if !(40.0..=240.0).contains(&x) {
                    bail!("audio.bpm must be 40–240, is {x}");
                }
                s.bpm = x as f32;
            }
            "scheme" => {
                let name = v.as_str().context("audio.scheme must be a string")?;
                s.scheme = bitfrost_audio::Scheme::parse(name).with_context(|| {
                    format!("audio.scheme '{name}': known are ambient, retro, minimal, off")
                })?;
            }
            other => log::warn!("config: unknown key audio.{other} – ignored"),
        }
    }
    Ok(s)
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn menu_settings_round_trip_and_override_the_file() {
        let mut ui = bitfrost_view::menu::UiSettings {
            kiosk: KioskConfig::default(),
            kiosk_set: false,
            detectors_off: Vec::new(),
            detectors_set: false,
            lang: Lang::Cs,
            lang_set: true,
            privacy: Privacy::Stealth,
            scheme: bitfrost_audio::Scheme::Retro,
            volume: 0.3,
            quality: Some(bitfrost_view::quality::Preset::Medium),
            layout: bitfrost_view::panel::Preset::Grid2,
            start: bitfrost_view::menu::StartMode::Demo,
            profile: bitfrost_probe::synth::DemoProfile::Office,
        };
        let s = parse_settings(&format_settings(&ui));
        assert_eq!(s.lang, Some(Lang::Cs));
        assert_eq!(s.privacy, Some(Privacy::Stealth));
        assert_eq!(s.scheme, Some(bitfrost_audio::Scheme::Retro));
        assert_eq!(s.volume, Some(0.3));
        assert_eq!(
            s.quality,
            Some(QualityChoice::Fixed(bitfrost_view::quality::Preset::Medium))
        );
        assert_eq!(s.layout, Some(bitfrost_view::panel::Preset::Grid2));
        assert_eq!(s.start, Some(bitfrost_view::menu::StartMode::Demo));
        assert_eq!(s.profile, Some(bitfrost_probe::synth::DemoProfile::Office));
        let mut c = parse("[general]\nlanguage = \"de\"\n[audio]\nscheme = \"minimal\"\n").unwrap();
        c.apply_settings(&s);
        assert_eq!(c.language, Some(Lang::Cs));
        assert_eq!(c.audio.scheme, bitfrost_audio::Scheme::Retro);
        assert_eq!(c.layout.unwrap().preset, bitfrost_view::panel::Preset::Grid2);
        // Damaged values are skipped, the rest is kept.
        let s = parse_settings("language = \"xx\"\nvolume = 7\nstart = \"live\"\n");
        assert_eq!(s.lang, None);
        assert_eq!(s.volume, None);
        assert_eq!(s.start, Some(bitfrost_view::menu::StartMode::Live));
        assert_eq!(parse_settings("not toml ["), MenuSettings::default());
        // A language from the system locale is not saved: it follows the
        // locale until it is chosen in Settings (or with F2 / --lang).
        ui.lang_set = false;
        let s = parse_settings(&format_settings(&ui));
        assert_eq!(s.lang, None);
        assert_eq!(s.privacy, Some(Privacy::Stealth));
        ui.start = bitfrost_view::menu::StartMode::Kiosk;
        let s = parse_settings(&format_settings(&ui));
        assert_eq!(s.start, Some(bitfrost_view::menu::StartMode::Kiosk));
        // Kiosk settings are written only once changed on the Kiosk page,
        // so a hand-written [kiosk] in the config is not frozen.
        assert_eq!(s.kiosk, None);
        let mut c = parse("[kiosk]\ndwell = 40\n").unwrap();
        c.apply_settings(&s);
        assert_eq!(c.kiosk.dwell_s, 40.0);
        assert!(!c.kiosk_set);
        ui.kiosk_set = true;
        ui.kiosk.playlist = vec![
            bitfrost_view::panel::SceneKind::Flocks,
            bitfrost_view::panel::SceneKind::Trigram,
        ];
        ui.kiosk.director_camera = false;
        ui.kiosk.quiet_hours = None;
        ui.kiosk.quiet_brightness = 0.5;
        let text = format_settings(&ui);
        let s = parse_settings(&text);
        assert!(s.kiosk.is_some(), "{text}");
        let mut c = parse("[kiosk]\ndwell = 40\n").unwrap();
        c.apply_settings(&s);
        assert!(c.kiosk_set);
        assert_eq!(c.kiosk, ui.kiosk);
        // Quiet hours set again round-trip too.
        ui.kiosk.quiet_hours = bitfrost_view::kiosk::QuietHours::parse("23:30-06:00").unwrap();
        let mut c = Config::default();
        c.apply_settings(&parse_settings(&format_settings(&ui)));
        assert_eq!(c.kiosk, ui.kiosk);
        // Detectors: written only once changed on their page, then the page
        // has the last word over the config (also over [watch.return]).
        assert_eq!(s.detectors_off, None);
        ui.detectors_set = true;
        ui.detectors_off = vec![Detector::DnsTunnel, Detector::PortScan];
        let s = parse_settings(&format_settings(&ui));
        assert_eq!(s.detectors_off, Some(ui.detectors_off.clone()));
        let mut c =
            parse("[watch]\ndisable = [\"syn-flood\"]\n[watch.return]\nenabled = false\n").unwrap();
        assert_eq!(c.detectors_off(), [Detector::SynFlood, Detector::Return]);
        c.apply_settings(&s);
        assert!(c.detectors_set);
        assert_eq!(c.detectors_off(), ui.detectors_off);
        // A damaged [kiosk] in settings.toml is ignored, the rest is kept.
        let s = parse_settings("start = \"kiosk\"\n[kiosk]\nquiet_hours = \"late\"\n");
        assert_eq!(s.kiosk, None);
        assert_eq!(s.start, Some(bitfrost_view::menu::StartMode::Kiosk));
    }

    #[test]
    fn kiosk_section() {
        use bitfrost_view::panel::SceneKind;
        assert_eq!(parse("").unwrap().kiosk, KioskConfig::default());
        let c = parse(
            "[kiosk]\nplaylist = [\"topology\", \"rain\", \"topology\"]\ndwell = 30\n\
             anomaly_hold = 45.5\n",
        )
        .unwrap();
        assert_eq!(c.kiosk.playlist, [SceneKind::Topology, SceneKind::Rain]);
        assert_eq!(c.kiosk.dwell_s, 30.0);
        assert_eq!(c.kiosk.anomaly_hold_s, 45.5);
        let c = parse(
            "[kiosk]\ndirector_camera = false\nquiet_hours = \"23:00-6:30\"\n\
             quiet_brightness = 0.5\n",
        )
        .unwrap();
        assert!(!c.kiosk.director_camera);
        assert_eq!(
            c.kiosk.quiet_hours,
            Some(bitfrost_view::kiosk::QuietHours {
                start: 23 * 60,
                end: 6 * 60 + 30
            })
        );
        assert_eq!(c.kiosk.quiet_brightness, 0.5);
        assert_eq!(parse("[kiosk]\nquiet_hours = \"\"\n").unwrap().kiosk.quiet_hours, None);
        for bad in [
            "[kiosk]\ndirector_camera = 1\n",
            "[kiosk]\nquiet_hours = \"22:00\"\n",
            "[kiosk]\nquiet_hours = 22\n",
            "[kiosk]\nquiet_brightness = 0\n",
            "[kiosk]\nquiet_brightness = 1.5\n",
            "[kiosk]\nplaylist = []\n",
            "[kiosk]\nplaylist = [\"skyline\"]\n",
            "[kiosk]\nplaylist = \"rain\"\n",
            "[kiosk]\ndwell = 1\n",
            "[kiosk]\nanomaly_hold = -1\n",
            "kiosk = 3\n",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_config_wins_over_the_legacy_one() {
        let base = std::env::temp_dir().join(format!("bitfrost-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(find_default(&base), None);
        let old = path_in(&base, LEGACY_NAME);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "").unwrap();
        assert_eq!(find_default(&base), Some((old, true)));
        let new = path_in(&base, "bitfrost");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, "").unwrap();
        assert_eq!(find_default(&base), Some((new, false)));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn capture_section() {
        use bitfrost_core::netmodel::{GatewaySpec, Mode};
        let c = parse(
            "[capture]\nmode = \"mirror\"\nmirror_share = 0.05\n\
             gateway = \"02:00:5e:10:00:01\"\nlocal_nets = [\"10.20.0.0/16\", \"198.51.100.0/24\"]\n",
        )
        .unwrap();
        let n = &c.watch.capture;
        assert_eq!(n.mode, Mode::Mirror);
        assert!((n.mirror_share - 0.05).abs() < 1e-6);
        assert_eq!(n.gateways, vec![GatewaySpec::Mac([2, 0, 0x5e, 0x10, 0, 1])]);
        assert_eq!(n.local_nets.len(), 2);
        assert_eq!(n.local_nets[1].to_string(), "198.51.100.0/24");
        assert!(parse("[capture]\nmode = \"spy\"\n").is_err());
        assert!(parse("[capture]\nlocal_nets = [\"10.0.0.0/40\"]\n").is_err());
        assert!(parse("[capture]\ngateway = \"router\"\n").is_err());
        assert_eq!(parse("").unwrap().watch.capture.mode, Mode::Auto);
    }

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../config/bitfrost.example.toml");
        let c = parse(text).unwrap();
        assert_eq!(c.audio, AudioSettings::default());
        // Commented out: the system's language unless chosen.
        assert_eq!(c.language, None);
        assert_eq!(c.privacy, Some(Privacy::Office));
        assert_eq!(c.promo, PromoConfig::default());
        assert_eq!(c.kiosk, KioskConfig::default());
        assert_eq!(c.watch.gateway, Some([192, 168, 1, 1]));
        assert_eq!(c.watch.known_macs.len(), 1);
        assert_eq!(c.watch.learn_ns, 120_000_000_000);
    }

    #[test]
    fn devices_and_return_sections() {
        let c = parse(
            "[devices]\n\"02:00:00:00:00:01\" = \"Living room TV\"\n\
             \"02-00-00-00-00-02\" = \" Garden\\tsensor \"\n\
             [watch.return]\nenabled = true\nabsent_after = \"1h30m\"\n\
             watch = [\"02:00:00:00:00:01\", \"Kids tablet\"]\n",
        )
        .unwrap();
        assert_eq!(
            c.devices,
            vec![
                ([2, 0, 0, 0, 0, 1], "Living room TV".to_string()),
                ([2, 0, 0, 0, 0, 2], "Garden sensor".to_string())
            ]
        );
        assert!(c.watch.ret.enabled);
        assert_eq!(c.watch.ret.absent_ns, 5400 * 1_000_000_000);
        assert_eq!(c.watch.ret.watch_macs, vec![[2, 0, 0, 0, 0, 1]]);
        assert_eq!(c.watch.ret.watch_names, vec!["Kids tablet".to_string()]);
        // On and two hours by default.
        let d = parse("").unwrap();
        assert!(d.watch.ret.enabled);
        assert_eq!(d.watch.ret.absent_ns, 7200 * 1_000_000_000);
        assert!(parse("[devices]\nnot-a-mac = \"x\"\n").is_err());
        assert!(parse("[watch.return]\nabsent_after = \"soon\"\n").is_err());
        assert!(parse("[watch.return]\nabsent_after = 600\n").is_ok());
    }

    #[test]
    fn watch_section() {
        let c = parse(
            "[watch]\ndisable = [\"foreign-dns\", \"rst_storm\"]\nlearn_seconds = 30\n\
             known_macs = [\"aa:bb:cc:00:11:22\"]\nremember_devices = false\ngateway = \"10.0.0.1\"\n\
             dhcp_servers = [\"10.0.0.1\"]\nipv6_routers = [\"fe80::1\"]\n\
             resolvers = [\"10.0.0.1\", \"2001:db8::53\"]\nsyn_flood_rate = 500\n",
        )
        .unwrap();
        let w = c.watch;
        assert_eq!(w.disabled, vec![Detector::ForeignDns, Detector::RstStorm]);
        assert_eq!(w.learn_ns, 30_000_000_000);
        assert_eq!(w.known_macs, vec![[0xaa, 0xbb, 0xcc, 0, 0x11, 0x22]]);
        assert!(!w.remember_devices);
        assert_eq!(w.gateway, Some([10, 0, 0, 1]));
        assert_eq!(w.ipv6_routers.len(), 1);
        assert_eq!(w.resolvers.len(), 2);
        assert!(w.resolvers[1].1);
        assert_eq!(w.syn_flood_rate, 500);
        assert!(parse("[watch]\ndisable = [\"telepathy\"]\n").is_err());
        assert!(parse("[watch]\ngateway = \"fe80::1\"\n").is_err());
        assert!(parse("[watch]\nknown_macs = [\"aa:bb\"]\n").is_err());
        assert!(parse("[watch]\nscan_ports = 1\n").is_err());
    }

    #[test]
    fn values_and_errors() {
        let s = parse("[audio]\nenabled = true\nvolume = 0.8\nscale = \"dorian\"\nbpm = 96\n")
            .unwrap()
            .audio;
        assert!(s.enabled);
        assert_eq!((s.volume, s.scale, s.bpm), (0.8, Scale::Dorian, 96.0));
        assert_eq!(parse("").unwrap(), Config::default());
        assert!(parse("[audio]\nvolume = 3.0\n").is_err());
        assert!(parse("[audio]\nscale = \"lydian\"\n").is_err());
        assert!(parse("[audio]\nbpm = 10\n").is_err());
        let s = parse("[audio]\nscheme = \"retro\"\n").unwrap();
        assert_eq!(s.audio.scheme, bitfrost_audio::Scheme::Retro);
        assert!(parse("[audio]\nscheme = \"loud\"\n").is_err());
        assert!(parse("[audio]\nenabled = \"yes\"\n").is_err());
        assert!(parse("[audio\n").is_err());
    }

    #[test]
    fn language_and_privacy() {
        let c = parse(
            "[general]\nlanguage = \"zh-CN\"\n[privacy]\nlevel = \"promo\"\npromo_ip = \"full\"\npromo_domains = \"fake\"\n",
        )
        .unwrap();
        assert_eq!(c.language, Some(Lang::ZhCn));
        assert_eq!(c.privacy, Some(Privacy::Promo));
        assert_eq!(
            (c.promo.ip, c.promo.domains),
            (PromoIp::Full, PromoDomains::Fake)
        );
        assert!(parse("[general]\nlanguage = \"tlh\"\n").is_err());
        assert!(parse("[privacy]\nlevel = \"secret\"\n").is_err());
        assert!(parse("[privacy]\npromo_ip = \"half\"\n").is_err());
    }
}
