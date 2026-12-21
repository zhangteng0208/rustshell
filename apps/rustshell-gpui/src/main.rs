#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod design;
mod settings_dialog;
mod terminal_view;

use std::{
    borrow::Cow,
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use gpui::{
    AnyElement, App, Application, Bounds, ClipboardItem, Context, FocusHandle, FontWeight,
    Keystroke, MouseButton, MouseDownEvent, Render, ScrollDelta, ScrollWheelEvent, Subscription,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, rgba,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};
use rustshell_settings::{Profile, Settings, default_settings_path};
use rustshell_term_core::Terminal;

use crate::design::{
    CANVAS_COOL, CANVAS_LIGHT, CANVAS_NIGHT, CANVAS_NIGHT_SOFT, FONT_DISPLAY, HAIRLINE_ON_DARK,
    HAIRLINE_ON_LIGHT, INK, INK_MUTE, ON_PRIMARY, ON_PRIMARY_MUTE, SETTINGS_CONTROL_SIZE,
    SETTINGS_ROW_HEIGHT, settings_display_size, settings_sheet_width,
};
use crate::settings_dialog::{
    SETTINGS_ROW_COUNT, SettingsDialog, monospace_candidates_shape, setting_label, setting_value,
};
use crate::terminal_view::{
    GridGeometry, KeyChord, TITLE_BAR_HEIGHT, WheelAccumulator, encode_key, fit_grid, paste_bytes,
    shape_frame,
};

const HELP: &str = "RustShell GPUI — experimental native GPUI front end\n\n\
Usage: rustshell-gpui [OPTIONS]\n\
  --config <PATH>   use this JSON settings file\n\
  --profile <ID>    start this terminal profile\n\
  --version         print version\n\
  -h, --help        show this help\n";

const STARTUP_COLUMNS: usize = 80;
const STARTUP_ROWS: usize = 24;

struct Launch {
    config_path: Option<PathBuf>,
    profile_id: Option<String>,
}

#[derive(Clone)]
struct Startup {
    config_path: PathBuf,
    settings: Settings,
    profile: Profile,
}

fn parse_launch(args: impl Iterator<Item = String>) -> Result<Option<Launch>> {
    let mut config_path = None;
    let mut profile_id = None;
    let mut args = args.skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                config_path = Some(PathBuf::from(args.next().context("--config needs a path")?))
            }
            "--profile" => profile_id = Some(args.next().context("--profile needs a profile id")?),
            "--version" | "-V" => {
                println!("RustShell GPUI {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(None);
            }
            other => bail!("unknown argument '{other}'; use --help"),
        }
    }
    Ok(Some(Launch {
        config_path,
        profile_id,
    }))
}

fn main() -> Result<()> {
    match run() {
        Ok(()) => Ok(()),
        Err(error) => {
            eprintln!("RustShell GPUI: {error:#}");
            Err(error)
        }
    }
}

fn run() -> Result<()> {
    let Some(launch) = parse_launch(std::env::args())? else {
        return Ok(());
    };
    let config_path = launch.config_path.unwrap_or_else(default_settings_path);
    let settings = Settings::ensure_file(&config_path)
        .with_context(|| format!("load settings {}", config_path.display()))?;
    let profile = match launch.profile_id.as_deref() {
        Some(id) => settings
            .profile(id)
            .cloned()
            .with_context(|| format!("profile '{id}' is not defined"))?,
        None => settings
            .active_profile()
            .cloned()
            .context("no active terminal profile is configured")?,
    };
    if profile.program.trim().is_empty() {
        bail!("profile '{}' has an empty program", profile.id);
    }
    let startup = Startup {
        config_path,
        settings,
        profile,
    };
    Application::new().run(move |cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-opsz-wght.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-wght.ttf")),
            ])
            .expect("register the bundled RustShell UI fonts");
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                gpui::size(px(1120.0), px(720.0)),
                cx,
            ))),
            // The dark RustShell header is the title bar. GPUI's Windows
            // backend removes the native caption while retaining the native
            // resize frame, taskbar caption and window animations.
            titlebar: Some(TitlebarOptions {
                title: Some("RustShell GPUI".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let startup = startup.clone();
        let root = cx
            .open_window(options, move |window, cx| {
                let startup = startup.clone();
                cx.new(|cx| Root::new(window, cx, startup))
            })
            .expect("open RustShell GPUI window");
        // Deliver keys through the application interceptor instead of making
        // terminal input depend on a focus path having been drawn first. The
        // native caption is now ours, so a caption click or a fresh frame can
        // legitimately have no GPUI input node focused yet.
        let weak_root = root.entity(cx).expect("RustShell root entity").downgrade();
        let interceptor = cx.intercept_keystrokes(move |event, window, cx| {
            if weak_root
                .update(cx, |root, cx| {
                    root.on_keystroke(&event.keystroke, window, cx);
                })
                .is_ok()
            {
                cx.stop_propagation();
            }
        });
        root.update(cx, |root, _, _| {
            root.key_interceptor = Some(interceptor);
        })
        .expect("install RustShell GPUI key interceptor");
        cx.activate(true);
    });
    Ok(())
}

