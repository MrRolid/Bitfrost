//! Window mode: winit event loop, wgpu surface, keys (SPEC 9.1), mouse
//! (click = info card, drag = rotate a 3D panel, wheel = zoom), borderless
//! fullscreen on F11 / F, F12 screenshot, `[layout]` hot reload.
//!
//! Surface rules (black screen after resize, v0.7.0-m3):
//! - the surface is configured only with a non-zero size; a minimised
//!   window renders nothing;
//! - before every frame the window's real size is compared with the
//!   surface configuration (some drivers deliver `Resized` late or not at
//!   all); a mismatch reconfigures first;
//! - `Outdated` and `Suboptimal` reconfigure and skip the frame instead of
//!   drawing into a stale image, `Lost` recreates the surface;
//! - the window is created invisible and shown only after the first frame
//!   has been presented, and a resize (fullscreen) is answered with an
//!   immediate frame, so the first image on screen is always ours.
//!
//! Input never dies (v0.7.2 froze a monitor after toggling F many times on
//! a 4 GB card): keys are handled in the event loop independently of
//! rendering, F is ignored while a fullscreen transition is still running,
//! the pointer is never grabbed or confined, and a lost GPU leaves
//! fullscreen and exits with a message instead of hanging the screen.

use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use bitfrost_probe::Feed;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::gpu::{self, GpuCtx};
use crate::menu::{Launcher, MenuKey};
use crate::{Action, ViewOptions, Viewer, capture};

struct WindowState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// Shown after the first presented frame.
    shown: bool,
    /// Consecutive `Suboptimal` frames at an unchanged size (some drivers
    /// report it permanently; then the frame is drawn anyway).
    suboptimal: u32,
    viewer: Viewer,
    last: Instant,
    start: Instant,
    cursor: (f32, f32),
    /// Left button down at this position; becomes a drag when it moves.
    press: Option<(f32, f32)>,
    dragging: bool,
    /// Fullscreen requested at this time (true = entering); F is ignored
    /// until the window reports the new state or [`FS_TRANSITION`] passes.
    fs_transition: Option<(Instant, bool)>,
    /// The menu was open after the last event (pointer visibility).
    menu_was_open: bool,
    /// The pointer is visible (as last set).
    pointer_shown: bool,
    /// Started in fullscreen: the window was shown at this time and no
    /// frame is drawn until the window system has it on screen (see
    /// [`FS_SHOW_WAIT`]).
    fs_show: Option<Instant>,
    /// Last pointer movement (kiosk mode hides it after
    /// [`crate::kiosk::CURSOR_HIDE_S`]).
    pointer_moved: Option<Instant>,
}

impl WindowState {
    fn show_pointer(&mut self, on: bool) {
        self.window.set_cursor_visible(on);
        self.pointer_shown = on;
    }

    /// Kiosk mode: the pointer shows while it moves and over the menu,
    /// and hides a few seconds after it stops.
    fn kiosk_pointer(&mut self) {
        if self.viewer.kiosk.is_none() {
            return;
        }
        let want = self.viewer.menu.open
            || self
                .pointer_moved
                .is_some_and(|t| t.elapsed().as_secs_f64() < crate::kiosk::CURSOR_HIDE_S);
        if want != self.pointer_shown {
            self.show_pointer(want);
        }
    }
}

/// Longest wait for a fullscreen transition before F works again.
const FS_TRANSITION: std::time::Duration = std::time::Duration::from_millis(1500);

/// Longest wait for the first showing of a fullscreen window. On X11 winit
/// asks the window manager for fullscreen only when it has processed the
/// window's first visibility event; a slow frame drawn before that would
/// leave a decorated normal window on screen for as long as it takes.
const FS_SHOW_WAIT: std::time::Duration = std::time::Duration::from_millis(1000);

/// Window resizes are applied to the render targets once the size has been
/// stable this long (seconds).
const RESIZE_DEBOUNCE: f64 = 0.15;

/// Pixels the cursor may move between press and release for a click.
const CLICK_SLOP: f32 = 4.0;

struct App {
    feed: Feed,
    opts: ViewOptions,
    state: Option<WindowState>,
    error: Option<anyhow::Error>,
    /// Starts what the launcher menu chooses (None: the menu can only
    /// change settings).
    launcher: Option<Box<dyn Launcher>>,
}

