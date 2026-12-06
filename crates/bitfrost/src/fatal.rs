//! Never die silently: every run writes a log file, a panic is logged with
//! its backtrace, and a fatal error is explained in plain words (what
//! failed, the likely cause, what to try, where the log is) – on stderr,
//! and on Windows also in a message box, because a program started from
//! Explorer has no console to print to.
//!
//! Log file: `%LOCALAPPDATA%\Bitfrost\bitfrost.log` on Windows,
//! `$XDG_STATE_HOME/bitfrost/bitfrost.log` or
//! `~/.local/state/bitfrost/bitfrost.log` elsewhere (the previous run's log
//! is kept as `bitfrost.old.log`). Log lines also go to stderr.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
/// The last panic of the main thread (message and location).
static MAIN_PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Where the log file goes.
pub fn log_dir() -> Option<PathBuf> {
    bitfrost_probe::known::default_state_dir()
}

/// The log file of this run (once logging is set up).
pub fn log_path() -> Option<&'static PathBuf> {
    LOG_PATH.get()
}

/// Every log line to stderr and to the log file.
struct Tee;

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Ok(mut f) = LOG_FILE.lock()
            && let Some(f) = f.as_mut()
        {
            let _ = f.write_all(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stderr().flush();
        if let Ok(mut f) = LOG_FILE.lock()
            && let Some(f) = f.as_mut()
        {
            let _ = f.flush();
        }
        Ok(())
    }
}

fn open_log() -> Option<(PathBuf, std::fs::File)> {
    let dir = log_dir()?;
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).ok()?;
    let path = dir.join("bitfrost.log");
    if path.exists() {
        let _ = std::fs::rename(&path, dir.join("bitfrost.old.log"));
    }
    let f = std::fs::File::create(&path).ok()?;
    Some((path, f))
}

/// Start logging (stderr + log file; `RUST_LOG` as usual).
pub fn init_logging() {
    if let Some((path, f)) = open_log() {
        if let Ok(mut slot) = LOG_FILE.lock() {
            *slot = Some(f);
        }
        let _ = LOG_PATH.set(path);
    }
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .target(env_logger::Target::Pipe(Box::new(Tee)))
    .write_style(env_logger::WriteStyle::Never)
    .init();
    log::info!(
        "Bitfrost {} on {} {}; log file {}",
        bitfrost_view::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        log_path().map_or("(none)".into(), |p| p.display().to_string())
    );
}

/// Log every panic with its backtrace; a panic of the main thread is kept
/// for the fatal report (other threads – audio, capture – are logged only:
/// the program decides whether it can go on without them).
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let bt = std::backtrace::Backtrace::force_capture();
        log::error!("panic in thread '{name}' at {at}: {msg}\nbacktrace:\n{bt}");
        let _ = Tee.flush();
        if name == "main"
            && let Ok(mut p) = MAIN_PANIC.lock()
        {
            *p = Some(format!("{msg} (at {at})"));
        }
    }));
}

/// A fatal error in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explanation {
    pub what: String,
    pub cause: String,
    pub try_this: String,
}

const DIAG: &str = if cfg!(windows) {
    "bitfrost-console.exe diag"
} else {
    "bitfrost diag"
};

