#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cursor;
mod design;
mod panes;
mod settings_dialog;
mod starship;
mod terminal_view;
mod updater;

use std::{
    borrow::Cow,
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use gpui::{
    AnyElement, App, Application, Bounds, ClipboardItem, Context, FocusHandle, FontWeight,
    Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Render,
    ScrollDelta, ScrollWheelEvent, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, img, prelude::*, px, rgb, rgba,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};
use rustshell_settings::{
    CursorStyle as ConfiguredCursor, Profile, Settings, default_settings_path,
};
use rustshell_term_core::Terminal;

use crate::cursor::CursorBlinkState;
use crate::design::{
    CANVAS_COOL, CANVAS_NIGHT, CANVAS_NIGHT_SOFT, CONTROL_OUTLINE, FONT_DISPLAY, HAIRLINE_ON_DARK,
    HAIRLINE_SUBTLE, INK, NIGHT_CONTROL, NIGHT_CONTROL_ACTIVE, NIGHT_CONTROL_HOVER, NIGHT_MENU,
    NIGHT_PANEL, NIGHT_ROW_SELECTED, ON_DARK_SECONDARY, ON_PRIMARY, ON_PRIMARY_MUTE,
    SETTINGS_CARD_PADDING, SETTINGS_COLUMN_GAP, SETTINGS_CONTROL_SIZE,
    SETTINGS_GROUP_HEADER_HEIGHT, SETTINGS_MENU_OPTION_HEIGHT, SETTINGS_ROW_HEIGHT,
    SETTINGS_UPDATE_GAP, SETTINGS_UPDATE_HEIGHT, SWITCH_OFF, settings_display_size,
    settings_header_height, settings_menu_placement, settings_sheet_width,
};
use crate::panes::{
    Axis, KEYBOARD_RESIZE_STEP, PaneId, PaneShortcut, SplitId, Workspace, pane_shortcut,
};
use crate::settings_dialog::{
    SETTINGS_ROW_COUNT, SETTINGS_VISUAL_ORDER, STARSHIP_SETTING_ROW, SettingsDialog, SettingsMenu,
    is_select_row, is_stepper_row, is_toggle_row, monospace_candidates_shape, setting_description,
    setting_label, setting_options, setting_value,
};
use crate::starship::{ProbeOutcome, StarshipManager};
use crate::terminal_view::{
    GridGeometry, KeyChord, TITLE_BAR_HEIGHT, WheelAccumulator, encode_key, fit_pane_grid,
    packed_color, paste_bytes, shape_frame,
};

const HELP: &str = "RustShell GPUI — experimental native GPUI front end\n\n\
Usage: rustshell-gpui [OPTIONS]\n\
  --config <PATH>   use this JSON settings file\n\
  --profile <ID>    start this terminal profile\n\
  --version         print version\n\
  -h, --help        show this help\n";

const STARTUP_COLUMNS: usize = 80;
const STARTUP_ROWS: usize = 24;
const BRAND_WORDMARK_HEIGHT: f32 = 27.0;
const BRAND_SUBTITLE_HEIGHT: f32 = 11.0;
const BRAND_LOGO_HEIGHT: f32 = BRAND_WORDMARK_HEIGHT + BRAND_SUBTITLE_HEIGHT;

/// The titlebar mark travels inside the executable so it is available from any
/// working directory and in a standalone release download.
struct EmbeddedAssets;

impl gpui::AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "branding/rustshell-logo.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/branding/rustshell-logo.png"
            )))),
            _ => Ok(None),
        }
    }

    fn list(&self, _path: &str) -> Result<Vec<gpui::SharedString>> {
        Ok(Vec::new())
    }
}

struct Launch {
    config_path: Option<PathBuf>,
    profile_id: Option<String>,
}

#[derive(Clone)]
struct Startup {
    config_path: PathBuf,
    settings: Settings,
    profile: Profile,
    relaunch_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Failed(String),
}

struct UpdateUi {
    status: UpdateStatus,
    candidate: Option<updater::ReleaseInfo>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            candidate: None,
        }
    }
}

impl UpdateUi {
    fn busy(&self) -> bool {
        matches!(
            self.status,
            UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Installing
        )
    }

    fn button_label(&self) -> String {
        match &self.status {
            UpdateStatus::Idle => "检查更新".to_owned(),
            UpdateStatus::Checking => "正在检查…".to_owned(),
            UpdateStatus::UpToDate => "再次检查".to_owned(),
            UpdateStatus::Available => self.candidate.as_ref().map_or_else(
                || "下载并安装".to_owned(),
                |r| format!("安装 v{}", r.version),
            ),
            UpdateStatus::Downloading => "下载中…".to_owned(),
            UpdateStatus::Installing => "正在重启…".to_owned(),
            UpdateStatus::Failed(_) if self.candidate.is_some() => "重试安装".to_owned(),
            UpdateStatus::Failed(_) => "重试检查".to_owned(),
        }
    }

    fn summary(&self) -> String {
        match &self.status {
            UpdateStatus::Idle => format!(
                "当前版本 v{} · 可检查并安装 GitHub 上的新版本",
                updater::CURRENT_VERSION
            ),
            UpdateStatus::Checking => "正在连接 GitHub Releases…".to_owned(),
            UpdateStatus::UpToDate => "已是最新版本".to_owned(),
            UpdateStatus::Available => self.candidate.as_ref().map_or_else(String::new, |r| {
                format!(
                    "发现新版本 v{}（约 {:.1} MB）",
                    r.version,
                    r.size as f64 / 1_048_576.0
                )
            }),
            UpdateStatus::Downloading => self.candidate.as_ref().map_or_else(
                || "正在下载更新…".to_owned(),
                |r| format!("正在下载 v{} …", r.version),
            ),
            UpdateStatus::Installing => self.candidate.as_ref().map_or_else(
                || "更新助手已启动，正在重启…".to_owned(),
                |r| format!("正在重启以完成 v{} 更新…", r.version),
            ),
            UpdateStatus::Failed(error) => format!("更新未完成：{error}"),
        }
    }

    fn detail(&self) -> String {
        match &self.status {
            UpdateStatus::Idle => {
                "下载前校验版本与 SHA-256，重启窗口后自动替换；不会中断当前终端会话".to_owned()
            }
            UpdateStatus::Checking => "正在查询 GitHub Releases 与更新清单…".to_owned(),
            UpdateStatus::UpToDate => format!(
                "当前 v{} · 发布通道 GitHub Releases / Windows x64",
                updater::CURRENT_VERSION
            ),
            UpdateStatus::Available => format!(
                "当前 v{} · 点击右侧安装，校验 SHA-256 后自动重启",
                updater::CURRENT_VERSION
            ),
            UpdateStatus::Downloading => "正在校验文件大小、SHA-256 与新版本自报版本…".to_owned(),
            UpdateStatus::Installing => {
                "更新助手已启动，正在等待旧窗口关闭并替换可执行文件…".to_owned()
            }
            UpdateStatus::Failed(_) if self.candidate.is_some() => {
                "可点击右侧重试安装；现有版本没有被修改".to_owned()
            }
            UpdateStatus::Failed(_) => "请点击右侧重试；现有版本与终端会话未受影响".to_owned(),
        }
    }
}

enum UpdateEvent {
    Checked(Result<Option<updater::ReleaseInfo>, String>),
    Installed(Result<PathBuf, String>),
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
    let raw_args: Vec<String> = std::env::args().collect();
    if raw_args.get(1).map(String::as_str) == Some("--apply-update") {
        std::process::exit(updater::run_apply_helper(&raw_args[1..]));
    }
    match run() {
        Ok(()) => Ok(()),
        Err(error) => {
            eprintln!("RustShell GPUI: {error:#}");
            Err(error)
        }
    }
}