/// Open the window on `feed`. `launcher` starts the modes chosen in the
/// launcher menu (F10 / Esc; shown at start with `opts.menu_at_start`).
pub fn run_window(
    feed: Feed,
    mut opts: ViewOptions,
    launcher: Option<Box<dyn Launcher>>,
) -> Result<()> {
    opts.audio_device = true;
    opts.resize_debounce = RESIZE_DEBOUNCE;
    let event_loop =
        EventLoop::new().context("cannot open a window (no display?) – try `bitfrost snapshot`")?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        feed,
        opts,
        state: None,
        error: None,
        launcher,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn pick_monitor(el: &ActiveEventLoop, idx: Option<usize>) -> Option<winit::monitor::MonitorHandle> {
    match idx {
        Some(i) => el
            .available_monitors()
            .nth(i)
            .or_else(|| el.primary_monitor()),
        None => None,
    }
}

impl App {
    fn init(&mut self, el: &ActiveEventLoop) -> Result<()> {
        // Invisible until the first frame is presented: no flash of leftover
        // screen content while the GPU and the glyph atlas start.
        let mut attrs = Window::default_attributes()
            .with_title(format!("Bitfrost {}", crate::VERSION))
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(1600u32, 900u32));
        if self.opts.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(pick_monitor(
                el,
                self.opts.monitor,
            ))));
        }
        let window = Arc::new(el.create_window(attrs)?);
        // Never grab or confine the pointer (hiding it in fullscreen is
        // all we do).
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        if self.opts.fullscreen {
            window.set_cursor_visible(false);
        }
        let instance = wgpu::Instance::new(gpu::instance_desc(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(window.clone())),
        ));
        let surface = instance.create_surface(window.clone())?;
        let ctx = GpuCtx::new(instance, Some(&surface), true)?;
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let mut config = surface
            .get_default_config(&ctx.adapter, w, h)
            .ok_or_else(|| anyhow!("surface not supported by adapter"))?;
        let caps = surface.get_capabilities(&ctx.adapter);
        if let Some(f) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = f;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&ctx.device, &config);
        let present = format!("{:?} {:?}", config.present_mode, config.format);
        let mut opts = self.opts.clone();
        opts.scale_factor = window.scale_factor() as f32;
        log::info!("display scale factor {:.2}", opts.scale_factor);
        let mut viewer = Viewer::new(ctx, config.format, w, h, opts);
        viewer.present_mode = present;
        if let Some(l) = &self.launcher {
            viewer.menu.ifaces = l.interfaces();
        }
        let now = Instant::now();
        self.state = Some(WindowState {
            window,
            surface,
            config,
            shown: false,
            suboptimal: 0,
            viewer,
            last: now,
            start: now,
            cursor: (0.0, 0.0),
            press: None,
            dragging: false,
            fs_transition: None,
            menu_was_open: false,
            pointer_shown: !self.opts.fullscreen,
            fs_show: None,
            pointer_moved: None,
        });
        // First frame while still invisible, then show the window. If the
        // driver cannot present to an unmapped window, the window is shown
        // anyway and the next frame follows immediately.
        self.render();
        if let Some(st) = self.state.as_mut()
            && !st.shown
        {
            st.window.set_visible(true);
            st.shown = true;
            st.fs_show = self.opts.fullscreen.then(Instant::now);
            st.window.request_redraw();
        }
        Ok(())
    }

    /// Reconfigure the surface for `w`×`h` (never with zero).
    fn configure(st: &mut WindowState, w: u32, h: u32) -> bool {
        if w == 0 || h == 0 {
            st.viewer.resize(0, 0);
            return false;
        }
        st.config.width = w;
        st.config.height = h;
        st.surface.configure(&st.viewer.ctx.device, &st.config);
        st.viewer.resize(w, h);
        true
    }

    /// Acquire, render and present one frame, handling every surface state.
    /// Returns true when a frame was presented.
    fn render(&mut self) -> bool {
        let Some(st) = self.state.as_mut() else {
            return false;
        };
        if st.viewer.ctx.errors.lost().is_some() {
            return false;
        }
        if st.fs_transition.is_some_and(|(t, want)| {
            t.elapsed() > FS_TRANSITION || st.window.fullscreen().is_some() == want
        }) {
            st.fs_transition = None;
        }
        if let Some(t) = st.fs_show {
            if st.window.is_visible() == Some(false) && t.elapsed() < FS_SHOW_WAIT {
                return false;
            }
            st.fs_show = None;
        }
        if st.viewer.take_surface_reset() {
            let s = st.window.inner_size();
            Self::configure(st, s.width, s.height);
        }
        // The window's real size wins over the last `Resized` event.
        let size = st.window.inner_size();
        if size.width == 0 || size.height == 0 {
            st.viewer.resize(0, 0);
            return false;
        }
        if (size.width, size.height) != (st.config.width, st.config.height) {
            Self::configure(st, size.width, size.height);
            st.suboptimal = 0;
        }
        let now = Instant::now();
        let dt = now.duration_since(st.last).as_secs_f64();
        st.last = now;
        let clock = now.duration_since(st.start).as_secs_f64();
        st.viewer.poll_config(clock);
        let frame = match st.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => {
                st.suboptimal = 0;
                t
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                st.suboptimal += 1;
                if st.suboptimal <= 2 {
                    // Do not draw into a stale image: reconfigure and retry.
                    drop(t);
                    let s = st.window.inner_size();
                    Self::configure(st, s.width, s.height);
                    st.window.request_redraw();
                    return false;
                }
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                let s = st.window.inner_size();
                Self::configure(st, s.width, s.height);
                st.window.request_redraw();
                return false;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                log::warn!("surface lost – recreating it");
                match st.viewer.ctx.instance.create_surface(st.window.clone()) {
                    Ok(surface) => {
                        st.surface = surface;
                        let s = st.window.inner_size();
                        Self::configure(st, s.width, s.height);
                    }
                    Err(e) => log::error!("cannot recreate the surface: {e}"),
                }
                st.window.request_redraw();
                return false;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                let s = st.window.inner_size();
                Self::configure(st, s.width, s.height);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return false;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("surface frame view"),
            ..Default::default()
        });
        st.viewer.frame(&mut self.feed, dt, clock, &view);
        drop(view);
        st.window.pre_present_notify();
        st.viewer.ctx.queue.present(frame);
        true
    }

    /// Carry out what the menu asked for: quit, start a mode, save the
    /// settings.
    fn serve_menu(&mut self, el: &ActiveEventLoop) {
        let Some(st) = self.state.as_mut() else {
            return;
        };
        if st.viewer.quit_requested() {
            el.exit();
            return;
        }
        if let Some((req, preview)) = st.viewer.take_launch() {
            let res = match self.launcher.as_mut() {
                Some(l) => l.launch(&req),
                None => Err(anyhow!("this window cannot start other modes")),
            };
            match res {
                Ok(feed) => {
                    log::info!(
                        "menu: started {:?}{}",
                        req,
                        if preview { " (preview)" } else { "" }
                    );
                    // The old source stops when its feed is dropped.
                    self.feed = feed;
                    st.viewer.launched(&req, preview, Ok(()));
                }
                Err(e) => {
                    log::warn!("menu: cannot start {req:?}: {e:#}");
                    st.viewer.launched(&req, preview, Err(format!("{e:#}")));
                }
            }
        }
        if let Some(s) = st.viewer.take_settings()
            && let Some(l) = self.launcher.as_mut()
            && let Err(e) = l.save_settings(&s)
        {
            log::warn!("cannot save the settings: {e:#}");
        }
        let open = st.viewer.menu.open;
        if open != st.menu_was_open {
            st.menu_was_open = open;
            // The pointer is hidden in fullscreen, except over the menu.
            if st.window.fullscreen().is_some() {
                st.show_pointer(open);
            }
        }
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: anyhow::Error) {
        self.error = Some(e);
        el.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_none()
            && let Err(e) = self.init(el)
        {
            self.fail(el, e);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(st) = self.state.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                st.viewer.set_scale_factor(scale_factor as f32);
            }
            WindowEvent::Resized(size) => {
                // Zero = minimised: no configure, no rendering. Otherwise
                // answer at once, so the first image at the new size (e.g.
                // entering fullscreen) is ours, not stretched leftovers.
                if Self::configure(st, size.width, size.height) {
                    self.render();
                }
            }
            // The launcher menu takes the keys while it is open.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if st.viewer.menu.open => {
                let editing = st.viewer.menu.editing();
                let key = match &logical_key {
                    Key::Named(NamedKey::ArrowUp) => Some(MenuKey::Up),
                    Key::Named(NamedKey::ArrowDown) => Some(MenuKey::Down),
                    Key::Named(NamedKey::Tab) if !editing => Some(MenuKey::Down),
                    Key::Named(NamedKey::ArrowLeft) => Some(MenuKey::Left),
                    Key::Named(NamedKey::ArrowRight) => Some(MenuKey::Right),
                    Key::Named(NamedKey::Enter) => Some(MenuKey::Enter),
                    Key::Named(NamedKey::Space) if !editing => Some(MenuKey::Enter),
                    Key::Named(NamedKey::Escape) => Some(MenuKey::Back),
                    Key::Named(NamedKey::Backspace) => Some(MenuKey::Backspace),
                    Key::Named(NamedKey::Home) => Some(MenuKey::Home),
                    Key::Named(NamedKey::End) => Some(MenuKey::End),
                    _ => None,
                };
                if let Some(k) = key {
                    st.viewer.menu_key(k);
                } else if editing {
                    match &logical_key {
                        Key::Named(NamedKey::Space) => st.viewer.menu_text(" "),
                        Key::Character(t) => st.viewer.menu_text(t),
                        _ => {}
                    }
                } else {
                    match &logical_key {
                        Key::Named(NamedKey::F10) => st.viewer.menu_key(MenuKey::Back),
                        Key::Character(t) if t.eq_ignore_ascii_case("q") => el.exit(),
                        _ => {}
                    }
                }
                self.serve_menu(el);
            }
            // Naming a device (N in the info card): keys type the name.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if st.viewer.name_edit.is_some() => match &logical_key {
                Key::Named(NamedKey::Enter) => {
                    st.viewer.finish_naming();
                }
                Key::Named(NamedKey::Escape) => {
                    st.viewer.apply(Action::CloseOverlay);
                }
                Key::Named(NamedKey::Backspace) => st.viewer.naming_backspace(),
                Key::Named(NamedKey::Space) => st.viewer.naming_input(" "),
                Key::Character(t) => st.viewer.naming_input(t),
                _ => {}
            },
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                let ch = match &logical_key {
                    Key::Character(s) => s.to_lowercase(),
                    _ => String::new(),
                };
                match (&logical_key, ch.as_str()) {
                    // Esc closes an open card or overlay first, then opens
                    // the launcher menu (Q quits).
                    (Key::Named(NamedKey::Escape), _) => {
                        if !st.viewer.apply(Action::CloseOverlay) {
                            st.viewer.open_menu();
                        }
                    }
                    (Key::Named(NamedKey::F10), _) => st.viewer.open_menu(),
                    (_, "q") => el.exit(),
                    (_, "n") => {
                        st.viewer.apply(Action::NameDevice);
                    }
                    (_, "d") => {
                        st.viewer.apply(Action::ToggleSplit);
                    }
                    (_, "o") => {
                        st.viewer.apply(Action::NextGroup);
                    }
                    (Key::Named(NamedKey::F1), _) | (_, "?") => {
                        st.viewer.apply(Action::ToggleHelp);
                    }
                    (Key::Named(NamedKey::F2), _) => {
                        st.viewer.apply(Action::NextLanguage);
                    }
                    (_, "l") => {
                        st.viewer.apply(Action::ToggleLegend);
                    }
                    (_, "g") => {
                        st.viewer.apply(Action::NextLayout);
                    }
                    (Key::Named(NamedKey::Tab), _) => {
                        st.viewer.apply(Action::NextPanel);
                    }
                    (_, "z") => {
                        st.viewer.apply(Action::ToggleZoom);
                    }
                    (_, "s") => {
                        st.viewer.apply(Action::NextSource);
                    }
                    (_, "v") => {
                        st.viewer.apply(Action::NextFilter);
                    }
                    (_, d) if d.len() == 1 && ("1"..="9").contains(&d) => {
                        st.viewer.apply(Action::Scene(d.as_bytes()[0] - b'0'));
                    }
                    (Key::Named(NamedKey::F11), _) | (_, "f") => {
                        let fs = st.window.fullscreen().is_some();
                        if st
                            .fs_transition
                            .is_some_and(|(t, want)| t.elapsed() < FS_TRANSITION && fs != want)
                        {
                            log::debug!("F ignored: fullscreen transition in progress");
                            return;
                        }
                        st.fs_transition = Some((Instant::now(), !fs));
                        if fs {
                            st.window.set_fullscreen(None);
                            st.show_pointer(true);
                        } else {
                            let mon = pick_monitor(el, self.opts.monitor)
                                .or_else(|| st.window.current_monitor());
                            st.window.set_fullscreen(Some(Fullscreen::Borderless(mon)));
                            st.show_pointer(false);
                        }
                    }
                    (Key::Named(NamedKey::F3), _) => {
                        st.viewer.apply(Action::ToggleOverlay);
                    }
                    (Key::Named(NamedKey::F12), _) => match st.viewer.capture_last() {
                        Ok((w, h, rgba)) => {
                            let secs = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            let path = std::path::PathBuf::from(format!("bitfrost-{secs}.png"));
                            match capture::write_png(&path, w, h, &rgba) {
                                Ok(()) => log::info!("screenshot saved to {}", path.display()),
                                Err(e) => log::error!("screenshot failed: {e:#}"),
                            }
                        }
                        Err(e) => log::error!("screenshot failed: {e:#}"),
                    },
                    (Key::Named(NamedKey::Space), _) | (_, " ") => {
                        st.viewer.apply(Action::ToggleFreeze);
                    }
                    (_, "h") => {
                        st.viewer.apply(Action::ToggleHud);
                    }
                    (_, "p") => {
                        st.viewer.apply(Action::TogglePrivacy);
                    }
                    (_, "b") => {
                        st.viewer.apply(Action::ToggleBloom);
                    }
                    (_, "t") => {
                        st.viewer.apply(Action::ToggleTrails);
                    }
                    (_, "k") => {
                        st.viewer.apply(Action::ToggleScanlines);
                    }
                    (_, "x") => {
                        st.viewer.apply(Action::ToggleCrt);
                    }
                    (_, "i") => {
                        st.viewer.apply(Action::ToggleLabels);
                    }
                    (_, "m") => {
                        st.viewer.apply(Action::ToggleSound);
                    }
                    (_, "+") | (_, "=") => {
                        st.viewer.apply(Action::VolumeUp);
                    }
                    (_, "-") | (_, "_") => {
                        st.viewer.apply(Action::VolumeDown);
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = (position.x as f32, position.y as f32);
                let (dx, dy) = (p.0 - st.cursor.0, p.1 - st.cursor.1);
                st.cursor = p;
                st.pointer_moved = Some(Instant::now());
                st.kiosk_pointer();
                if st.viewer.menu.open {
                    st.viewer.menu_hover(p.0, p.1);
                    self.serve_menu(el);
                    return;
                }
                if let Some(start) = st.press {
                    if !st.dragging
                        && ((p.0 - start.0).abs() > CLICK_SLOP
                            || (p.1 - start.1).abs() > CLICK_SLOP)
                    {
                        st.dragging = true;
                    }
                    if st.dragging {
                        st.viewer.drag(start.0, start.1, dx, dy);
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    st.press = Some(st.cursor);
                    st.dragging = false;
                }
                ElementState::Released => {
                    if st.press.take().is_some() && !st.dragging {
                        if st.viewer.menu.open {
                            st.viewer.menu_click(st.cursor.0, st.cursor.1);
                            self.serve_menu(el);
                            return;
                        }
                        st.viewer.click(st.cursor.0, st.cursor.1);
                    }
                    st.dragging = false;
                }
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if st.viewer.menu.open {
                    if steps.abs() >= 0.5 {
                        st.viewer.menu_key(if steps > 0.0 {
                            MenuKey::Up
                        } else {
                            MenuKey::Down
                        });
                    }
                    return;
                }
                st.viewer.wheel(st.cursor.0, st.cursor.1, steps);
            }
            WindowEvent::RedrawRequested => {
                self.render();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(st) = &self.state else {
            return;
        };
        // GPU gone (driver reset, out of memory beyond recovery): give the
        // screen back and exit with a message instead of hanging.
        if let Some(why) = st.viewer.ctx.errors.lost() {
            st.window.set_fullscreen(None);
            st.window.set_cursor_visible(true);
            st.window.set_visible(false);
            self.error = Some(anyhow!(
                "the GPU device was lost ({why}); leaving fullscreen and exiting"
            ));
            el.exit();
            return;
        }
        st.window.request_redraw();
        self.serve_menu(el);
        if let Some(st) = self.state.as_mut() {
            st.kiosk_pointer();
        }
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(st) = &self.state {
            if st.window.fullscreen().is_some() {
                st.window.set_fullscreen(None);
            }
            st.window.set_cursor_visible(true);
        }
    }
}