fn is_settings_chord(
    key: &str,
    key_char: Option<&str>,
    control: bool,
    alt: bool,
    platform: bool,
) -> bool {
    control
        && !alt
        && !platform
        && (matches!(key, "," | "<")
            || matches!(key_char, Some(",") | Some("<") | Some("，") | Some("《")))
}

// GPUI 0.2.2 exposes zoom but not a public unzoom operation. A maximized
// Windows window must be restored with SW_RESTORE; issuing SW_MAXIMIZE again
// leaves it maximized. All three caption buttons are handled as GPUI client
// controls so their clicks do not depend on native non-client hit-test state.
#[cfg(target_os = "windows")]
fn restore_or_maximize_window(window: &mut Window) -> bool {
    const SW_MAXIMIZE: i32 = 3;
    const SW_RESTORE: i32 = 9;
    unsafe extern "system" {
        fn ShowWindowAsync(hwnd: *mut core::ffi::c_void, command: i32) -> i32;
    }
    let was_maximized = window.is_maximized();
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return false;
    };
    let command = if was_maximized {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    // SAFETY: the HWND comes from this live GPUI window's raw handle. Queue the
    // state change instead of re-entering the window procedure from inside the
    // GPUI mouse handler. GPUI's own Windows backend also uses ShowWindowAsync;
    // it then processes WM_SIZE and resizes the renderer before repainting.
    unsafe { ShowWindowAsync(win32.hwnd.get() as *mut core::ffi::c_void, command) != 0 }
}