fn run() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();
    let Some(launch) = parse_launch(raw_args.iter().cloned())? else {
        return Ok(());
    };
    let relaunch_args = raw_args.into_iter().skip(1).collect();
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
        relaunch_args,
    };
    let app = Application::new().with_assets(EmbeddedAssets);
    app.run(move |cx: &mut App| {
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

fn native_window_handle(window: &mut Window) -> Option<isize> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        #[cfg(target_os = "windows")]
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn native_window_is_active(hwnd: Option<isize>) -> bool {
    let Some(hwnd) = hwnd else {
        return false;
    };
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
    }
    // SAFETY: both values are process-lifetime window handles, never dereferenced.
    unsafe { GetForegroundWindow() == hwnd as *mut core::ffi::c_void }
}

#[cfg(not(target_os = "windows"))]
fn native_window_is_active(_hwnd: Option<isize>) -> bool {
    true
}

#[cfg(target_os = "windows")]
fn request_window_close(hwnd: Option<isize>) -> bool {
    const WM_CLOSE: u32 = 0x0010;
    let Some(hwnd) = hwnd else {
        return false;
    };
    unsafe extern "system" {
        fn PostMessageW(
            hwnd: *mut core::ffi::c_void,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
    }
    // SAFETY: this is the HWND captured from this live GPUI window at startup.
    // Queueing WM_CLOSE lets GPUI finish its current dispatch before shutdown,
    // exactly as the title-bar close button and native window smoke tests do.
    unsafe { PostMessageW(hwnd as *mut core::ffi::c_void, WM_CLOSE, 0, 0) != 0 }
}

#[cfg(not(target_os = "windows"))]
fn request_window_close(_hwnd: Option<isize>) -> bool {
    false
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

struct PaneView {
    id: PaneId,
    terminal: Terminal,
    pty: Option<PtySession>,
    events: Option<Receiver<PtyEvent>>,
    exit_status: Option<Option<u32>>,
    geometry_columns: usize,
    geometry_rows: usize,
    wheel: WheelAccumulator,
    cursor_blink: CursorBlinkState,
}

impl PaneView {
    fn spawn(
        id: PaneId,
        profile: &Profile,
        settings: &Settings,
        starship: &StarshipManager,
        announce: bool,
    ) -> Self {
        let theme = settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        let mut terminal = Terminal::new(
            STARTUP_COLUMNS,
            STARTUP_ROWS,
            settings.terminal.scrollback,
            theme,
        );
        let mut config = PtyConfig::new(
            PathBuf::from(&profile.program),
            STARTUP_COLUMNS as u16,
            STARTUP_ROWS as u16,
        );
        let launch = starship.launch_plan(profile, settings.starship.preset);
        config.args = launch.args;
        config.cwd = profile.cwd.as_deref().map(PathBuf::from);
        config.env = launch.environment.into_iter().collect();
        if launch.prompt_enabled {
            eprintln!(
                "[rustshell:gpui:event] starship_prompt pane={id} preset={} profile={}",
                settings.starship.preset.id(),
                profile.id
            );
        }
        let (pty, events, exit_status) = match PtySession::spawn(&config, None) {
            Ok((session, receiver)) => {
                if announce {
                    eprintln!(
                        "[rustshell:gpui] started profile={} program={} pid={} size={}x{}",
                        profile.id,
                        profile.program,
                        session.pid(),
                        STARTUP_COLUMNS,
                        STARTUP_ROWS
                    );
                } else {
                    eprintln!(
                        "[rustshell:gpui:event] pane_spawned pane={id} profile={} pid={} size={}x{}",
                        profile.id,
                        session.pid(),
                        STARTUP_COLUMNS,
                        STARTUP_ROWS
                    );
                }
                (Some(session), Some(receiver), None)
            }
            Err(error) => {
                let message = format!("无法启动终端：{error}\r\n");
                terminal.feed(message.as_bytes());
                eprintln!(
                    "[rustshell:gpui] spawn_failed pane={id} profile={} error={error}",
                    profile.id
                );
                (None, None, Some(None))
            }
        };
        Self {
            id,
            terminal,
            pty,
            events,
            exit_status,
            geometry_columns: STARTUP_COLUMNS,
            geometry_rows: STARTUP_ROWS,
            wheel: WheelAccumulator::default(),
            cursor_blink: CursorBlinkState::default(),
        }
    }
}

#[derive(Clone, Copy)]
struct PaneDrag {
    split: SplitId,
    axis: Axis,
    last_position: f32,
}

struct Root {
    settings: Settings,
    settings_path: PathBuf,
    profile: Profile,
    workspace: Workspace,
    panes: Vec<PaneView>,
    pane_drag: Option<PaneDrag>,
    families: Vec<String>,
    dialog: SettingsDialog,
    focus_handle: FocusHandle,
    key_interceptor: Option<Subscription>,
    update_ui: UpdateUi,
    update_events: Option<Receiver<UpdateEvent>>,
    update_dir: PathBuf,
    relaunch_args: Vec<String>,
    window_hwnd: Option<isize>,
    starship: StarshipManager,
}

impl Root {
    fn new(window: &mut Window, cx: &mut Context<Self>, startup: Startup) -> Self {
        let families = monospace_candidates_shape(
            &cx.text_system().all_font_names(),
            &startup.settings.appearance.font_family,
        );
        let workspace = Workspace::new();
        let mut starship = StarshipManager::new(
            startup
                .config_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("starship"),
        );
        let starship_preset = startup.settings.starship.preset;
        match starship.initialize(starship_preset) {
            ProbeOutcome::Ready {
                version,
                executable,
                prompt_ready,
            } => eprintln!(
                "[rustshell:gpui:event] starship probe_ready version={version} path={} applied={prompt_ready} preset={}",
                executable.display(),
                starship_preset.id()
            ),
            ProbeOutcome::Unavailable => {
                eprintln!("[rustshell:gpui:event] starship probe_unavailable");
            }
            ProbeOutcome::Failed(error) => {
                eprintln!("[rustshell:gpui:event] starship probe_failed error={error}");
            }
        }
        let first_pane = PaneView::spawn(
            workspace.active(),
            &startup.profile,
            &startup.settings,
            &starship,
            true,
        );
        let has_live_event_stream = first_pane.events.is_some();
        let title = format!("{} — RustShell GPUI", startup.profile.name);
        window.set_window_title(&title);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);
        let root = Self {
            settings: startup.settings,
            settings_path: startup.config_path,
            profile: startup.profile,
            workspace,
            panes: vec![first_pane],
            pane_drag: None,
            families,
            dialog: SettingsDialog::default(),
            focus_handle,
            key_interceptor: None,
            update_ui: UpdateUi::default(),
            update_events: None,
            update_dir: updater::update_directory(),
            relaunch_args: startup.relaunch_args,
            window_hwnd: native_window_handle(window),
            starship,
        };
        if has_live_event_stream {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(8))
                        .await;
                    let keep_going = this.update(cx, |root, cx| {
                        if root.drain_pty() {
                            cx.notify();
                        }
                        root.panes.iter().any(|pane| pane.events.is_some())
                    });
                    if !matches!(keep_going, Ok(true)) {
                        break;
                    }
                }
            });
            task.detach();
        }
        let caret_timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let keep_going = this.update(cx, |root, cx| {
                    let blink_enabled = root.settings.terminal.cursor_blink;
                    let terminal_visible = !root.dialog.open;
                    let window_active = native_window_is_active(root.window_hwnd);
                    let mut changed = false;
                    for pane in &mut root.panes {
                        changed |= pane.cursor_blink.refresh(
                            blink_enabled,
                            terminal_visible,
                            window_active,
                        );
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        });
        caret_timer.detach();
        let update_timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep_going = this.update(cx, |root, cx| {
                    if root.poll_update_events() {
                        cx.notify();
                    }
                    if root.poll_starship() {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        });
        update_timer.detach();
        root
    }

    /// Move all currently available ConPTY events into the VT engine. The
    /// receiver is nonblocking; no I/O worker ever enters the UI thread.
    fn drain_pty(&mut self) -> bool {
        let mut any_changed = false;
        for pane in &mut self.panes {
            let mut changed = false;
            let mut closed = None;
            if let Some(events) = &pane.events {
                loop {
                    match events.try_recv() {
                        Ok(PtyEvent::Output(bytes)) => {
                            if !bytes.is_empty() {
                                pane.terminal.feed(&bytes);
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
                pane.events = None;
                pane.exit_status = Some(code);
                pane.pty = None;
                changed = true;
                eprintln!("[rustshell:gpui] pty_closed pane={} code={code:?}", pane.id);
            }
            if changed {
                pane.cursor_blink.wake();
                any_changed = true;
            }
        }
        any_changed
    }

    fn active_index(&self) -> usize {
        self.panes
            .iter()
            .position(|pane| pane.id == self.workspace.active())
            .unwrap_or(0)
    }

    fn active_pane(&self) -> &PaneView {
        &self.panes[self.active_index()]
    }

    fn write_pty(&mut self, bytes: &[u8]) -> bool {
        let index = self.active_index();
        let pane = &mut self.panes[index];
        if pane.exit_status.is_some() || bytes.is_empty() {
            return false;
        }
        let written = pane
            .pty
            .as_ref()
            .is_some_and(|pty| pty.write(bytes).is_ok());
        if written {
            pane.cursor_blink.wake();
        }
        written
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

    fn resize_pane(
        &mut self,
        index: usize,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> GridGeometry {
        let (cell_width, line_height, padding) = self.font_metrics(cx);
        let geometry = fit_pane_grid(width, height, cell_width, line_height, padding);
        let legacy_layout =
            index == 0 && self.panes.len() == 1 && self.workspace.zoomed().is_none();
        let pane = &mut self.panes[index];
        if geometry.columns != pane.geometry_columns || geometry.rows != pane.geometry_rows {
            pane.terminal.resize(geometry.columns, geometry.rows);
            pane.geometry_columns = geometry.columns;
            pane.geometry_rows = geometry.rows;
            if let Some(pty) = pane.pty.as_mut() {
                let _ = pty.resize(geometry.columns as u16, geometry.rows as u16);
            }
            if legacy_layout {
                eprintln!(
                    "[rustshell:gpui] layout cols={} rows={} cell_width={cell_width:.3} line_height={line_height:.3}",
                    geometry.columns, geometry.rows
                );
            } else {
                eprintln!(
                    "[rustshell:gpui:event] pane_layout pane={} cols={} rows={} x={width:.1} y={height:.1} cell_width={cell_width:.3} line_height={line_height:.3}",
                    pane.id, geometry.columns, geometry.rows
                );
            }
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
        for pane in &mut self.panes {
            pane.terminal.set_theme(theme.clone());
            pane.terminal
                .set_scrollback(self.settings.terminal.scrollback);
            pane.cursor_blink.wake();
        }
    }

    fn focus_pane(&mut self, pane: PaneId) -> bool {
        let changed = self.workspace.focus(pane);
        if let Some(view) = self.panes.iter_mut().find(|view| view.id == pane) {
            view.cursor_blink.wake();
        }
        if changed {
            eprintln!(
                "[rustshell:gpui:event] pane_focus pane={pane} total={}",
                self.panes.len()
            );
        }
        changed
    }

    fn split_active(&mut self, axis: Axis) -> bool {
        let Some(new_id) = self.workspace.split_active(axis) else {
            eprintln!(
                "[rustshell:gpui:event] pane_split_refused axis={} panes={}",
                axis.label(),
                self.panes.len()
            );
            return false;
        };
        let pane = PaneView::spawn(new_id, &self.profile, &self.settings, &self.starship, false);
        self.panes.push(pane);
        eprintln!(
            "[rustshell:gpui:event] pane_split axis={} pane={new_id} total={}",
            axis.label(),
            self.panes.len()
        );
        true
    }

    fn close_active_pane(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(closed) = self.workspace.close_active() else {
            eprintln!("[rustshell:gpui:event] pane_close_refused last=true");
            return false;
        };
        self.panes.retain(|pane| pane.id != closed);
        self.pane_drag = None;
        self.focus_pane(self.workspace.active());
        eprintln!(
            "[rustshell:gpui:event] pane_closed pane={closed} remaining={} active={}",
            self.panes.len(),
            self.workspace.active()
        );
        cx.notify();
        true
    }

    fn run_pane_shortcut(
        &mut self,
        command: PaneShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            PaneShortcut::New(axis) => {
                if self.split_active(axis) {
                    cx.notify();
                }
            }
            PaneShortcut::Focus(direction) => {
                if let Some(pane) = self.workspace.focus_direction(direction) {
                    self.focus_pane(pane);
                    eprintln!(
                        "[rustshell:gpui:event] pane_focus_requested direction={} pane={pane}",
                        direction.label()
                    );
                    cx.notify();
                } else {
                    eprintln!(
                        "[rustshell:gpui:event] pane_focus_noop direction={}",
                        direction.label()
                    );
                }
            }
            PaneShortcut::Resize(direction) => {
                if let Some((split, ratio)) = self
                    .workspace
                    .resize_active(direction, KEYBOARD_RESIZE_STEP)
                {
                    eprintln!(
                        "[rustshell:gpui:event] pane_resize direction={} split={split} ratio={ratio:.4}",
                        direction.label()
                    );
                    cx.notify();
                }
            }
            PaneShortcut::ToggleZoom => {
                if let Some(zoomed) = self.workspace.toggle_zoom() {
                    self.focus_pane(self.workspace.active());
                    eprintln!(
                        "[rustshell:gpui:event] pane_zoom zoomed={zoomed} pane={} total={}",
                        self.workspace.active(),
                        self.panes.len()
                    );
                    cx.notify();
                }
            }
            PaneShortcut::Equalize => {
                let count = self.workspace.equalize();
                eprintln!("[rustshell:gpui:event] pane_equalize splits={count}");
                cx.notify();
            }
            PaneShortcut::Close => {
                if self.panes.len() > 1 {
                    self.close_active_pane(cx);
                } else {
                    self.close_from_titlebar(window);
                }
            }
        }
    }

    fn adjust_dialog_row(&mut self, row: usize, direction: i8, cx: &mut Context<Self>) {
        if !self.dialog.open || row >= SETTINGS_ROW_COUNT {
            return;
        }
        if row == STARSHIP_SETTING_ROW && !self.starship.can_select() {
            self.start_starship_probe(cx);
            return;
        }
        self.dialog.close_menu();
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
                if row == STARSHIP_SETTING_ROW {
                    self.prepare_starship_runtime();
                }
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
        if row == STARSHIP_SETTING_ROW && !self.starship.can_select() {
            self.start_starship_probe(cx);
            return;
        }
        if is_select_row(row) {
            let opened = self.dialog.open_menu(&self.settings, row, &self.families);
            eprintln!(
                "[rustshell:gpui:event] settings menu_toggle row={row} label={} open={opened}",
                setting_label(row)
            );
            cx.notify();
            return;
        }
        let result =
            self.dialog
                .activate(&mut self.settings, row, &self.families, &self.settings_path);
        match result {
            Ok(true) => {
                self.apply_live_settings();
                if row == STARSHIP_SETTING_ROW {
                    self.prepare_starship_runtime();
                }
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

    fn choose_dialog_option(&mut self, row: usize, index: usize, cx: &mut Context<Self>) {
        if !self.dialog.open || row >= SETTINGS_ROW_COUNT {
            return;
        }
        let result = self.dialog.choose(
            &mut self.settings,
            row,
            index,
            &self.families,
            &self.settings_path,
        );
        match result {
            Ok(true) => {
                self.apply_live_settings();
                if row == STARSHIP_SETTING_ROW {
                    self.prepare_starship_runtime();
                }
                eprintln!(
                    "[rustshell:gpui:event] settings choose row={row} label={} value={} saved=true",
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

    fn on_update_action(&mut self, cx: &mut Context<Self>) {
        if self.update_ui.busy() {
            return;
        }
        let has_install = self.update_ui.candidate.is_some()
            && matches!(
                self.update_ui.status,
                UpdateStatus::Available | UpdateStatus::Failed(_)
            );
        if has_install {
            self.start_update_install(cx);
        } else {
            self.start_update_check(cx);
        }
    }

    fn start_update_check(&mut self, cx: &mut Context<Self>) {
        if self.update_ui.busy() {
            return;
        }
        let (sender, receiver) = channel();
        self.update_events = Some(receiver);
        self.update_ui.candidate = None;
        self.update_ui.status = UpdateStatus::Checking;
        let current = updater::CURRENT_VERSION;
        eprintln!("[rustshell:gpui:event] update check_started current={current}");
        let spawned = std::thread::Builder::new()
            .name("rustshell-update-check".into())
            .spawn(move || {
                let _ = sender.send(UpdateEvent::Checked(updater::check_releases(current)));
            });
        if let Err(error) = spawned {
            self.update_events = None;
            self.update_ui.status = UpdateStatus::Failed(format!("无法启动更新检查：{error}"));
            eprintln!("[rustshell:gpui:event] update check_worker_failed error={error}");
        }
        cx.notify();
    }

    fn start_update_install(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.update_ui.candidate.clone() else {
            return;
        };
        let (sender, receiver) = channel();
        self.update_events = Some(receiver);
        self.update_ui.status = UpdateStatus::Downloading;
        let update_dir = self.update_dir.clone();
        let relaunch_args = self.relaunch_args.clone();
        let version = release.version.clone();
        eprintln!("[rustshell:gpui:event] update download_started version={version}");
        let spawned = std::thread::Builder::new()
            .name("rustshell-update-install".into())
            .spawn(move || {
                let transport = updater::HttpsTransport;
                let result = updater::download_verified(&transport, &release, &update_dir)
                    .and_then(|staged| {
                        updater::launch_installer(&staged, &release, &update_dir, &relaunch_args)
                    });
                let _ = sender.send(UpdateEvent::Installed(result));
            });
        if let Err(error) = spawned {
            self.update_events = None;
            self.update_ui.status = UpdateStatus::Failed(format!("无法启动下载任务：{error}"));
            eprintln!("[rustshell:gpui:event] update download_worker_failed error={error}");
        }
        cx.notify();
    }

    fn poll_update_events(&mut self) -> bool {
        let Some(events) = self.update_events.take() else {
            return false;
        };
        let event = match events.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => {
                self.update_events = Some(events);
                return false;
            }
            Err(TryRecvError::Disconnected) => {
                self.update_ui.status =
                    UpdateStatus::Failed("更新后台任务意外结束，请重试".to_owned());
                eprintln!("[rustshell:gpui:event] update worker_disconnected");
                return true;
            }
        };
        match event {
            UpdateEvent::Checked(Ok(Some(release))) => {
                eprintln!(
                    "[rustshell:gpui:event] update available version={} size={}",
                    release.version, release.size
                );
                self.update_ui.candidate = Some(release);
                self.update_ui.status = UpdateStatus::Available;
            }
            UpdateEvent::Checked(Ok(None)) => {
                eprintln!(
                    "[rustshell:gpui:event] update up_to_date current={}",
                    updater::CURRENT_VERSION
                );
                self.update_ui.candidate = None;
                self.update_ui.status = UpdateStatus::UpToDate;
            }
            UpdateEvent::Checked(Err(error)) => {
                eprintln!("[rustshell:gpui:event] update check_failed error={error}");
                self.update_ui.candidate = None;
                self.update_ui.status = UpdateStatus::Failed(error);
            }
            UpdateEvent::Installed(Ok(helper)) => {
                let version = self
                    .update_ui
                    .candidate
                    .as_ref()
                    .map_or("unknown", |release| release.version.as_str());
                eprintln!(
                    "[rustshell:gpui:event] update helper_started version={version} path={}",
                    helper.display()
                );
                if request_window_close(self.window_hwnd) {
                    self.update_ui.status = UpdateStatus::Installing;
                    eprintln!(
                        "[rustshell:gpui:event] update restart_close_queued version={version}"
                    );
                } else {
                    let error = "更新助手已启动，但窗口未能自动关闭；请手动关闭 RustShell 完成安装";
                    eprintln!(
                        "[rustshell:gpui:event] update restart_close_failed version={version}"
                    );
                    self.update_ui.status = UpdateStatus::Failed(error.to_owned());
                }
            }
            UpdateEvent::Installed(Err(error)) => {
                eprintln!("[rustshell:gpui:event] update install_failed error={error}");
                self.update_ui.status = UpdateStatus::Failed(error);
            }
        }
        true
    }

    fn start_starship_probe(&mut self, cx: &mut Context<Self>) {
        let was_checking = self.starship.is_checking();
        if self.starship.start_probe() {
            eprintln!("[rustshell:gpui:event] starship probe_started");
        } else if !was_checking {
            eprintln!("[rustshell:gpui:event] starship probe_start_failed");
        }
        cx.notify();
    }

    /// Refresh the optional tool check while the settings sheet or terminal is
    /// visible. A result is applied only to panes spawned after this point.
    fn poll_starship(&mut self) -> bool {
        let preset = self.settings.starship.preset;
        let Some(outcome) = self.starship.poll_probe(preset) else {
            return false;
        };
        match outcome {
            ProbeOutcome::Ready {
                version,
                executable,
                prompt_ready,
            } => eprintln!(
                "[rustshell:gpui:event] starship probe_ready version={version} path={} applied={prompt_ready} preset={}",
                executable.display(),
                preset.id()
            ),
            ProbeOutcome::Unavailable => {
                eprintln!("[rustshell:gpui:event] starship probe_unavailable");
            }
            ProbeOutcome::Failed(error) => {
                eprintln!("[rustshell:gpui:event] starship probe_failed error={error}");
            }
        }
        true
    }

    fn prepare_starship_runtime(&mut self) {
        let preset = self.settings.starship.preset;
        match self.starship.prepare_preset(preset) {
            Ok(prompt_ready) => eprintln!(
                "[rustshell:gpui:event] starship preset_applied preset={} pending_ready={prompt_ready}",
                preset.id()
            ),
            Err(error) => {
                eprintln!("[rustshell:gpui:event] starship preset_apply_failed error={error}");
            }
        }
    }

    fn toggle_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.open {
            self.dialog.close();
            eprintln!("[rustshell:gpui:event] settings close");
        } else {
            self.dialog.open();
            eprintln!("[rustshell:gpui:event] settings open rows={SETTINGS_ROW_COUNT}");
            self.start_starship_probe(cx);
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
        let bracketed = self.active_pane().terminal.bracketed_paste();
        let input = paste_bytes(&text, bracketed);
        let written = self.write_pty(&input);
        eprintln!(
            "[rustshell:gpui:event] paste chars={} bytes={} bracketed={} written={written}",
            text.chars().count(),
            input.len(),
            bracketed
        );
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.active_pane().terminal.selection_text()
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
            if let Some(menu) = self.dialog.menu {
                match key.as_str() {
                    "escape" if !ctrl && !alt => {
                        self.dialog.close_menu();
                        eprintln!(
                            "[rustshell:gpui:event] settings menu_close row={} reason=escape",
                            menu.row
                        );
                    }
                    "up" if !ctrl && !alt => {
                        self.dialog
                            .move_menu_highlight(&self.settings, &self.families, -1);
                    }
                    "down" if !ctrl && !alt => {
                        self.dialog
                            .move_menu_highlight(&self.settings, &self.families, 1);
                    }
                    "home" if !ctrl && !alt => {
                        self.dialog
                            .select_menu_option(&self.settings, &self.families, 0);
                    }
                    "end" if !ctrl && !alt => {
                        let count = setting_options(&self.settings, menu.row, &self.families).len();
                        if count > 0 {
                            self.dialog.select_menu_option(
                                &self.settings,
                                &self.families,
                                count - 1,
                            );
                        }
                    }
                    "enter" | "space" if !ctrl && !alt => {
                        if let Some(open) = self.dialog.menu {
                            self.choose_dialog_option(open.row, open.highlight, cx);
                        }
                    }
                    _ => {}
                }
                cx.notify();
                return;
            }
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
        let has_text = character.as_deref().is_some_and(|text| !text.is_empty());
        if let Some(command) = pane_shortcut(&key, ctrl, alt, shift, has_text) {
            self.run_pane_shortcut(command, window, cx);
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
            let active = self.active_index();
            let pane = &mut self.panes[active];
            let rows = pane.geometry_rows.max(1) as i32;
            pane.terminal.scroll_display(direction * rows);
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
        let application_cursor = self.active_pane().terminal.application_cursor();
        if let Some(bytes) = encode_key(&chord, application_cursor) {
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
            if event.button == MouseButton::Left && self.dialog.menu.take().is_some() {
                cx.notify();
            }
            self.focus_handle.focus(window);
            return;
        }
        if event.button == MouseButton::Right && self.settings.terminal.right_click_paste {
            self.focus_handle.focus(window);
            self.paste_clipboard(cx);
        } else if event.button == MouseButton::Left {
            self.focus_handle.focus(window);
            self.pane_drag = None;
            let viewport = window.viewport_size();
            let width = f32::from(viewport.width).max(1.0);
            let content_height = (f32::from(viewport.height) - TITLE_BAR_HEIGHT).max(1.0);
            let x = f32::from(event.position.x);
            let y = f32::from(event.position.y) - TITLE_BAR_HEIGHT;
            if y >= 0.0 && y <= content_height && x >= 0.0 && x <= width {
                let nx = x / width;
                let ny = y / content_height;
                if let Some(handle) = self.workspace.split_handles().into_iter().find(|handle| {
                    let cross = if handle.axis == Axis::Horizontal {
                        ny
                    } else {
                        nx
                    };
                    let on_cross = cross >= handle.cross_start
                        && cross <= handle.cross_start + handle.cross_extent;
                    on_cross
                        && match handle.axis {
                            Axis::Horizontal => (x - handle.boundary * width).abs() <= 5.0,
                            Axis::Vertical => (y - handle.boundary * content_height).abs() <= 5.0,
                        }
                }) {
                    let position = if handle.axis == Axis::Horizontal {
                        x
                    } else {
                        y
                    };
                    self.pane_drag = Some(PaneDrag {
                        split: handle.id,
                        axis: handle.axis,
                        last_position: position,
                    });
                    eprintln!(
                        "[rustshell:gpui:event] pane_drag_start split={} axis={} position={position:.1}",
                        handle.id,
                        handle.axis.label()
                    );
                    return;
                }
                if let Some(pane) = self.workspace.pane_at(nx, ny) {
                    self.focus_pane(pane);
                }
            }
        }
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.pane_drag else {
            return;
        };
        if self.dialog.open || event.pressed_button != Some(MouseButton::Left) {
            self.pane_drag = None;
            return;
        }
        let viewport = window.viewport_size();
        let axis_length = if drag.axis == Axis::Horizontal {
            f32::from(viewport.width)
        } else {
            f32::from(viewport.height) - TITLE_BAR_HEIGHT
        }
        .max(1.0);
        let position = if drag.axis == Axis::Horizontal {
            f32::from(event.position.x)
        } else {
            f32::from(event.position.y)
        };
        let delta = position - drag.last_position;
        drag.last_position = position;
        self.pane_drag = Some(drag);
        if delta != 0.0
            && let Some(ratio) = self.workspace.split_ratio(drag.split)
            && let Some(ratio) = self
                .workspace
                .set_split_ratio(drag.split, ratio + delta / axis_length)
        {
            eprintln!(
                "[rustshell:gpui:event] pane_drag_move split={} ratio={ratio:.4}",
                drag.split
            );
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(drag) = self.pane_drag.take() {
            let ratio = self.workspace.split_ratio(drag.split).unwrap_or(0.0);
            eprintln!(
                "[rustshell:gpui:event] pane_drag_end split={} ratio={ratio:.4}",
                drag.split
            );
            cx.notify();
        }
    }

    fn on_scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.open {
            return;
        }
        let (_cell_width, line_height, _padding) = self.font_metrics(cx);
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width).max(1.0);
        let content_height = (f32::from(viewport.height) - TITLE_BAR_HEIGHT).max(1.0);
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y) - TITLE_BAR_HEIGHT;
        let target = if x >= 0.0 && x <= width && y >= 0.0 && y <= content_height {
            self.workspace
                .pane_at(x / width, y / content_height)
                .unwrap_or_else(|| self.workspace.active())
        } else {
            self.workspace.active()
        };
        let target_index = self
            .panes
            .iter()
            .position(|pane| pane.id == target)
            .unwrap_or(0);
        let pane = &mut self.panes[target_index];
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y.trunc() as i32,
            ScrollDelta::Pixels(delta) => pane.wheel.push_pixels(f32::from(delta.y), line_height),
        };
        if lines != 0 {
            let max_rows = pane.geometry_rows.max(1);
            let lines = lines.clamp(-(max_rows as i32), max_rows as i32);
            pane.terminal.scroll_display(lines);
            eprintln!(
                "[rustshell:gpui:event] pane_scroll pane={} lines={lines}",
                pane.id
            );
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
        let card_left = (viewport_width - card_width) / 2.0;
        let compact = viewport_height < 700.0;
        let display_size = settings_display_size(viewport_height);
        let header_height = settings_header_height(viewport_height);
        let column_width = (card_width - 2.0 * SETTINGS_CARD_PADDING - SETTINGS_COLUMN_GAP) / 2.0;
        let roomy = column_width >= 360.0;
        let select_width = if roomy { 204.0 } else { 144.0 };
        let menu_width = if roomy { 256.0 } else { 220.0 };
        const PANEL_PADDING: f32 = 4.0;
        const ROW_GAP: f32 = 2.0;
        const PANEL_BORDER: f32 = 1.0;
        let panel_height = 2.0 * (PANEL_PADDING + PANEL_BORDER)
            + SETTINGS_GROUP_HEADER_HEIGHT
            + 6.0 * SETTINGS_ROW_HEIGHT
            + 6.0 * ROW_GAP;
        let footer_detail = if self.dialog.failed {
            format!("{}  ·  {}", self.dialog.status, self.profile.name)
        } else {
            self.dialog.status.clone()
        };

        let mut panels = Vec::with_capacity(2);
        for column in 0..2 {
            let heading = if column == 0 {
                ("外观", "APPEARANCE")
            } else {
                ("终端", "TERMINAL")
            };
            let group_header = div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_none()
                .w_full()
                .h(px(SETTINGS_GROUP_HEADER_HEIGHT))
                .px(px(12.0))
                .child(
                    div()
                        .text_size(px(15.0))
                        .line_height(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ON_PRIMARY))
                        .child(heading.0),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .line_height(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ON_DARK_SECONDARY))
                        .child(heading.1),
                );
            let start_index = if column == 0 { 0 } else { 5 };
            let row_count = if column == 0 { 5 } else { 6 };
            let mut panel_rows = Vec::with_capacity(row_count);
            for offset in 0..row_count {
                let row = SETTINGS_VISUAL_ORDER[start_index + offset];
                let selected = row == self.dialog.selected;
                let foreground = ON_PRIMARY;
                let quiet = ON_DARK_SECONDARY;
                let value = setting_value(&self.settings, row, &self.families).to_ascii_uppercase();

                let mut label = div()
                    .id(("setting-label", row))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(18.0))
                            .font_weight(if selected {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(rgb(foreground))
                            .child(setting_label(row)),
                    );
                if roomy {
                    label = label.child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(quiet))
                            .whitespace_nowrap()
                            .child(if row == STARSHIP_SETTING_ROW {
                                self.starship.status_description()
                            } else {
                                setting_description(row).to_owned()
                            }),
                    );
                }

                let control: AnyElement = if is_stepper_row(row) {
                    let value_width = if row == 6 {
                        if roomy { 104.0 } else { 84.0 }
                    } else {
                        64.0
                    };
                    let mut stepper = div()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_none()
                                .w(px(value_width))
                                .text_right()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(foreground))
                                .child(value.clone()),
                        );
                    for (kind, glyph, direction) in
                        [("setting-minus", "−", -1_i8), ("setting-plus", "+", 1_i8)]
                    {
                        let button = div()
                            .id((kind, row))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .w(px(SETTINGS_CONTROL_SIZE))
                            .h(px(SETTINGS_CONTROL_SIZE))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rgb(CONTROL_OUTLINE))
                            .bg(rgb(NIGHT_CONTROL))
                            .text_size(px(19.0))
                            .line_height(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .cursor_pointer()
                            .hover(|style| {
                                style
                                    .bg(rgb(NIGHT_CONTROL_HOVER))
                                    .border_color(rgb(CANVAS_COOL))
                                    .text_color(rgb(ON_PRIMARY))
                            })
                            .active(|style| {
                                style
                                    .bg(rgb(NIGHT_CONTROL_ACTIVE))
                                    .border_color(rgb(ON_PRIMARY))
                                    .text_color(rgb(ON_PRIMARY))
                            })
                            .child(glyph)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(
                                    move |root: &mut Root,
                                          _: &MouseDownEvent,
                                          _: &mut Window,
                                          cx: &mut Context<Self>| {
                                        cx.stop_propagation();
                                        root.dialog.selected = row;
                                        root.adjust_dialog_row(row, direction, cx);
                                    },
                                ),
                            );
                        stepper = stepper.child(button);
                    }
                    stepper.into_any_element()
                } else if is_toggle_row(row) {
                    let enabled = match row {
                        4 => self.settings.terminal.copy_on_select,
                        5 => self.settings.terminal.cursor_blink,
                        _ => self.settings.terminal.right_click_paste,
                    };
                    let track = div()
                        .id(("setting-switch", row))
                        .relative()
                        .flex_none()
                        .w(px(46.0))
                        .h(px(26.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(rgb(if enabled {
                            CANVAS_COOL
                        } else {
                            CONTROL_OUTLINE
                        }))
                        .bg(rgb(if enabled { CANVAS_COOL } else { SWITCH_OFF }))
                        .child(
                            div()
                                .absolute()
                                .left(px(if enabled { 24.0 } else { 2.0 }))
                                .top(px(3.0))
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(999.0))
                                .bg(rgb(if enabled { INK } else { ON_PRIMARY_MUTE })),
                        );
                    div()
                        .id(("setting-switch-control", row))
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .justify_end()
                        .gap(px(10.0))
                        .h(px(SETTINGS_CONTROL_SIZE))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex_none()
                                .w(px(42.0))
                                .text_right()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if enabled {
                                    ON_PRIMARY
                                } else {
                                    ON_DARK_SECONDARY
                                }))
                                .child(if enabled { "已开启" } else { "已关闭" }),
                        )
                        .child(track)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(
                                move |root: &mut Root,
                                      _: &MouseDownEvent,
                                      _: &mut Window,
                                      cx: &mut Context<Self>| {
                                    cx.stop_propagation();
                                    root.dialog.selected = row;
                                    root.dialog.close_menu();
                                    root.activate_dialog_row(row, cx);
                                },
                            ),
                        )
                        .into_any_element()
                } else if row == STARSHIP_SETTING_ROW && !self.starship.can_select() {
                    let checking = self.starship.is_checking();
                    div()
                        .id("setting-starship-probe")
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(select_width))
                        .h(px(SETTINGS_CONTROL_SIZE))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(rgb(CONTROL_OUTLINE))
                        .bg(rgb(NIGHT_CONTROL))
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if checking {
                            ON_DARK_SECONDARY
                        } else {
                            ON_PRIMARY
                        }))
                        .cursor_pointer()
                        .hover(move |style| {
                            if checking {
                                style
                            } else {
                                style
                                    .bg(rgb(NIGHT_CONTROL_HOVER))
                                    .border_color(rgb(CANVAS_COOL))
                            }
                        })
                        .child(self.starship.probe_button_label())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(
                                move |root: &mut Root,
                                      _: &MouseDownEvent,
                                      _: &mut Window,
                                      cx: &mut Context<Self>| {
                                    cx.stop_propagation();
                                    root.dialog.selected = row;
                                    root.start_starship_probe(cx);
                                },
                            ),
                        )
                        .into_any_element()
                } else {
                    let expanded = self.dialog.menu.is_some_and(|menu| menu.row == row);
                    div()
                        .id(("setting-select", row))
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .w(px(select_width))
                        .h(px(SETTINGS_CONTROL_SIZE))
                        .px(px(12.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(rgb(if expanded {
                            CANVAS_COOL
                        } else {
                            CONTROL_OUTLINE
                        }))
                        .bg(rgb(if expanded {
                            NIGHT_ROW_SELECTED
                        } else {
                            NIGHT_CONTROL
                        }))
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if expanded {
                            ON_PRIMARY
                        } else {
                            ON_PRIMARY_MUTE
                        }))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(value.clone()),
                        )
                        .child(div().flex_none().ml(px(8.0)).child(if expanded {
                            "▴"
                        } else {
                            "▾"
                        }))
                        .hover(|style| {
                            style
                                .bg(rgb(NIGHT_CONTROL_HOVER))
                                .border_color(rgb(CANVAS_COOL))
                                .text_color(rgb(ON_PRIMARY))
                        })
                        .active(|style| {
                            style
                                .bg(rgb(NIGHT_CONTROL_ACTIVE))
                                .border_color(rgb(ON_PRIMARY))
                                .text_color(rgb(ON_PRIMARY))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(
                                move |root: &mut Root,
                                      _: &MouseDownEvent,
                                      _: &mut Window,
                                      cx: &mut Context<Self>| {
                                    cx.stop_propagation();
                                    root.dialog.selected = row;
                                    root.activate_dialog_row(row, cx);
                                },
                            ),
                        )
                        .into_any_element()
                };

                let row_element = div()
                    .id(("setting-row", row))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .w_full()
                    .h(px(SETTINGS_ROW_HEIGHT))
                    .px(px(12.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rgb(if selected { CANVAS_COOL } else { NIGHT_PANEL }))
                    .bg(rgb(if selected {
                        NIGHT_ROW_SELECTED
                    } else {
                        NIGHT_PANEL
                    }))
                    .cursor_pointer()
                    .hover(move |style| {
                        if selected {
                            style.bg(rgb(0x282832))
                        } else {
                            style.bg(rgb(NIGHT_CONTROL))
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
                                let had_menu = root.dialog.menu.take().is_some();
                                if root.dialog.selected != row || had_menu {
                                    root.dialog.selected = row;
                                    cx.notify();
                                }
                            },
                        ),
                    )
                    .child(label)
                    .child(control);
                panel_rows.push(row_element);
            }
            panels.push(
                div()
                    .id(("settings-group", column as usize))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(column_width))
                    .h(px(panel_height))
                    .p(px(PANEL_PADDING))
                    .gap(px(ROW_GAP))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(rgb(HAIRLINE_SUBTLE))
                    .bg(rgb(NIGHT_PANEL))
                    .child(group_header)
                    .children(panel_rows),
            );
        }
        let update_available = self.update_ui.status == UpdateStatus::Available;
        let update_failed = matches!(self.update_ui.status, UpdateStatus::Failed(_));
        let update_busy = self.update_ui.busy();
        let update_dot = if update_failed {
            0xf08a8a
        } else if update_available {
            ON_PRIMARY
        } else {
            ON_DARK_SECONDARY
        };
        let update_action = div()
            .id("update-action")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(SETTINGS_CONTROL_SIZE))
            .px(px(18.0))
            .rounded_full()
            .border_1()
            .border_color(rgb(if update_available {
                CANVAS_COOL
            } else {
                CONTROL_OUTLINE
            }))
            .bg(rgb(if update_available {
                NIGHT_ROW_SELECTED
            } else {
                NIGHT_CONTROL
            }))
            .text_size(px(13.0))
            .line_height(px(18.0))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(if update_busy {
                ON_DARK_SECONDARY
            } else {
                ON_PRIMARY
            }))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(rgb(NIGHT_CONTROL_HOVER))
                    .border_color(rgb(CANVAS_COOL))
                    .text_color(rgb(ON_PRIMARY))
            })
            .active(|style| {
                style
                    .bg(rgb(NIGHT_CONTROL_ACTIVE))
                    .border_color(rgb(ON_PRIMARY))
                    .text_color(rgb(ON_PRIMARY))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     _: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.on_update_action(cx);
                    },
                ),
            )
            .child(self.update_ui.button_label());
        let update_panel = div()
            .id("update-panel")
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(SETTINGS_UPDATE_HEIGHT))
            .px(px(16.0))
            .gap(px(16.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(rgb(if update_available {
                CANVAS_COOL
            } else {
                HAIRLINE_ON_DARK
            }))
            .bg(rgb(if update_available {
                NIGHT_ROW_SELECTED
            } else {
                NIGHT_PANEL
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .text_size(px(10.0))
                            .line_height(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_DARK_SECONDARY))
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(5.0))
                                    .rounded_full()
                                    .bg(rgb(update_dot)),
                            )
                            .child("SOFTWARE UPDATE  /  软件更新"),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if update_failed { 0xf08a8a } else { ON_PRIMARY }))
                            .child(self.update_ui.summary()),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_color(rgb(ON_DARK_SECONDARY))
                            .child(self.update_ui.detail()),
                    ),
            )
            .child(update_action);
        let body = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(SETTINGS_UPDATE_GAP))
            .px(px(SETTINGS_CARD_PADDING))
            .pb(px(if compact { 4.0 } else { 16.0 }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .w_full()
                    .gap(px(SETTINGS_COLUMN_GAP))
                    .children(panels),
            )
            .child(update_panel);

        // A dropdown is painted by the scrim above the clipped sheet. It flips
        // near the footer and its visible window follows the keyboard highlight.
        let menu_overlay: Option<AnyElement> = self.dialog.menu.and_then(|menu: SettingsMenu| {
            let options = setting_options(&self.settings, menu.row, &self.families);
            if options.is_empty() {
                return None;
            }
            let visual_position = SETTINGS_VISUAL_ORDER
                .iter()
                .position(|row| *row == menu.row)
                .unwrap_or(0);
            let column: usize = if visual_position < 5 { 0 } else { 1 };
            let offset = if column == 0 {
                visual_position
            } else {
                visual_position - 5
            };
            let group_x = SETTINGS_CARD_PADDING
                + if column == 1 {
                    column_width + SETTINGS_COLUMN_GAP
                } else {
                    0.0
                };
            let row_top = PANEL_PADDING
                + PANEL_BORDER
                + SETTINGS_GROUP_HEADER_HEIGHT
                + ROW_GAP
                + offset as f32 * (SETTINGS_ROW_HEIGHT + ROW_GAP);
            let trigger_top = (SETTINGS_ROW_HEIGHT - SETTINGS_CONTROL_SIZE) / 2.0;
            let menu_top = header_height + row_top + trigger_top + SETTINGS_CONTROL_SIZE + 8.0;
            let trigger_right = group_x + column_width - PANEL_PADDING - PANEL_BORDER - 12.0;
            let menu_left = (trigger_right - menu_width).max(8.0);
            let placement = settings_menu_placement(viewport_height, menu_top, options.len());
            let visible = placement.visible;
            let start = if menu.highlight >= visible {
                menu.highlight + 1 - visible
            } else {
                0
            };
            let mut items = Vec::with_capacity(visible);
            for (index, option) in options.iter().enumerate().skip(start).take(visible) {
                let highlighted = index == menu.highlight;
                let current = option.is_current(&self.settings);
                let mut item = div()
                    .id(("setting-option", index))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .w_full()
                    .h(px(SETTINGS_MENU_OPTION_HEIGHT))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(rgb(if highlighted {
                        NIGHT_CONTROL_HOVER
                    } else {
                        NIGHT_MENU
                    }))
                    .border_1()
                    .border_color(rgb(if highlighted { CANVAS_COOL } else { NIGHT_MENU }))
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .font_weight(if highlighted {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(ON_PRIMARY))
                    .cursor_pointer()
                    .hover(move |style| {
                        if highlighted {
                            style
                                .bg(rgb(NIGHT_CONTROL_ACTIVE))
                                .border_color(rgb(ON_PRIMARY))
                                .text_color(rgb(ON_PRIMARY))
                        } else {
                            style
                                .bg(rgb(NIGHT_CONTROL))
                                .border_color(rgb(CONTROL_OUTLINE))
                                .text_color(rgb(ON_PRIMARY))
                        }
                    })
                    .child(div().child(option.label().to_owned()));
                if current {
                    item = item.child(
                        div()
                            .flex_none()
                            .ml(px(12.0))
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_DARK_SECONDARY))
                            .child("当前"),
                    );
                }
                let item = item.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |root: &mut Root,
                              _: &MouseDownEvent,
                              _: &mut Window,
                              cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            root.choose_dialog_option(menu.row, index, cx);
                        },
                    ),
                );
                items.push(item);
            }
            let menu_element = div()
                .id("settings-menu")
                .absolute()
                .left(px(card_left + menu_left))
                .top(px(placement.top))
                .flex()
                .flex_col()
                .w(px(menu_width))
                .p(px(4.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(rgb(CONTROL_OUTLINE))
                .bg(rgb(NIGHT_MENU))
                .font_family(FONT_DISPLAY)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        |_: &mut Root,
                         _: &MouseDownEvent,
                         _: &mut Window,
                         cx: &mut Context<Self>| {
                            cx.stop_propagation();
                        },
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .flex_none()
                        .w_full()
                        .h(px(30.0))
                        .px(px(10.0))
                        .text_size(px(10.0))
                        .line_height(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ON_DARK_SECONDARY))
                        .child(format!("选择 · {}", setting_label(menu.row)))
                        .child(format!("{} / {}", menu.highlight + 1, options.len())),
                )
                .children(items);
            if menu.highlight < start || menu.highlight >= start + visible {
                return None;
            }
            Some(menu_element.into_any_element())
        });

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
                    .bg(rgb(NIGHT_CONTROL_HOVER))
                    .border_color(rgb(CANVAS_COOL))
                    .text_color(rgb(ON_PRIMARY))
            })
            .active(|style| {
                style
                    .bg(rgb(NIGHT_CONTROL_ACTIVE))
                    .border_color(rgb(ON_PRIMARY))
                    .text_color(rgb(ON_PRIMARY))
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
        let hint = if self.dialog.menu.is_some() {
            "↑↓  浏览选项     ENTER  确认     ESC  收起菜单"
        } else {
            "↑↓  选择     ←→  调整     ENTER  打开或切换     ESC  关闭     CTRL+,  开关"
        };
        let footer = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(if compact { 6.0 } else { 8.0 }))
            .bg(rgb(CANVAS_NIGHT))
            .border_t_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .px(px(SETTINGS_CARD_PADDING))
            .pt(px(if compact { 10.0 } else { 14.0 }))
            .pb(px(if compact { 8.0 } else { 15.0 }))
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
                    .whitespace_nowrap()
                    .child(hint),
            );
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_none()
            .w_full()
            .h(px(header_height))
            .px(px(SETTINGS_CARD_PADDING))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(if compact { 2.0 } else { 4.0 }))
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
            .relative()
            .flex()
            .flex_col()
            .w(px(card_width))
            .max_h(px((viewport_height - 24.0).max(240.0)))
            .overflow_hidden()
            .font_family(FONT_DISPLAY)
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .rounded(px(12.0))
            .child(header)
            .child(body)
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
            // The popover is a sibling of the clipped sheet. Windowed or
            // flipped choices therefore remain visible above the footer.
            .children(menu_overlay)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let theme = self
            .settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        let background = theme.background;
        let size = self.settings.appearance.font_size;
        let family = self.settings.appearance.font_family.clone();
        let content_height = (height - TITLE_BAR_HEIGHT).max(1.0);
        let placements = self.workspace.pane_rects();
        let mut pane_elements: Vec<AnyElement> = Vec::with_capacity(placements.len());
        for placement in placements {
            let Some(index) = self.panes.iter().position(|pane| pane.id == placement.id) else {
                continue;
            };
            let left = placement.rect.x * width;
            let top = placement.rect.y * content_height;
            let pane_width = placement.rect.width * width;
            let pane_height = placement.rect.height * content_height;
            let geometry = self.resize_pane(index, pane_width, pane_height, cx);
            let pane = &self.panes[index];
            let snapshot = pane.terminal.snapshot();
            let shaped = shape_frame(&snapshot, &theme);
            let mut screen = div()
                .flex()
                .flex_col()
                .w_full()
                .h_full()
                .p(px(geometry.padding))
                .font_family(family.clone())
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
            let active = pane.id == self.workspace.active();
            let cursor_layer: Option<AnyElement> = snapshot
                .cursor
                .as_ref()
                .filter(|_| {
                    active
                        && !self.dialog.open
                        && pane.exit_status.is_none()
                        && pane.cursor_blink.visible()
                })
                .map(|cursor| {
                    let ink = rgb(packed_color(theme.cursor));
                    let x = geometry.padding + cursor.column as f32 * geometry.cell_width;
                    let y = geometry.padding + cursor.row as f32 * geometry.line_height;
                    match self.settings.terminal.cursor_style {
                        ConfiguredCursor::Block => div()
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .w(px(geometry.cell_width))
                            .h(px(geometry.line_height))
                            .bg(ink)
                            .into_any_element(),
                        ConfiguredCursor::Beam => {
                            let thickness = (geometry.cell_width * 0.18).clamp(1.5, 3.0);
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(y))
                                .w(px(thickness))
                                .h(px(geometry.line_height))
                                .bg(ink)
                                .into_any_element()
                        }
                        ConfiguredCursor::Underline => {
                            let thickness = (geometry.cell_width * 0.18).clamp(1.5, 3.0);
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(y + geometry.line_height - thickness))
                                .w(px(geometry.cell_width))
                                .h(px(thickness))
                                .bg(ink)
                                .into_any_element()
                        }
                    }
                });
            let pane_element = div()
                .id(("terminal-pane", pane.id as usize))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(pane_width))
                .h(px(pane_height))
                .overflow_hidden()
                .bg(rgb((u32::from(background.r) << 16)
                    | (u32::from(background.g) << 8)
                    | u32::from(background.b)))
                .child(screen)
                .children(cursor_layer)
                .when(self.workspace.zoomed() == Some(pane.id), |element| {
                    element.border_1().border_color(rgb(CANVAS_COOL))
                })
                .when(
                    self.panes.len() > 1 && active && self.workspace.zoomed().is_none(),
                    |element| element.border_1().border_color(rgb(CONTROL_OUTLINE)),
                )
                .into_any_element();
            pane_elements.push(pane_element);
        }
        // The mark spans the full lockup: wordmark line height plus subtitle
        // line height. Both columns start at the same top edge and end together.
        // Inter at heavy weight stands in for D-DIN, which is not bundled.
        let brand = div()
            .flex()
            .flex_row()
            .items_start()
            .flex_none()
            .gap(px(10.0))
            .child(
                img("branding/rustshell-logo.png")
                    .flex_none()
                    .w(px(BRAND_LOGO_HEIGHT))
                    .h(px(BRAND_LOGO_HEIGHT))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_none()
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(BRAND_WORDMARK_HEIGHT))
                            .line_height(px(BRAND_WORDMARK_HEIGHT))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .whitespace_nowrap()
                            .child("RUSTSHELL"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(9.0))
                            .line_height(px(BRAND_SUBTITLE_HEIGHT))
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
            .child(brand);
        // The title bar keeps one quiet, outlined action. Its hover and press
        // states raise the dark surface while keeping the white label legible.
        let settings_button = div()
            .id("settings-trigger")
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .h(px(36.0))
            .w(px(132.0))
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
                    .bg(rgb(NIGHT_CONTROL_HOVER))
                    .border_color(rgb(CANVAS_COOL))
                    .text_color(rgb(ON_PRIMARY))
            })
            .active(|style| {
                style
                    .bg(rgb(NIGHT_CONTROL_ACTIVE))
                    .border_color(rgb(ON_PRIMARY))
                    .text_color(rgb(ON_PRIMARY))
            })
            .child("SETTINGS")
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
        let divider_elements: Vec<AnyElement> = self
            .workspace
            .split_handles()
            .into_iter()
            .map(|handle| {
                let (left, top, width, height) = match handle.axis {
                    Axis::Horizontal => (
                        handle.boundary * width - 0.5,
                        handle.cross_start * content_height,
                        1.0,
                        handle.cross_extent * content_height,
                    ),
                    Axis::Vertical => (
                        handle.cross_start * width,
                        handle.boundary * content_height - 0.5,
                        handle.cross_extent * width,
                        1.0,
                    ),
                };
                let divider = div()
                    .id(("pane-divider", handle.id as usize))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .h(px(height))
                    .bg(rgb(CONTROL_OUTLINE))
                    .hover(|style| style.bg(rgb(CANVAS_COOL)));
                match handle.axis {
                    Axis::Horizontal => divider.cursor_col_resize().into_any_element(),
                    Axis::Vertical => divider.cursor_row_resize().into_any_element(),
                }
            })
            .collect();
        let terminal_area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(content_height))
            .overflow_hidden()
            .bg(rgb((u32::from(background.r) << 16)
                | (u32::from(background.g) << 8)
                | u32::from(background.b)))
            .children(pane_elements)
            .children(divider_elements);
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
            .on_mouse_move(cx.listener(
                |root: &mut Root,
                 event: &MouseMoveEvent,
                 window: &mut Window,
                 cx: &mut Context<Self>| {
                    root.on_mouse_move(event, window, cx);
                },
            ))
            .capture_any_mouse_up(cx.listener(
                |root: &mut Root,
                 event: &MouseUpEvent,
                 _window: &mut Window,
                 cx: &mut Context<Self>| {
                    root.on_mouse_up(event, cx);
                },
            ))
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
    use gpui::AssetSource;

    use super::{
        BRAND_LOGO_HEIGHT, BRAND_SUBTITLE_HEIGHT, BRAND_WORDMARK_HEIGHT, EmbeddedAssets,
        TITLE_BAR_HEIGHT, UpdateStatus, UpdateUi, is_settings_chord, updater,
    };

    #[test]
    fn titlebar_logo_is_embedded_as_a_square_brand_mark() {
        let path = "branding/rustshell-logo.png";
        let embedded = EmbeddedAssets.load(path).unwrap().unwrap();
        assert_eq!(
            embedded.as_ref(),
            include_bytes!("../../../assets/branding/rustshell-logo.png").as_slice()
        );
        assert_eq!(&embedded[..8], b"\x89PNG\r\n\x1a\n");
        let width = u32::from_be_bytes(embedded[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(embedded[20..24].try_into().unwrap());
        assert_eq!((width, height), (1024, 1024));
        assert_eq!(BRAND_WORDMARK_HEIGHT, 27.0);
        assert_eq!(BRAND_SUBTITLE_HEIGHT, 11.0);
        assert_eq!(
            BRAND_LOGO_HEIGHT,
            BRAND_WORDMARK_HEIGHT + BRAND_SUBTITLE_HEIGHT,
            "the logo must match the stacked wordmark and subtitle height"
        );
        assert_eq!(BRAND_LOGO_HEIGHT, 38.0);
        const {
            assert!(
                BRAND_LOGO_HEIGHT <= TITLE_BAR_HEIGHT,
                "the square mark must fit inside the title bar"
            );
        }
        assert!(
            EmbeddedAssets
                .load("branding/missing.png")
                .unwrap()
                .is_none()
        );
    }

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

    fn release_fixture() -> updater::ReleaseInfo {
        updater::ReleaseInfo {
            version: "0.1.0-alpha.2".to_owned(),
            tag: "v0.1.0-alpha.2".to_owned(),
            notes_url: "https://github.com/zhangteng0208/rustshell/releases".to_owned(),
            download_url: "https://github.com/zhangteng0208/rustshell/releases/download/v0.1.0-alpha.2/rustshell-gpui.exe".to_owned(),
            size: 9_000_000,
            sha256: "a".repeat(64),
        }
    }

    #[test]
    fn update_ui_keeps_progress_honest_and_only_offers_retry_when_safe() {
        let mut ui = UpdateUi::default();
        assert_eq!(ui.button_label(), "检查更新");
        assert!(!ui.busy());
        assert!(ui.summary().contains(updater::CURRENT_VERSION));
        ui.candidate = Some(release_fixture());
        ui.status = UpdateStatus::Available;
        assert_eq!(ui.button_label(), "安装 v0.1.0-alpha.2");
        assert!(ui.summary().contains("发现新版本"));
        assert!(ui.detail().contains("SHA-256"));
        for busy in [
            UpdateStatus::Checking,
            UpdateStatus::Downloading,
            UpdateStatus::Installing,
        ] {
            ui.status = busy;
            assert!(ui.busy());
            assert!(!ui.button_label().contains("安装"));
        }
        ui.status = UpdateStatus::Failed("校验失败".to_owned());
        assert!(!ui.busy());
        assert_eq!(ui.button_label(), "重试安装");
        assert!(ui.summary().contains("校验失败"));
        // A failed check has no verified candidate and must never offer install.
        ui.candidate = None;
        assert_eq!(ui.button_label(), "重试检查");
        assert!(ui.detail().contains("终端会话未受影响"));
        ui.candidate = Some(release_fixture());
        ui.status = UpdateStatus::UpToDate;
        assert_eq!(ui.button_label(), "再次检查");
        assert!(ui.summary().contains("最新"));
    }
}