/// What failed, the likely cause and what to try, from the error chain.
pub fn explain(details: &str) -> Explanation {
    let d = details.to_ascii_lowercase();
    let e = |what: &str, cause: &str, try_this: String| Explanation {
        what: what.into(),
        cause: cause.into(),
        try_this,
    };
    if d.contains("no usable gpu adapter") {
        e(
            "No usable graphics adapter (GPU) was found.",
            "The graphics driver is missing or too old, or this is a virtual machine without 3D \
             acceleration. Bitfrost needs Direct3D 12, Vulkan or OpenGL with compute shaders; \
             without them it falls back to a software renderer (WARP on Windows, lavapipe on \
             Linux), and that failed too.",
            format!(
                "Install the current graphics driver from the GPU vendor (Intel, AMD, NVIDIA). In a \
                 virtual machine, enable 3D acceleration. Run `{DIAG}` to see every adapter and \
                 why it was rejected."
            ),
        )
    } else if d.contains("not enough free memory") {
        e(
            "The GPU has not enough free memory.",
            "Other programs use most of the graphics memory.",
            "Close GPU-heavy programs (browser, OBS, games) and start Bitfrost again.".into(),
        )
    } else if d.contains("cannot open a window") {
        e(
            "Cannot open a window.",
            "There is no desktop session or display (remote shell, service, container).",
            "Start Bitfrost from a desktop session, or render offscreen with `bitfrost snapshot`."
                .into(),
        )
    } else if d.contains("surface") {
        e(
            "Cannot draw into the window (surface creation failed).",
            "The graphics driver cannot present to a window with any adapter Bitfrost tried.",
            format!(
                "Update the graphics driver. Run `{DIAG}` to see the adapters; `bitfrost snapshot` \
                 renders without a window."
            ),
        )
    } else if d.contains("panicked") || d.contains("internal error") {
        e(
            "Bitfrost stopped because of an internal error.",
            "A bug in Bitfrost.",
            "Please report it with the log file attached.".into(),
        )
    } else if d.contains("no such file") || d.contains("cannot find the file") || d.contains("os error 2") {
        e(
            "A file could not be found.",
            "The path is wrong or the file was moved.",
            "Check the path (pcap file, --config) and try again.".into(),
        )
    } else if d.contains("permission") || d.contains("access is denied") {
        e(
            "Permission denied.",
            "Bitfrost may not open a file or device it needs.",
            "Check the file permissions; for live capture on Linux see `bitfrost run --help`."
                .into(),
        )
    } else {
        e(
            "Bitfrost could not start or stopped with an error.",
            "See the details below.",
            format!("Run `{DIAG}` for a check of the GPU, sound and built-in files."),
        )
    }
}

/// The full report text.
pub fn report_text(details: &str) -> String {
    let x = explain(details);
    let log = log_path().map_or("(no log file could be written)".into(), |p| {
        p.display().to_string()
    });
    format!(
        "{}\n\nDetails: {details}\n\nLikely cause: {}\n\nWhat to try: {}\n\nLog file: {log}",
        x.what, x.cause, x.try_this
    )
}

/// The details of a panic of the main thread caught at the top level.
pub fn panic_details() -> String {
    let p = MAIN_PANIC.lock().ok().and_then(|p| p.clone());
    format!(
        "internal error (panicked): {}",
        p.unwrap_or_else(|| "unknown".into())
    )
}

/// Report a fatal error: log, stderr, and a message box when `dialog`.
pub fn report(details: &str, dialog: bool) {
    let text = report_text(details);
    log::error!("fatal: {details}");
    eprintln!("\nerror: {text}");
    let _ = Tee.flush();
    if dialog && std::env::var_os("BITFROST_NO_DIALOG").is_none() {
        message_box("Bitfrost", &text);
    }
}

/// A native message box (Windows); elsewhere nothing (stderr has it).
pub fn message_box(title: &str, text: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let (t, c) = (wide(text), wide(title));
        // SAFETY: both strings are NUL-terminated UTF-16 buffers that live
        // until the call returns; no owner window.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                t.as_ptr(),
                c.as_ptr(),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = (title, text);
}

/// Windows, GUI build: attach to the console of the terminal that started
/// the program, so output and errors show there (started from Explorer
/// there is none, and the message box is the only way to tell).
pub fn attach_parent_console() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: plain Win32 call without pointers.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
    }
    #[cfg(not(windows))]
    false
}

/// Windows, console build started by a double click: the console window
/// belongs to this process alone and would close with the error in it.
pub fn owns_console() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::GetConsoleProcessList;
        let mut ids = [0u32; 2];
        // SAFETY: the buffer holds 2 process ids, as passed.
        let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) };
        n == 1
    }
    #[cfg(not(windows))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explanations_name_cause_and_remedy() {
        let x = explain("no usable GPU adapter. Tried:\n  - x: rejected");
        assert!(x.what.contains("graphics adapter"));
        assert!(x.try_this.contains("diag"));
        assert!(x.cause.contains("virtual machine"));
        assert!(explain("cannot open a window (no display?)").what.contains("window"));
        assert!(explain("failed to create surface").what.contains("surface"));
        assert!(explain(&panic_details()).what.contains("internal error"));
        assert!(explain("x.pcap: No such file or directory (os error 2)").what.contains("file"));
        let t = report_text("something odd");
        assert!(t.contains("Details: something odd") && t.contains("Log file:"), "{t}");
    }
}