// GPUI 0.2.2's Windows backend maps `WindowControlArea::Drag` from the last
// client-side hit test. That state can be stale when the pointer crosses the
// custom title bar, so clicks can stay in the client area instead of beginning
// a native move. Start the move explicitly from the title bar's own pointer
// handler. `SC_MOVE` is handled by DefWindowProc; queueing it lets the current
// GPUI mouse-down dispatch finish before Windows enters its modal move loop.
#[cfg(target_os = "windows")]
fn begin_window_drag(window: &mut Window) -> bool {
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_MOVE: usize = 0xF010;
    const HTCAPTION: usize = 0x0002;

    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return false;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
    unsafe extern "system" {
        fn ReleaseCapture() -> i32;
        fn PostMessageW(
            hwnd: *mut core::ffi::c_void,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
    }
    // SAFETY: `hwnd` belongs to this live GPUI window. The upstream mouse
    // handler installed a Win32 capture for the current press; release that
    // capture before handing the gesture to the window manager. Passing
    // HTCAPTION in the low bits requests caption behaviour, including the
    // standard restore-and-drag gesture on a maximized window.
    unsafe {
        ReleaseCapture();
        PostMessageW(hwnd, WM_SYSCOMMAND, SC_MOVE | HTCAPTION, 0) != 0
    }
}

#[cfg(not(target_os = "windows"))]
fn begin_window_drag(window: &mut Window) -> bool {
    window.start_window_move();
    true
}

struct Root {
    settings: Settings,
    settings_path: PathBuf,
    profile: Profile,
    terminal: Terminal,
    pty: Option<PtySession>,
    events: Option<Receiver<PtyEvent>>,
    exit_status: Option<Option<u32>>,
    families: Vec<String>,
    dialog: SettingsDialog,
    focus_handle: FocusHandle,
    key_interceptor: Option<Subscription>,
    geometry_columns: usize,
    geometry_rows: usize,
    wheel: WheelAccumulator,
}

impl Root {
    fn new(window: &mut Window, cx: &mut Context<Self>, startup: Startup) -> Self {
        let theme = startup
            .settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        let mut terminal = Terminal::new(
            STARTUP_COLUMNS,
            STARTUP_ROWS,
            startup.settings.terminal.scrollback,
            theme.clone(),
        );
        let families = monospace_candidates_shape(
            &cx.text_system().all_font_names(),
            &startup.settings.appearance.font_family,
        );
        let mut config = PtyConfig::new(
            PathBuf::from(&startup.profile.program),
            STARTUP_COLUMNS as u16,
            STARTUP_ROWS as u16,
        );
        config.args = startup.profile.args.clone();
        config.cwd = startup.profile.cwd.as_deref().map(PathBuf::from);
        config.env = startup
            .profile
            .env
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let (pty, events, exit_status) = match PtySession::spawn(&config, None) {
            Ok((session, receiver)) => {
                eprintln!(
                    "[rustshell:gpui] started profile={} program={} pid={} size={}x{}",
                    startup.profile.id,
                    startup.profile.program,
                    session.pid(),
                    STARTUP_COLUMNS,
                    STARTUP_ROWS
                );
                (Some(session), Some(receiver), None)
            }
            Err(error) => {
                let message = format!("无法启动终端：{error}\r\n");
                terminal.feed(message.as_bytes());
                eprintln!(
                    "[rustshell:gpui] spawn_failed profile={} error={error}",
                    startup.profile.id
                );
                (None, None, Some(None))
            }
        };
        let title = format!("{} — RustShell GPUI", startup.profile.name);
        window.set_window_title(&title);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);
        let root = Self {
            settings: startup.settings,
            settings_path: startup.config_path,
            profile: startup.profile,
            terminal,
            pty,
            events,
            exit_status,
            families,
            dialog: SettingsDialog::default(),
            focus_handle,
            key_interceptor: None,
            geometry_columns: STARTUP_COLUMNS,
            geometry_rows: STARTUP_ROWS,
            wheel: WheelAccumulator::default(),
        };
        if root.events.is_some() {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(8))
                        .await;
                    let keep_going = this.update(cx, |root, cx| {
                        if root.drain_pty() {
                            cx.notify();
                        }
                        root.events.is_some()
                    });
                    if !matches!(keep_going, Ok(true)) {
                        break;
                    }
                }
            });
            task.detach();
        }
        root
    }

    /// Move all currently available ConPTY events into the VT engine. The
    /// receiver is nonblocking; no I/O worker ever enters the UI thread.
    fn drain_pty(&mut self) -> bool {
        let mut changed = false;
        let mut closed = None;
        if let Some(events) = &self.events {
            loop {
                match events.try_recv() {
                    Ok(PtyEvent::Output(bytes)) => {
                        if !bytes.is_empty() {
                            self.terminal.feed(&bytes);
                            changed = true;
                        }
                    }
                    Ok(PtyEvent::Closed(code)) => {
                        closed = Some(code);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        closed = Some(None);
                        break;
                    }
                }
            }
        }
        if let Some(code) = closed {
            self.events = None;
            self.exit_status = Some(code);
            self.pty = None;
            changed = true;
            eprintln!("[rustshell:gpui] pty_closed code={code:?}");
        }
        changed
    }

    fn write_pty(&self, bytes: &[u8]) -> bool {
        if self.exit_status.is_some() || bytes.is_empty() {
            return false;
        }
        self.pty
            .as_ref()
            .is_some_and(|pty| pty.write(bytes).is_ok())
    }

    fn font_metrics(&self, cx: &mut Context<Self>) -> (f32, f32, f32) {
        let size = self.settings.appearance.font_size;
        let font = gpui::font(self.settings.appearance.font_family.clone());
        let font_id = cx.text_system().resolve_font(&font);
        let width = cx
            .text_system()
            .ch_advance(font_id, px(size))
            .ok()
            .map(f32::from)
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(size * 0.6);
        (
            width.max(1.0),
            (size * self.settings.appearance.line_height).max(1.0),
            self.settings.appearance.padding,
        )
    }

    fn update_layout(&mut self, width: f32, height: f32, cx: &mut Context<Self>) -> GridGeometry {
        let (cell_width, line_height, padding) = self.font_metrics(cx);
        let geometry = fit_grid(width, height, cell_width, line_height, padding);
        if geometry.columns != self.geometry_columns || geometry.rows != self.geometry_rows {
            self.terminal.resize(geometry.columns, geometry.rows);
            self.geometry_columns = geometry.columns;
            self.geometry_rows = geometry.rows;
            if let Some(pty) = self.pty.as_mut() {
                let _ = pty.resize(geometry.columns as u16, geometry.rows as u16);
            }
            eprintln!(
                "[rustshell:gpui] layout cols={} rows={} cell_width={cell_width:.3} line_height={line_height:.3}",
                geometry.columns, geometry.rows
            );
        }
        geometry
    }

    fn apply_live_settings(&mut self) {
        let theme = self
            .settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        self.terminal.set_theme(theme);
        self.terminal
            .set_scrollback(self.settings.terminal.scrollback);
    }

    fn adjust_dialog_row(&mut self, row: usize, direction: i8, cx: &mut Context<Self>) {
        if !self.dialog.open || row >= SETTINGS_ROW_COUNT {
            return;
        }
        let result = self.dialog.adjust(
            &mut self.settings,
            row,
            direction,
            &self.families,
            &self.settings_path,
        );
        match result {
            Ok(true) => {
                self.apply_live_settings();
                eprintln!(
                    "[rustshell:gpui:event] settings adjust row={row} label={} value={} saved=true",
                    setting_label(row),
                    setting_value(&self.settings, row, &self.families)
                );
            }
            Ok(false) => {}
            Err(error) => eprintln!(
                "[rustshell:gpui:event] settings save_failed row={row} rolled_back=true error={error}"
            ),
        }
        cx.notify();
    }

    fn activate_dialog_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if !self.dialog.open || row >= SETTINGS_ROW_COUNT {
            return;
        }
        let result =
            self.dialog
                .activate(&mut self.settings, row, &self.families, &self.settings_path);
        match result {
            Ok(true) => {
                self.apply_live_settings();
                eprintln!(
                    "[rustshell:gpui:event] settings activate row={row} label={} value={} saved=true",
                    setting_label(row),
                    setting_value(&self.settings, row, &self.families)
                );
            }
            Ok(false) => {}
            Err(error) => eprintln!(
                "[rustshell:gpui:event] settings save_failed row={row} rolled_back=true error={error}"
            ),
        }
        cx.notify();
    }

    fn toggle_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.open {
            self.dialog.close();
            eprintln!("[rustshell:gpui:event] settings close");
        } else {
            self.dialog.open();
            eprintln!("[rustshell:gpui:event] settings open rows={SETTINGS_ROW_COUNT}");
        }
        self.focus_handle.focus(window);
        cx.notify();
    }

    fn minimize_from_titlebar(&mut self, window: &mut Window) {
        eprintln!("[rustshell:gpui:event] window control=minimize");
        window.minimize_window();
    }

    fn toggle_maximize_from_titlebar(&mut self, window: &mut Window) {
        let was_maximized = window.is_maximized();
        #[cfg(target_os = "windows")]
        let native_applied = restore_or_maximize_window(window);
        #[cfg(not(target_os = "windows"))]
        let native_applied = {
            if window.is_maximized() {
                false
            } else {
                window.zoom_window();
                true
            }
        };
        eprintln!(
            "[rustshell:gpui:event] window control=toggle-maximize action={} was_maximized={was_maximized} native_queued={native_applied}",
            if was_maximized { "restore" } else { "maximize" }
        );
    }

    fn begin_drag_from_titlebar(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.open || event.button != MouseButton::Left {
            return;
        }
        self.focus_handle.focus(window);
        if event.click_count >= 2 {
            self.toggle_maximize_from_titlebar(window);
        } else {
            let native_queued = begin_window_drag(window);
            eprintln!("[rustshell:gpui:event] window control=drag native_queued={native_queued}");
        }
        cx.notify();
    }

    fn close_from_titlebar(&mut self, window: &mut Window) {
        eprintln!("[rustshell:gpui:event] window control=close");
        window.remove_window();
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.open {
            self.dialog.close();
            eprintln!("[rustshell:gpui:event] settings close");
            self.focus_handle.focus(window);
            cx.notify();
        }
    }

    fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let input = paste_bytes(&text, self.terminal.bracketed_paste());
        let written = self.write_pty(&input);
        eprintln!(
            "[rustshell:gpui:event] paste chars={} bytes={} bracketed={} written={written}",
            text.chars().count(),
            input.len(),
            self.terminal.bracketed_paste()
        );
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.terminal.selection_text()
            && !text.is_empty()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            eprintln!("[rustshell:gpui:event] copy chars={}", text.chars().count());
        }
    }

    fn on_keystroke(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let key = keystroke.key.to_ascii_lowercase();
        let character = keystroke.key_char.clone();
        let ctrl = keystroke.modifiers.control;
        let alt = keystroke.modifiers.alt;
        let shift = keystroke.modifiers.shift;
        if is_settings_chord(
            &keystroke.key,
            keystroke.key_char.as_deref(),
            ctrl,
            alt,
            keystroke.modifiers.platform,
        ) {
            self.toggle_dialog(window, cx);
            return;
        }
        if self.dialog.open {
            match key.as_str() {
                "escape" if !ctrl && !alt => self.close_dialog(window, cx),
                "up" if !ctrl && !alt => {
                    self.dialog.move_selection(-1);
                    cx.notify();
                }
                "down" if !ctrl && !alt => {
                    self.dialog.move_selection(1);
                    cx.notify();
                }
                "home" if !ctrl && !alt => {
                    self.dialog.select_first();
                    cx.notify();
                }
                "end" if !ctrl && !alt => {
                    self.dialog.select_last();
                    cx.notify();
                }
                "tab" if !ctrl && !alt => {
                    self.dialog.move_selection(if shift { -1 } else { 1 });
                    cx.notify();
                }
                "left" if !ctrl && !alt => self.adjust_dialog_row(self.dialog.selected, -1, cx),
                "right" if !ctrl && !alt => self.adjust_dialog_row(self.dialog.selected, 1, cx),
                "enter" | "space" if !ctrl && !alt => {
                    self.activate_dialog_row(self.dialog.selected, cx)
                }
                _ => {}
            }
            return;
        }
        if ctrl && shift && key == "v" {
            self.paste_clipboard(cx);
            return;
        }
        if ctrl && !alt && key == "v" && !shift {
            self.paste_clipboard(cx);
            return;
        }
        if ctrl && shift && key == "c" {
            self.copy_selection(cx);
            return;
        }
        if shift && !ctrl && !alt && (key == "pageup" || key == "pagedown") {
            let direction = if key == "pageup" { 1 } else { -1 };
            self.terminal
                .scroll_display(direction * self.geometry_rows.max(1) as i32);
            cx.notify();
            return;
        }
        let chord = KeyChord {
            key,
            key_char: character,
            ctrl,
            alt,
            shift,
        };
        if let Some(bytes) = encode_key(&chord, self.terminal.application_cursor()) {
            // write_pty logs a failed write. Shell output wakes the timer; no
            // window update is fabricated here.
            let _ = self.write_pty(&bytes);
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.open {
            self.focus_handle.focus(window);
            return;
        }
        if event.button == MouseButton::Right && self.settings.terminal.right_click_paste {
            self.focus_handle.focus(window);
            self.paste_clipboard(cx);
        } else if event.button == MouseButton::Left {
            self.focus_handle.focus(window);
        }
    }

    fn on_scroll(
        &mut self,
        event: &ScrollWheelEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.open {
            return;
        }
        let (_cell_width, line_height, _padding) = self.font_metrics(cx);
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y.trunc() as i32,
            ScrollDelta::Pixels(delta) => self.wheel.push_pixels(f32::from(delta.y), line_height),
        };
        if lines != 0 {
            self.terminal.scroll_display(lines);
            cx.notify();
        }
    }

    fn render_dialog(
        &self,
        viewport_width: f32,
        viewport_height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let card_width = settings_sheet_width(viewport_width);
        let compact = viewport_height < 700.0;
        let display_size = settings_display_size(viewport_height);
        let footer_detail = if self.dialog.failed {
            format!("{}  ·  {}", self.dialog.status, self.profile.name)
        } else {
            self.dialog.status.clone()
        };
        let mut rows = Vec::with_capacity(SETTINGS_ROW_COUNT);
        for row in 0..SETTINGS_ROW_COUNT {
            let selected = row == self.dialog.selected;
            let foreground = if selected { INK } else { ON_PRIMARY };
            let quiet = if selected { INK_MUTE } else { ON_PRIMARY_MUTE };
            let outline = if selected { INK } else { ON_PRIMARY_MUTE };
            let value = setting_value(&self.settings, row, &self.families).to_ascii_uppercase();
            let label = div()
                .id(("setting-label", row))
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .h_full()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(20.0))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(quiet))
                        .child(format!("{:02}", row + 1)),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .line_height(px(20.0))
                        .font_weight(if selected {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(foreground))
                        .child(setting_label(row)),
                );
            let minus = div()
                .id(("setting-minus", row))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(SETTINGS_CONTROL_SIZE))
                .h(px(SETTINGS_CONTROL_SIZE))
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(outline))
                .bg(rgb(if selected {
                    CANVAS_COOL
                } else {
                    CANVAS_NIGHT_SOFT
                }))
                .text_size(px(19.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(foreground))
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style
                            .bg(rgb(CANVAS_LIGHT))
                            .border_color(rgb(CANVAS_LIGHT))
                            .text_color(rgb(INK))
                    } else {
                        style
                            .bg(rgb(CANVAS_COOL))
                            .border_color(rgb(CANVAS_COOL))
                            .text_color(rgb(INK))
                    }
                })
                .active(move |style| {
                    style
                        .bg(rgb(HAIRLINE_ON_LIGHT))
                        .border_color(rgb(HAIRLINE_ON_LIGHT))
                        .text_color(rgb(INK))
                })
                .child("−")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |root: &mut Root,
                              _: &MouseDownEvent,
                              _: &mut Window,
                              cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            root.dialog.selected = row;
                            root.adjust_dialog_row(row, -1, cx);
                        },
                    ),
                );
            let plus = div()
                .id(("setting-plus", row))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(SETTINGS_CONTROL_SIZE))
                .h(px(SETTINGS_CONTROL_SIZE))
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(outline))
                .bg(rgb(if selected {
                    CANVAS_COOL
                } else {
                    CANVAS_NIGHT_SOFT
                }))
                .text_size(px(19.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(foreground))
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style
                            .bg(rgb(CANVAS_LIGHT))
                            .border_color(rgb(CANVAS_LIGHT))
                            .text_color(rgb(INK))
                    } else {
                        style
                            .bg(rgb(CANVAS_COOL))
                            .border_color(rgb(CANVAS_COOL))
                            .text_color(rgb(INK))
                    }
                })
                .active(move |style| {
                    style
                        .bg(rgb(HAIRLINE_ON_LIGHT))
                        .border_color(rgb(HAIRLINE_ON_LIGHT))
                        .text_color(rgb(INK))
                })
                .child("+")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |root: &mut Root,
                              _: &MouseDownEvent,
                              _: &mut Window,
                              cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            root.dialog.selected = row;
                            root.adjust_dialog_row(row, 1, cx);
                        },
                    ),
                );
            let row_element = div()
                .id(("setting-row", row))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_none()
                .w_full()
                .h(px(SETTINGS_ROW_HEIGHT))
                .pl(px(14.0))
                .pr(px(8.0))
                .rounded(px(8.0))
                .border_b_1()
                .border_color(rgb(if selected {
                    HAIRLINE_ON_LIGHT
                } else {
                    HAIRLINE_ON_DARK
                }))
                .bg(rgb(if selected {
                    CANVAS_COOL
                } else {
                    CANVAS_NIGHT_SOFT
                }))
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style.bg(rgb(CANVAS_COOL))
                    } else {
                        style.bg(rgb(0x15151a))
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |root: &mut Root,
                              _: &MouseDownEvent,
                              _: &mut Window,
                              cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            if root.dialog.selected != row {
                                root.dialog.selected = row;
                                cx.notify();
                            }
                        },
                    ),
                )
                .child(label)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .min_w(px(204.0))
                                .text_right()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(foreground))
                                .child(value),
                        )
                        .child(minus)
                        .child(plus),
                );
            rows.push(row_element);
        }
        let close = div()
            .id("settings-close")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(44.0))
            .px(px(20.0))
            .rounded(px(32.0))
            .border_1()
            .border_color(rgb(ON_PRIMARY))
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(ON_PRIMARY))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(rgb(CANVAS_COOL))
                    .border_color(rgb(CANVAS_COOL))
                    .text_color(rgb(INK))
            })
            .active(|style| {
                style
                    .bg(rgb(CANVAS_LIGHT))
                    .border_color(rgb(CANVAS_LIGHT))
                    .text_color(rgb(INK))
            })
            .child("CLOSE   ·   ESC")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.close_dialog(window, cx);
                    },
                ),
            );
        let status_dot = div()
            .flex_none()
            .w(px(7.0))
            .h(px(7.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(ON_PRIMARY))
            .bg(rgb(if self.dialog.failed {
                CANVAS_NIGHT_SOFT
            } else {
                ON_PRIMARY
            }));
        let footer = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(if compact { 6.0 } else { 8.0 }))
            .bg(rgb(CANVAS_NIGHT))
            .border_t_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .px(px(32.0))
            .pt(px(if compact { 10.0 } else { 14.0 }))
            .pb(px(if compact { 14.0 } else { 18.0 }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(status_dot)
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font_weight(if self.dialog.failed {
                                FontWeight::BOLD
                            } else {
                                FontWeight::SEMIBOLD
                            })
                            .text_color(rgb(ON_PRIMARY))
                            .child(footer_detail),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ON_PRIMARY_MUTE))
                    .child("↑↓  选择     ←→  调整     ENTER  切换     CTRL+,  开关     ESC  关闭"),
            );
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_none()
            .w_full()
            .px(px(32.0))
            .pt(px(if compact { 16.0 } else { 24.0 }))
            .pb(px(if compact { 14.0 } else { 18.0 }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(if compact { 4.0 } else { 6.0 }))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY_MUTE))
                            .child("RUSTSHELL    /    MISSION TERMINAL    /    PREFERENCES"),
                    )
                    .child(
                        div()
                            .text_size(px(display_size))
                            .line_height(px(display_size))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .whitespace_nowrap()
                            .child("SETTINGS"),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_PRIMARY_MUTE))
                            .child(format!(
                                "外观与终端行为   ·   PROFILE  /  {}",
                                self.profile.name.to_ascii_uppercase()
                            )),
                    ),
            )
            .child(close);
        let card = div()
            .id("settings-card")
            .flex()
            .flex_col()
            .w(px(card_width))
            .max_h(px((viewport_height - 24.0).max(240.0)))
            .overflow_hidden()
            .font_family(FONT_DISPLAY)
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .rounded(px(4.0))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(32.0))
                    .pb(px(if compact { 10.0 } else { 14.0 }))
                    .children(rows),
            )
            .child(footer);
        div()
            .id("settings-scrim")
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000e6))
            .child(card)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let geometry = self.update_layout(width, height, cx);
        let theme = self
            .settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        let snapshot = self.terminal.snapshot();
        let shaped = shape_frame(&snapshot, &theme);
        let background = theme.background;
        let size = self.settings.appearance.font_size;
        let family = self.settings.appearance.font_family.clone();
        let mut screen = div()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .p(px(geometry.padding))
            .font_family(family)
            .text_size(px(size))
            .overflow_hidden();
        for row in shaped {
            let mut line = div()
                .flex()
                .flex_row()
                .flex_none()
                .h(px(geometry.line_height))
                .line_height(px(geometry.line_height))
                .w_full();
            for run in row {
                let mut span = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h_full()
                    .w(px(run.columns as f32 * geometry.cell_width))
                    .overflow_hidden()
                    .bg(rgb(run.bg))
                    .text_color(rgb(run.fg))
                    .child(run.text);
                if run.bold {
                    span = span.font_weight(FontWeight::BOLD);
                }
                if run.italic {
                    span = span.italic();
                }
                if run.underline {
                    span = span.underline();
                }
                if run.struck {
                    span = span.line_through();
                }
                line = line.child(span);
            }
            screen = screen.child(line);
        }
        let status = match self.exit_status {
            Some(Some(code)) => format!("EXITED / CODE {code}"),
            Some(None) if self.pty.is_none() => "SESSION ENDED".to_owned(),
            _ => format!("GPUI / CONPTY / {} × {}", geometry.columns, geometry.rows),
        };
        // The wordmark is typographic: no boxed badge, gradient or shadow.
        // Inter at heavy weight stands in for D-DIN, which is not bundled.
        let brand = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_none()
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(27.0))
                            .line_height(px(27.0))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .whitespace_nowrap()
                            .child("RUSTSHELL"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(9.0))
                            .line_height(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ON_PRIMARY_MUTE))
                            .whitespace_nowrap()
                            .child("MISSION TERMINAL  /  DESKTOP"),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(1.0))
                    .h(px(28.0))
                    .bg(rgb(HAIRLINE_ON_DARK)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(2.0))
                    .flex_none()
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(9.0))
                            .line_height(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ON_PRIMARY_MUTE))
                            .whitespace_nowrap()
                            .child("ACTIVE PROFILE"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(14.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .whitespace_nowrap()
                            .child(self.profile.name.to_ascii_uppercase()),
                    ),
            );
        // The drag surface and every button are ordinary GPUI client elements.
        // A title-bar press explicitly hands the gesture to the OS move loop;
        // button clicks never depend on native hit-test state.
        let drag_surface = div()
            .id("titlebar-drag")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_1()
            .h_full()
            .pl(px(30.0))
            .pr(px(24.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     event: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        root.begin_drag_from_titlebar(event, window, cx);
                    },
                ),
            )
            .child(brand)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_none()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(5.0))
                            .h(px(5.0))
                            .rounded(px(999.0))
                            .bg(rgb(ON_PRIMARY)),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY_MUTE))
                            .whitespace_nowrap()
                            .child(status),
                    ),
            );
        // One outlined pill for the primary action, as specified by the
        // SpaceX brief: transparent black, white hairline and white caps,
        // with a cooled-white fill and black ink on hover.
        let settings_button = div()
            .id("settings-trigger")
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(10.0))
            .h(px(36.0))
            .w(px(188.0))
            .justify_center()
            .mr(px(20.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(ON_PRIMARY))
            .bg(rgb(CANVAS_NIGHT))
            .cursor_pointer()
            .font_family(FONT_DISPLAY)
            .text_size(px(13.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(ON_PRIMARY))
            .hover(|style| {
                style
                    .bg(rgb(CANVAS_COOL))
                    .border_color(rgb(CANVAS_COOL))
                    .text_color(rgb(INK))
            })
            .active(|style| {
                style
                    .bg(rgb(CANVAS_LIGHT))
                    .border_color(rgb(CANVAS_LIGHT))
                    .text_color(rgb(INK))
            })
            .child("SETTINGS")
            .child(
                div()
                    .text_size(px(10.5))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("CTRL+,"),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.toggle_dialog(window, cx);
                    },
                ),
            );
        // Window controls share the monochrome system. They are compact
        // circular outline buttons, never the old colored hover blocks.
        let minimize = div()
            .id("window-minimize")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(34.0))
            .h(px(34.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(CANVAS_NIGHT))
            .hover(|style| style.bg(rgb(0x151515)).border_color(rgb(ON_PRIMARY_MUTE)))
            .active(|style| style.bg(rgb(0x2a2a30)).border_color(rgb(ON_PRIMARY)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.minimize_from_titlebar(window);
                    },
                ),
            )
            .child(div().w(px(11.0)).h(px(1.0)).bg(rgb(ON_PRIMARY)));
        let maximize_glyph = if window.is_maximized() {
            div()
                .relative()
                .w(px(12.0))
                .h(px(11.0))
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .right(px(0.0))
                        .w(px(9.0))
                        .h(px(8.0))
                        .border_1()
                        .border_color(rgb(ON_PRIMARY)),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(0.0))
                        .left(px(0.0))
                        .w(px(9.0))
                        .h(px(8.0))
                        .border_1()
                        .border_color(rgb(ON_PRIMARY))
                        .bg(rgb(CANVAS_NIGHT)),
                )
        } else {
            div()
                .w(px(10.0))
                .h(px(9.0))
                .border_1()
                .border_color(rgb(ON_PRIMARY))
        };
        let maximize = div()
            .id("window-maximize")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(34.0))
            .h(px(34.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(CANVAS_NIGHT))
            .hover(|style| style.bg(rgb(0x151515)).border_color(rgb(ON_PRIMARY_MUTE)))
            .active(|style| style.bg(rgb(0x2a2a30)).border_color(rgb(ON_PRIMARY)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.toggle_maximize_from_titlebar(window);
                        cx.notify();
                    },
                ),
            )
            .child(maximize_glyph);
        let close = div()
            .id("window-close")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(34.0))
            .h(px(34.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(CANVAS_NIGHT))
            .hover(|style| style.bg(rgb(0x151515)).border_color(rgb(ON_PRIMARY_MUTE)))
            .active(|style| style.bg(rgb(0x2a2a30)).border_color(rgb(ON_PRIMARY)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.close_from_titlebar(window);
                    },
                ),
            )
            .child(
                div()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(21.0))
                    .line_height(px(22.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(ON_PRIMARY))
                    .child("×"),
            );
        let window_controls = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(8.0))
            .pr(px(24.0))
            .child(minimize)
            .child(maximize)
            .child(close);
        let title_bar = div()
            .id("rustshell-titlebar")
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(TITLE_BAR_HEIGHT))
            .bg(rgb(CANVAS_NIGHT))
            .border_b_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .child(drag_surface)
            .child(settings_button)
            .child(window_controls);
        let terminal_area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(geometry.terminal_height))
            .overflow_hidden()
            .bg(rgb((u32::from(background.r) << 16)
                | (u32::from(background.g) << 8)
                | u32::from(background.b)))
            .child(screen);
        let overlay: Option<AnyElement> = if self.dialog.open {
            Some(self.render_dialog(width, height, cx).into_any_element())
        } else {
            None
        };
        div()
            .id("rustshell-root")
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .bg(rgb((u32::from(background.r) << 16)
                | (u32::from(background.g) << 8)
                | u32::from(background.b)))
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     event: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        root.on_mouse_down(event, window, cx);
                    },
                ),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(
                    |root: &mut Root,
                     event: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        root.on_mouse_down(event, window, cx);
                    },
                ),
            )
            .on_scroll_wheel(cx.listener(
                |root: &mut Root,
                 event: &ScrollWheelEvent,
                 window: &mut Window,
                 cx: &mut Context<Self>| {
                    root.on_scroll(event, window, cx);
                },
            ))
            .child(title_bar)
            .child(terminal_area)
            .children(overlay)
    }
}

#[cfg(test)]
mod tests {
    use super::is_settings_chord;

    #[test]
    fn settings_chord_accepts_comma_keys_and_excludes_altgr_and_super() {
        assert!(is_settings_chord(",", Some(","), true, false, false));
        assert!(is_settings_chord(",", None, true, false, false));
        assert!(is_settings_chord("<", Some("<"), true, false, false));
        assert!(is_settings_chord("，", Some("，"), true, false, false));
        assert!(!is_settings_chord(",", Some(","), false, false, false));
        assert!(!is_settings_chord(",", Some(","), true, true, false));
        assert!(!is_settings_chord(",", Some(","), true, false, true));
        assert!(!is_settings_chord("z", Some("z"), true, false, false));
        assert!(!is_settings_chord(".", Some("."), true, false, false));
    }
}
