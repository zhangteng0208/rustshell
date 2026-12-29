#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod cursor;
mod design;
mod directory;
mod docker;
mod panes;
mod remote;
mod ssh;
mod starship;
mod tabs;
mod terminal_input;
mod terminal_view;
mod text_input;
mod updater;

use std::{
    borrow::Cow,
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Application, Bounds, ClipboardItem, Context,
    FocusHandle, FontWeight, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, Render, ScrollDelta, ScrollHandle, ScrollWheelEvent, Subscription, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, svg,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};
use rustshell_settings::{
    ConfigPoll, ConfigWatcher, CursorStyle as ConfiguredCursor, Profile, Settings,
    default_gui_config_path, default_settings_path,
};
use rustshell_term_core::Terminal;

use crate::commands::{CommandPanel, printable_command_text};
use crate::cursor::CursorBlinkState;
use crate::design::{
    CANVAS_COOL, CANVAS_NIGHT, CANVAS_NIGHT_SOFT, CHROME_GLYPH_SIZE, COMMAND_SURFACE_HOVER,
    CONTROL_OUTLINE, FONT_DISPLAY, FONT_MONO, HAIRLINE_ON_DARK, ON_PRIMARY, ON_PRIMARY_MUTE,
    TEXT_MUTED_ON_DARK, chrome_close_glyph, chrome_control, chrome_sidebar_glyph,
};
use crate::directory::DirectoryMenu;
use crate::docker::DockerPanel;
use crate::panes::{
    Axis, KEYBOARD_RESIZE_STEP, PaneId, PaneShortcut, SplitId, Workspace, pane_shortcut,
};
use crate::remote::RemoteContext;
use crate::ssh::{SshKeyAction, SshPanel};
use crate::starship::{ProbeOutcome, StarshipManager};
use crate::tabs::TabSet;
use crate::terminal_input::{TerminalCaret, TerminalIme};
use crate::terminal_view::{
    GridGeometry, KeyChord, TITLE_BAR_HEIGHT, WheelAccumulator, encode_key, fit_pane_grid,
    packed_color, paste_bytes, shape_frame,
};
use crate::text_input::RootInputElement;

const HELP: &str = "RustShell GPUI — experimental native GPUI front end\n\n\
Usage: rustshell-gpui [OPTIONS]\n\
  --config <PATH>   use this TOML configuration (explicit legacy JSON is read-only)\n\
  --profile <ID>    start this terminal profile\n\
  --version         print version\n\
  -h, --help        show this help\n";

const STARTUP_COLUMNS: usize = 80;
const STARTUP_ROWS: usize = 24;
const BRAND_WORDMARK_HEIGHT: f32 = 27.0;
const BRAND_SUBTITLE_HEIGHT: f32 = 11.0;
const BRAND_LOGO_HEIGHT: f32 = BRAND_WORDMARK_HEIGHT + BRAND_SUBTITLE_HEIGHT;
/// Width of the session rail below the title bar. At narrow window sizes it
/// yields space before the terminal itself is compressed past its usable size.
pub(crate) const TAB_SIDEBAR_WIDTH: f32 = 192.0;
const TAB_SIDEBAR_MIN_WORKSPACE: f32 = 240.0;

pub(crate) fn tab_sidebar_width(viewport_width: f32) -> f32 {
    let available = (viewport_width - TAB_SIDEBAR_MIN_WORKSPACE).max(0.0);
    TAB_SIDEBAR_WIDTH.min(available)
}

/// Space reserved for the session rail. Collapsing it releases the full rail
/// width to the terminal and to an open command drawer.
pub(crate) fn session_sidebar_width(viewport_width: f32, open: bool) -> f32 {
    if open {
        tab_sidebar_width(viewport_width)
    } else {
        0.0
    }
}

/// The titlebar mark travels inside the executable so it is available from any
/// working directory and in a standalone release download.
struct EmbeddedAssets;

impl gpui::AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "branding/rustshell-logo.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/branding/rustshell-logo.png"
            )))),
            "icons/config.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/config.svg"
            )))),
            "icons/folder.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/folder.svg"
            )))),
            "icons/update.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/update.svg"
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
    config_bytes: Vec<u8>,
    settings: Settings,
    profile: Profile,
    profile_override: Option<String>,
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

    fn tooltip(&self) -> TitlebarHint {
        match &self.status {
            UpdateStatus::Idle => TitlebarHint {
                title: "检查更新".to_owned(),
                detail: "从 GitHub Releases 检查新版本".to_owned(),
                shortcut: None,
            },
            UpdateStatus::Checking => TitlebarHint {
                title: "正在检查更新".to_owned(),
                detail: "正在连接 GitHub Releases…".to_owned(),
                shortcut: None,
            },
            UpdateStatus::UpToDate => TitlebarHint {
                title: "已是最新版本".to_owned(),
                detail: "点击再次检查 GitHub Releases".to_owned(),
                shortcut: None,
            },
            UpdateStatus::Available => match &self.candidate {
                Some(release) => TitlebarHint {
                    title: format!("安装 v{}", release.version),
                    detail: format!(
                        "发现新版本，约 {:.1} MB；下载后校验并重启",
                        release.size as f64 / 1_048_576.0
                    ),
                    shortcut: None,
                },
                None => TitlebarHint {
                    title: "安装更新".to_owned(),
                    detail: "下载后校验并重启以应用更新".to_owned(),
                    shortcut: None,
                },
            },
            UpdateStatus::Downloading => TitlebarHint {
                title: "正在下载更新".to_owned(),
                detail: self.candidate.as_ref().map_or_else(
                    || "更新完成后将校验文件".to_owned(),
                    |r| format!("正在下载 v{}，完成后校验并重启", r.version),
                ),
                shortcut: None,
            },
            UpdateStatus::Installing => TitlebarHint {
                title: "正在重启".to_owned(),
                detail: "更新助手正在替换程序，等待当前窗口关闭".to_owned(),
                shortcut: None,
            },
            UpdateStatus::Failed(_) if self.candidate.is_some() => TitlebarHint {
                title: "重试安装".to_owned(),
                detail: "现有版本没有被修改；点击重新下载并安装".to_owned(),
                shortcut: None,
            },
            UpdateStatus::Failed(_) => TitlebarHint {
                title: "重试检查".to_owned(),
                detail: "现有版本与终端会话未受影响".to_owned(),
                shortcut: None,
            },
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct TitlebarHint {
    title: String,
    detail: String,
    shortcut: Option<&'static str>,
}

impl TitlebarHint {
    fn settings() -> Self {
        Self {
            title: "设置".to_owned(),
            detail: "打开 config.toml，修改外观、终端和 Starship；保存后自动应用".to_owned(),
            shortcut: Some("Ctrl + ,"),
        }
    }

    fn command_library() -> Self {
        Self {
            title: "命令库".to_owned(),
            detail: "展开或收起右侧命令面板；点一下保存的命令即可填入当前终端".to_owned(),
            shortcut: None,
        }
    }

    fn directory_menu(open: bool) -> Self {
        Self {
            title: "文件目录".to_owned(),
            detail: if open {
                "收起文件目录树；点击其他位置或按 Esc 也可以关闭".to_owned()
            } else {
                "读取当前终端的工作目录，并展开目录树；点击文件夹可逐级浏览".to_owned()
            },
            shortcut: None,
        }
    }

    fn ssh_menu(open: bool) -> Self {
        Self {
            title: "SSH 连接".to_owned(),
            detail: if open {
                "管理已保存的服务器，或点击一条连接在右侧窗格登录".to_owned()
            } else {
                "添加密码或密钥连接；登录后文件目录会显示远程文件".to_owned()
            },
            shortcut: None,
        }
    }

    fn session_sidebar(open: bool) -> Self {
        Self {
            title: if open {
                "收起会话侧栏"
            } else {
                "展开会话侧栏"
            }
            .to_owned(),
            detail: if open {
                "隐藏会话列表，让终端使用更多空间；会话会继续在后台运行".to_owned()
            } else {
                "显示会话列表；点击会话即可切换，终端内容保持原样".to_owned()
            },
            shortcut: None,
        }
    }

    fn docker_menu(open: bool) -> Self {
        Self {
            title: "Docker 容器".to_owned(),
            detail: if open {
                "点击容器即可在 shell 查看日志；Esc 或点击其他位置关闭".to_owned()
            } else {
                "查看当前终端主机的 Docker 容器；点击容器可在 shell 查看日志".to_owned()
            },
            shortcut: None,
        }
    }

    fn command_add() -> Self {
        Self {
            title: "添加命令".to_owned(),
            detail: "点击添加当前命令；说明可选，只用于识别，不会发送到终端".to_owned(),
            shortcut: Some("Enter"),
        }
    }

    fn command_delete(confirming: bool) -> Self {
        if confirming {
            Self {
                title: "确认删除".to_owned(),
                detail: "再次点击移除这条命令；保存失败时原命令库保持不变".to_owned(),
                shortcut: None,
            }
        } else {
            Self {
                title: "删除命令".to_owned(),
                detail: "第一次点击仅进入确认；再次点击才从命令库移除".to_owned(),
                shortcut: None,
            }
        }
    }
}

struct TitlebarHintView(TitlebarHint);

impl TitlebarHintView {
    fn into_any_view(hint: TitlebarHint, cx: &mut App) -> AnyView {
        cx.new(move |_| Self(hint)).into()
    }
}

impl Render for TitlebarHintView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let title = div()
            .font_weight(FontWeight::BOLD)
            .text_size(px(13.0))
            .line_height(px(19.0))
            .text_color(rgb(CANVAS_NIGHT))
            .child(self.0.title.clone());
        let heading = match self.0.shortcut {
            Some(shortcut) => div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(title)
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(0x5a5a5f))
                        .text_size(px(11.0))
                        .line_height(px(18.0))
                        .child(shortcut),
                ),
            None => div().flex().flex_row().items_center().child(title),
        };
        div()
            .w(px(292.0))
            .p(px(12.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(rgb(0xe0e0e8))
            .bg(rgb(ON_PRIMARY))
            .text_color(rgb(CANVAS_NIGHT))
            .child(heading)
            .child(
                div()
                    .mt(px(4.0))
                    .font_family(FONT_DISPLAY)
                    .text_size(px(12.0))
                    .line_height(px(19.0))
                    .text_color(rgb(0x3a3a3f))
                    .child(self.0.detail.clone()),
            )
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
    if std::env::var_os(remote::ASKPASS_ENV).is_some() {
        std::process::exit(if remote::write_askpass_secret() { 0 } else { 1 });
    }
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
    let explicit_config = launch.config_path.is_some();
    let config_path = launch.config_path.unwrap_or_else(default_gui_config_path);
    let settings = if explicit_config {
        Settings::load_gui(&config_path)
    } else {
        Settings::ensure_gui_config(&config_path, &default_settings_path())
    }
    .with_context(|| format!("load configuration {}", config_path.display()))?;
    let config_bytes = std::fs::read(&config_path)
        .with_context(|| format!("read configuration {}", config_path.display()))?;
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
        config_bytes,
        settings,
        profile,
        profile_override: launch.profile_id,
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
            let handled = weak_root
                .update(cx, |root, cx| {
                    root.on_keystroke(&event.keystroke, window, cx)
                })
                .unwrap_or(true);
            if handled {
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
    remote: Option<RemoteContext>,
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
            remote: None,
            geometry_columns: STARTUP_COLUMNS,
            geometry_rows: STARTUP_ROWS,
            wheel: WheelAccumulator::default(),
            cursor_blink: CursorBlinkState::default(),
        }
    }

    fn spawn_ssh(
        id: PaneId,
        context: RemoteContext,
        settings: &Settings,
    ) -> std::result::Result<Self, String> {
        let theme = settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings theme");
        let terminal = Terminal::new(
            STARTUP_COLUMNS,
            STARTUP_ROWS,
            settings.terminal.scrollback,
            theme,
        );
        let mut config = PtyConfig::new(
            remote::ssh_program_path(),
            STARTUP_COLUMNS as u16,
            STARTUP_ROWS as u16,
        );
        config.args = remote::terminal_args(&context).map_err(|error| error.to_string())?;
        config.env = remote::askpass_environment(&context).map_err(|error| error.to_string())?;
        let (session, receiver) =
            PtySession::spawn(&config, None).map_err(|error| format!("启动 SSH 失败：{error}"))?;
        let pid = session.pid();
        eprintln!(
            "[rustshell:gpui:event] pane_spawned pane={id} kind=ssh endpoint={} pid={pid} size={STARTUP_COLUMNS}x{STARTUP_ROWS}",
            context.credential.endpoint()
        );
        Ok(Self {
            id,
            terminal,
            pty: Some(session),
            events: Some(receiver),
            exit_status: None,
            remote: Some(context),
            geometry_columns: STARTUP_COLUMNS,
            geometry_rows: STARTUP_ROWS,
            wheel: WheelAccumulator::default(),
            cursor_blink: CursorBlinkState::default(),
        })
    }
}

#[derive(Clone, Copy)]
struct PaneDrag {
    split: SplitId,
    axis: Axis,
    last_position: f32,
}

/// A tab is one terminal workspace: local splits stay here, while an SSH
/// connection always opens in a fresh tab with its own pane.
struct TerminalTab {
    id: u64,
    title: String,
    workspace: Workspace,
    panes: Vec<PaneView>,
}

impl TerminalTab {
    fn active_pane(&self) -> &PaneView {
        let active = self
            .panes
            .iter()
            .position(|pane| pane.id == self.workspace.active())
            .unwrap_or(0);
        &self.panes[active]
    }
}

struct Root {
    settings: Settings,
    settings_path: PathBuf,
    config_watcher: ConfigWatcher,
    config_last_poll: Instant,
    config_notice: Option<String>,
    config_notice_error: bool,
    config_notice_until: Option<Instant>,
    profile_override: Option<String>,
    profile: Profile,
    tabs: TabSet<TerminalTab>,
    next_tab_id: u64,
    next_local_shell: u32,
    tab_scroll: ScrollHandle,
    session_sidebar_open: bool,
    pty_drain_active: bool,
    pane_drag: Option<PaneDrag>,
    focus_handle: FocusHandle,
    key_interceptor: Option<Subscription>,
    update_ui: UpdateUi,
    update_events: Option<Receiver<UpdateEvent>>,
    update_dir: PathBuf,
    relaunch_args: Vec<String>,
    window_hwnd: Option<isize>,
    starship: StarshipManager,
    command_panel: CommandPanel,
    directory_menu: DirectoryMenu,
    ssh_panel: SshPanel,
    docker_panel: DockerPanel,
    terminal_ime: TerminalIme,
}

impl Root {
    fn new(window: &mut Window, cx: &mut Context<Self>, startup: Startup) -> Self {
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
        let tabs = TabSet::new(TerminalTab {
            id: 1,
            title: "Shell 1".to_owned(),
            workspace,
            panes: vec![first_pane],
        });
        let title = format!("{} — RustShell GPUI", startup.profile.name);
        window.set_window_title(&title);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);
        let config_watcher = ConfigWatcher::new(startup.config_path.clone(), startup.config_bytes);
        let command_panel = CommandPanel::new(&startup.config_path);
        let ssh_panel = SshPanel::new(&startup.config_path);
        let docker_panel = DockerPanel::new();
        let root = Self {
            settings: startup.settings,
            settings_path: startup.config_path,
            config_watcher,
            config_last_poll: Instant::now(),
            config_notice: None,
            config_notice_error: false,
            config_notice_until: None,
            profile_override: startup.profile_override,
            profile: startup.profile,
            tabs,
            next_tab_id: 2,
            next_local_shell: 2,
            tab_scroll: ScrollHandle::new(),
            session_sidebar_open: true,
            pty_drain_active: false,
            pane_drag: None,
            focus_handle,
            key_interceptor: None,
            update_ui: UpdateUi::default(),
            update_events: None,
            update_dir: updater::update_directory(),
            relaunch_args: startup.relaunch_args,
            window_hwnd: native_window_handle(window),
            starship,
            command_panel,
            directory_menu: DirectoryMenu::new(),
            ssh_panel,
            docker_panel,
            terminal_ime: TerminalIme::default(),
        };
        let mut root = root;
        if has_live_event_stream {
            root.ensure_pty_drain(cx);
        }
        let caret_timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let keep_going = this.update(cx, |root, cx| {
                    let blink_enabled = root.settings.terminal.cursor_blink;
                    let terminal_visible = true;
                    let window_active = native_window_is_active(root.window_hwnd);
                    let mut changed = false;
                    if !window_active {
                        changed |= root.cancel_terminal_composition("window_inactive");
                    }
                    for tab in root.tabs.iter_mut() {
                        for pane in &mut tab.panes {
                            changed |= pane.cursor_blink.refresh(
                                blink_enabled,
                                terminal_visible,
                                window_active,
                            );
                        }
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
                    if root.poll_config() {
                        cx.notify();
                    }
                    if root.poll_directory_menu() {
                        cx.notify();
                    }
                    if root.poll_docker_menu() {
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

    fn ensure_pty_drain(&mut self, cx: &mut Context<Self>) {
        let live = self
            .tabs
            .iter()
            .any(|tab| tab.panes.iter().any(|pane| pane.events.is_some()));
        if self.pty_drain_active || !live {
            return;
        }
        self.pty_drain_active = true;
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let keep_going = this.update(cx, |root, cx| {
                    if root.drain_pty() {
                        cx.notify();
                    }
                    let live = root
                        .tabs
                        .iter()
                        .any(|tab| tab.panes.iter().any(|pane| pane.events.is_some()));
                    if !live {
                        root.pty_drain_active = false;
                    }
                    live
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        });
        task.detach();
    }

    fn toggle_session_sidebar(&mut self, cx: &mut Context<Self>) {
        self.cancel_terminal_composition("session_sidebar");
        self.session_sidebar_open = !self.session_sidebar_open;
        self.pane_drag = None;
        eprintln!(
            "[rustshell:gpui:event] session_sidebar toggled open={} tabs={} active={}",
            self.session_sidebar_open,
            self.tabs.len(),
            self.tabs.active().id
        );
        cx.notify();
    }

    /// Move all currently available ConPTY events into the VT engine. The
    /// receiver is nonblocking; no I/O worker ever enters the UI thread.
    fn drain_pty(&mut self) -> bool {
        let mut any_changed = false;
        for pane in self.tabs.iter_mut().flat_map(|tab| tab.panes.iter_mut()) {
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
        self.tabs
            .active()
            .panes
            .iter()
            .position(|pane| pane.id == self.tabs.active().workspace.active())
            .unwrap_or(0)
    }

    fn active_pane(&self) -> &PaneView {
        self.tabs.active().active_pane()
    }

    fn write_pty(&mut self, bytes: &[u8]) -> bool {
        let index = self.active_index();
        let pane = &mut self.tabs.active_mut().panes[index];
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
        let legacy_layout = self.tabs.len() == 1
            && index == 0
            && self.tabs.active().panes.len() == 1
            && self.tabs.active().workspace.zoomed().is_none();
        let pane = &mut self.tabs.active_mut().panes[index];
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
        for pane in self.tabs.iter_mut().flat_map(|tab| tab.panes.iter_mut()) {
            pane.terminal.set_theme(theme.clone());
            pane.terminal
                .set_scrollback(self.settings.terminal.scrollback);
            pane.cursor_blink.wake();
        }
    }

    fn focus_pane(&mut self, pane: PaneId) -> bool {
        self.cancel_terminal_composition("pane_focus");
        let changed = {
            let tab = self.tabs.active_mut();
            let changed = tab.workspace.focus(pane);
            if let Some(view) = tab.panes.iter_mut().find(|view| view.id == pane) {
                view.cursor_blink.wake();
            }
            changed
        };
        if changed {
            self.close_directory_menu();
            self.close_docker_panel();
            eprintln!(
                "[rustshell:gpui:event] pane_focus pane={pane} total={}",
                self.tabs.active().panes.len()
            );
        }
        changed
    }

    fn split_active(&mut self, axis: Axis) -> bool {
        let Some(new_id) = self.tabs.active_mut().workspace.split_active(axis) else {
            eprintln!(
                "[rustshell:gpui:event] pane_split_refused axis={} panes={}",
                axis.label(),
                self.tabs.active().panes.len()
            );
            return false;
        };
        let pane = PaneView::spawn(new_id, &self.profile, &self.settings, &self.starship, false);
        let tab = self.tabs.active_mut();
        tab.panes.push(pane);
        eprintln!(
            "[rustshell:gpui:event] pane_split axis={} pane={new_id} total={}",
            axis.label(),
            tab.panes.len()
        );
        true
    }

    fn spawn_ssh_pane(
        &mut self,
        credential: remote::SshCredential,
        cx: &mut Context<Self>,
    ) -> std::result::Result<PaneId, String> {
        let tab_title = if credential.name.trim().is_empty() {
            credential.endpoint()
        } else {
            credential.name.trim().to_owned()
        };
        let context = RemoteContext::new(
            credential,
            remote::credential_store_path(&self.settings_path),
        );
        let workspace = Workspace::new();
        let pane_id = workspace.active();
        match PaneView::spawn_ssh(pane_id, context, &self.settings) {
            Ok(pane) => {
                let id = self.allocate_tab_id();
                self.cancel_terminal_composition("tab_open_ssh");
                self.close_directory_menu();
                self.close_docker_panel();
                self.pane_drag = None;
                self.command_panel.leave_editor();
                self.tabs.push_active(TerminalTab {
                    id,
                    title: tab_title,
                    workspace,
                    panes: vec![pane],
                });
                self.tab_scroll.scroll_to_item(self.tabs.active_index());
                self.ensure_pty_drain(cx);
                eprintln!(
                    "[rustshell:gpui:event] tab_opened kind=ssh tab={id} pane={pane_id} tabs={}",
                    self.tabs.len()
                );
                Ok(pane_id)
            }
            Err(error) => Err(error),
        }
    }

    fn allocate_tab_id(&mut self) -> u64 {
        let id = self.next_tab_id;
        self.next_tab_id = self.next_tab_id.wrapping_add(1);
        id
    }

    fn open_local_tab(&mut self, cx: &mut Context<Self>) -> bool {
        let workspace = Workspace::new();
        let pane = PaneView::spawn(
            workspace.active(),
            &self.profile,
            &self.settings,
            &self.starship,
            false,
        );
        let id = self.allocate_tab_id();
        let title = format!("Shell {}", self.next_local_shell);
        self.next_local_shell = self.next_local_shell.wrapping_add(1);
        self.cancel_terminal_composition("tab_open_shell");
        self.close_directory_menu();
        self.close_docker_panel();
        self.close_ssh_panel();
        self.command_panel.leave_editor();
        self.pane_drag = None;
        self.tabs.push_active(TerminalTab {
            id,
            title,
            workspace,
            panes: vec![pane],
        });
        self.tab_scroll.scroll_to_item(self.tabs.active_index());
        self.ensure_pty_drain(cx);
        eprintln!(
            "[rustshell:gpui:event] tab_opened kind=shell tab={id} pane=1 tabs={}",
            self.tabs.len()
        );
        true
    }

    fn activate_tab(&mut self, index: usize) -> bool {
        if !self.tabs.activate(index) {
            return false;
        }
        self.cancel_terminal_composition("tab_switch");
        self.close_directory_menu();
        self.close_docker_panel();
        self.close_ssh_panel();
        self.command_panel.leave_editor();
        self.pane_drag = None;
        self.tab_scroll.scroll_to_item(self.tabs.active_index());
        eprintln!(
            "[rustshell:gpui:event] tab_activated tab={} index={} tabs={}",
            self.tabs.active().id,
            self.tabs.active_index(),
            self.tabs.len()
        );
        true
    }

    fn close_tab(&mut self, index: usize) -> bool {
        if self.tabs.len() <= 1 {
            eprintln!("[rustshell:gpui:event] tab_close_refused last=true");
            return false;
        }
        let was_active = index == self.tabs.active_index();
        let Some(closed) = self.tabs.close(index) else {
            return false;
        };
        if was_active {
            self.cancel_terminal_composition("tab_close");
            self.close_directory_menu();
            self.close_docker_panel();
            self.close_ssh_panel();
            self.command_panel.leave_editor();
            self.pane_drag = None;
        }
        self.tab_scroll.scroll_to_item(self.tabs.active_index());
        eprintln!(
            "[rustshell:gpui:event] tab_closed tab={} title={} remaining={} active={}",
            closed.id,
            closed.title,
            self.tabs.len(),
            self.tabs.active().id
        );
        true
    }

    fn close_active_pane(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(closed) = self.tabs.active_mut().workspace.close_active() else {
            eprintln!("[rustshell:gpui:event] pane_close_refused last=true");
            return false;
        };
        let tab = self.tabs.active_mut();
        tab.panes.retain(|pane| pane.id != closed);
        self.pane_drag = None;
        let remaining = tab.panes.len();
        let active = tab.workspace.active();
        self.focus_pane(active);
        eprintln!(
            "[rustshell:gpui:event] pane_closed pane={closed} remaining={} active={}",
            remaining, active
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
        self.close_directory_menu();
        self.close_ssh_panel();
        self.close_docker_panel();
        match command {
            PaneShortcut::New(axis) => {
                if self.split_active(axis) {
                    cx.notify();
                }
            }
            PaneShortcut::Focus(direction) => {
                if let Some(pane) = self.tabs.active_mut().workspace.focus_direction(direction) {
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
                    .tabs
                    .active_mut()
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
                let Some(zoomed) = self.tabs.active_mut().workspace.toggle_zoom() else {
                    return;
                };
                let active = self.tabs.active().workspace.active();
                self.focus_pane(active);
                let total = self.tabs.active().panes.len();
                eprintln!(
                    "[rustshell:gpui:event] pane_zoom zoomed={zoomed} pane={active} total={total}"
                );
                cx.notify();
            }
            PaneShortcut::Equalize => {
                let count = self.tabs.active_mut().workspace.equalize();
                eprintln!("[rustshell:gpui:event] pane_equalize splits={count}");
                cx.notify();
            }
            PaneShortcut::Close => {
                if self.tabs.active().panes.len() > 1 {
                    self.close_active_pane(cx);
                } else {
                    self.close_from_titlebar(window);
                }
            }
        }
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

    fn chrome_height(&self) -> f32 {
        let has_banner =
            self.config_notice.is_some() || self.update_ui.status != UpdateStatus::Idle;
        TITLE_BAR_HEIGHT + if has_banner { 34.0 } else { 0.0 }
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

    fn set_config_notice(&mut self, message: String, error: bool, now: Instant) {
        let compact = message.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut shown: String = compact.chars().take(180).collect();
        if compact.chars().count() > 180 {
            shown.push('…');
        }
        self.config_notice = Some(shown);
        self.config_notice_error = error;
        self.config_notice_until = (!error).then(|| now + Duration::from_millis(3000));
    }

    /// Poll the user's file, never the reverse. Only a complete, valid document
    /// replaces the active settings; a failed parse keeps the terminal usable
    /// and presents a dismissible-by-repair status strip, not a modal dialog.
    fn poll_config(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.config_last_poll) < Duration::from_millis(300) {
            if !self.config_notice_error
                && self.config_notice_until.is_some_and(|until| now >= until)
            {
                self.config_notice = None;
                self.config_notice_until = None;
                return true;
            }
            return false;
        }
        self.config_last_poll = now;
        let mut changed = false;
        match self.config_watcher.poll() {
            ConfigPoll::Unchanged => {}
            ConfigPoll::Reloaded(next) => {
                let next = *next;
                let previous = std::mem::replace(&mut self.settings, next);
                let preset_changed = previous.starship.preset != self.settings.starship.preset;
                let appearance_changed = previous.appearance != self.settings.appearance;
                let terminal_changed = previous.terminal != self.settings.terminal;
                if preset_changed {
                    self.prepare_starship_runtime();
                }
                self.apply_live_settings();
                let desired = self
                    .profile_override
                    .as_deref()
                    .and_then(|id| self.settings.profile(id))
                    .cloned()
                    .or_else(|| self.settings.active_profile().cloned());
                let profiles_changed = previous.profiles != self.settings.profiles
                    || previous.default_profile != self.settings.default_profile;
                if let Some(profile) = desired {
                    self.profile = profile;
                }
                eprintln!(
                    "[rustshell:gpui:event] config reloaded appearance_changed={appearance_changed} terminal_changed={terminal_changed} starship_changed={preset_changed} profiles_changed={profiles_changed} active_profile={} preset={} font={} size={:.1}",
                    self.profile.id,
                    self.settings.starship.preset.id(),
                    self.settings.appearance.font_family,
                    self.settings.appearance.font_size,
                );
                self.set_config_notice(
                    "配置已重新加载 · 外观、终端与 Starship 已生效；Profiles 用于新窗格".into(),
                    false,
                    now,
                );
                changed = true;
            }
            ConfigPoll::Invalid(error) => {
                // Keep last valid settings and all running PTYs untouched.
                eprintln!(
                    "[rustshell:gpui:event] config reload_failed active_unchanged=true error={}",
                    error.replace(['\r', '\n'], " ")
                );
                self.set_config_notice(format!("配置未应用 · {error}"), true, now);
                changed = true;
            }
        }
        if !self.config_notice_error && self.config_notice_until.is_some_and(|until| now >= until) {
            self.config_notice = None;
            self.config_notice_until = None;
            changed = true;
        }
        changed
    }

    fn open_config_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_directory_menu();
        self.close_ssh_panel();
        self.close_docker_panel();
        self.command_panel.leave_editor();
        #[cfg(target_os = "windows")]
        let launched = std::process::Command::new("notepad.exe")
            .arg(&self.settings_path)
            .spawn();
        #[cfg(not(target_os = "windows"))]
        let launched: std::io::Result<std::process::Child> = Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "no editor launcher",
        ));
        match launched {
            Ok(child) => eprintln!(
                "[rustshell:gpui:event] config editor_opened path={} pid={}",
                self.settings_path.display(),
                child.id()
            ),
            Err(error) => {
                eprintln!(
                    "[rustshell:gpui:event] config editor_failed path={} error={error}",
                    self.settings_path.display()
                );
                self.set_config_notice(format!("启动记事本失败 · {error}"), true, Instant::now());
            }
        }
        self.focus_handle.focus(window);
        cx.notify();
    }

    fn minimize_from_titlebar(&mut self, window: &mut Window) {
        self.cancel_terminal_composition("minimize");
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
        if event.button != MouseButton::Left {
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

    fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        self.cancel_terminal_composition("paste");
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

    fn on_keystroke(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.cancel_terminal_composition("key");
        let key = keystroke.key.to_ascii_lowercase();
        let character = keystroke.key_char.clone();
        let ctrl = keystroke.modifiers.control;
        let alt = keystroke.modifiers.alt;
        let shift = keystroke.modifiers.shift;
        match self.on_ssh_panel_key(keystroke, cx) {
            SshKeyAction::Handled => return true,
            SshKeyAction::Input => return false,
            SshKeyAction::Continue => {}
        }
        if self.docker_panel.is_open()
            && key == "escape"
            && !ctrl
            && !alt
            && !keystroke.modifiers.platform
        {
            self.close_docker_panel();
            cx.notify();
            return true;
        }
        if is_settings_chord(
            &keystroke.key,
            keystroke.key_char.as_deref(),
            ctrl,
            alt,
            keystroke.modifiers.platform,
        ) {
            self.open_config_file(window, cx);
            return true;
        }
        if self.directory_menu.is_open()
            && key == "escape"
            && !ctrl
            && !alt
            && !keystroke.modifiers.platform
        {
            if self.directory_menu.has_context_menu() {
                self.dismiss_directory_context_menu(cx);
            } else {
                self.close_directory_menu();
                cx.notify();
            }
            return true;
        }
        if self.command_panel.is_editing() {
            // The command composer owns all text keys until Esc, a click in
            // the terminal, or selecting a saved command. Draft keystrokes
            // never reach the shell, including shortcuts handled below.
            self.on_command_editor_key(keystroke, cx);
            return true;
        }
        if self.command_panel.is_open()
            && key == "escape"
            && !ctrl
            && !alt
            && !keystroke.modifiers.platform
        {
            self.toggle_command_panel(window, cx);
            return true;
        }
        let has_text = character.as_deref().is_some_and(|text| !text.is_empty());
        if let Some(command) = pane_shortcut(&key, ctrl, alt, shift, has_text) {
            self.run_pane_shortcut(command, window, cx);
            return true;
        }
        if ctrl && shift && key == "v" {
            self.paste_clipboard(cx);
            return true;
        }
        if ctrl && !alt && key == "v" && !shift {
            self.paste_clipboard(cx);
            return true;
        }
        if ctrl && shift && key == "c" {
            self.copy_selection(cx);
            return true;
        }
        if shift && !ctrl && !alt && (key == "pageup" || key == "pagedown") {
            let direction = if key == "pageup" { 1 } else { -1 };
            let active = self.active_index();
            let pane = &mut self.tabs.active_mut().panes[active];
            let rows = pane.geometry_rows.max(1) as i32;
            pane.terminal.scroll_display(direction * rows);
            cx.notify();
            return true;
        }
        // Plain text belongs to the native character/IME pipeline. Returning
        // false lets TranslateMessage deliver WM_CHAR or start composition;
        // EntityInputHandler writes only the committed text to the PTY.
        if !ctrl
            && !alt
            && !keystroke.modifiers.platform
            && printable_command_text(&key, character.as_deref()).is_some()
        {
            return false;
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
        true
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_terminal_composition("mouse");
        // Clicks that bubble to the terminal/titlebar leave the library
        // composer. The drawer's own controls stop propagation first.
        if self.directory_menu.has_context_menu() {
            self.dismiss_directory_context_menu(cx);
        }
        self.close_directory_menu();
        self.close_ssh_panel();
        self.close_docker_panel();
        self.command_panel.leave_editor();
        if event.button == MouseButton::Right && self.settings.terminal.right_click_paste {
            self.focus_handle.focus(window);
            self.paste_clipboard(cx);
        } else if event.button == MouseButton::Left {
            self.focus_handle.focus(window);
            self.pane_drag = None;
            let viewport = window.viewport_size();
            let viewport_width = f32::from(viewport.width);
            let width = self.workspace_width(viewport_width);
            let content_height = (f32::from(viewport.height) - self.chrome_height()).max(1.0);
            let x = f32::from(event.position.x)
                - session_sidebar_width(viewport_width, self.session_sidebar_open);
            let y = f32::from(event.position.y) - self.chrome_height();
            if y >= 0.0 && y <= content_height && x >= 0.0 && x <= width {
                let nx = x / width;
                let ny = y / content_height;
                if let Some(handle) = self
                    .tabs
                    .active()
                    .workspace
                    .split_handles()
                    .into_iter()
                    .find(|handle| {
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
                                Axis::Vertical => {
                                    (y - handle.boundary * content_height).abs() <= 5.0
                                }
                            }
                    })
                {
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
                if let Some(pane) = self.tabs.active().workspace.pane_at(nx, ny) {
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
        if event.pressed_button != Some(MouseButton::Left) {
            self.pane_drag = None;
            return;
        }
        let viewport = window.viewport_size();
        let axis_length = if drag.axis == Axis::Horizontal {
            self.workspace_width(f32::from(viewport.width))
        } else {
            f32::from(viewport.height) - self.chrome_height()
        }
        .max(1.0);
        let position = if drag.axis == Axis::Horizontal {
            f32::from(event.position.x)
                - session_sidebar_width(f32::from(viewport.width), self.session_sidebar_open)
        } else {
            f32::from(event.position.y)
        };
        let delta = position - drag.last_position;
        drag.last_position = position;
        self.pane_drag = Some(drag);
        if delta != 0.0
            && let Some(ratio) = self.tabs.active().workspace.split_ratio(drag.split)
            && let Some(ratio) = self
                .tabs
                .active_mut()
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
            let ratio = self
                .tabs
                .active()
                .workspace
                .split_ratio(drag.split)
                .unwrap_or(0.0);
            eprintln!(
                "[rustshell:gpui:event] pane_drag_end split={} ratio={ratio:.4}",
                drag.split
            );
            cx.notify();
        }
    }

    fn on_scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (_cell_width, line_height, _padding) = self.font_metrics(cx);
        let viewport = window.viewport_size();
        let width = self.workspace_width(f32::from(viewport.width));
        let content_height = (f32::from(viewport.height) - self.chrome_height()).max(1.0);
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y) - self.chrome_height();
        if self
            .directory_menu
            .contains_point(x, y, f32::from(viewport.width), content_height)
            || self
                .ssh_panel
                .contains_point(x, y, f32::from(viewport.width), content_height)
            || self
                .docker_panel
                .contains_point(x, y, f32::from(viewport.width), content_height)
        {
            return;
        }
        // The drawer scrolls itself. Never turn its wheel events into hidden
        // terminal scrollback movement underneath the right-hand column.
        let x = x - session_sidebar_width(f32::from(viewport.width), self.session_sidebar_open);
        if x < 0.0 || x >= width || y < 0.0 || y > content_height {
            return;
        }
        let target = self
            .tabs
            .active()
            .workspace
            .pane_at(x / width, y / content_height)
            .unwrap_or_else(|| self.tabs.active().workspace.active());
        let target_index = self
            .tabs
            .active()
            .panes
            .iter()
            .position(|pane| pane.id == target)
            .unwrap_or(0);
        let pane = &mut self.tabs.active_mut().panes[target_index];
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
        let banner = if let Some(notice) = &self.config_notice {
            Some((notice.clone(), self.config_notice_error))
        } else if self.update_ui.status != UpdateStatus::Idle {
            Some((
                format!("{} · {}", self.update_ui.summary(), self.update_ui.detail()),
                matches!(self.update_ui.status, UpdateStatus::Failed(_)),
            ))
        } else {
            None
        };
        let config_banner_height = if banner.is_some() { 34.0 } else { 0.0 };
        let content_height = (height - TITLE_BAR_HEIGHT - config_banner_height).max(1.0);
        let terminal_left = session_sidebar_width(width, self.session_sidebar_open);
        // The floating library drawer is part of the layout, not an overlay
        // hiding live terminal columns. Panes, dividers and pointer hit tests
        // all use the same reduced workspace width while it is open.
        let workspace_width = self.workspace_width(width);
        let command_sidebar_open = self.command_panel.is_open();
        let placements = self.tabs.active().workspace.pane_rects();
        let mut pane_elements: Vec<AnyElement> = Vec::with_capacity(placements.len());
        for placement in placements {
            let Some(index) = self
                .tabs
                .active()
                .panes
                .iter()
                .position(|pane| pane.id == placement.id)
            else {
                continue;
            };
            let left = placement.rect.x * workspace_width;
            let top = placement.rect.y * content_height;
            let pane_width = placement.rect.width * workspace_width;
            let pane_height = placement.rect.height * content_height;
            let geometry = self.resize_pane(index, pane_width, pane_height, cx);
            let tab = self.tabs.active();
            let pane = &tab.panes[index];
            let active = pane.id == tab.workspace.active();
            let snapshot = pane.terminal.snapshot();
            if active && pane.exit_status.is_none() {
                let caret = snapshot.cursor.as_ref().map(|cursor| TerminalCaret {
                    x: terminal_left
                        + left
                        + geometry.padding
                        + cursor.column as f32 * geometry.cell_width,
                    y: TITLE_BAR_HEIGHT
                        + config_banner_height
                        + top
                        + geometry.padding
                        + cursor.row as f32 * geometry.line_height,
                    height: geometry.line_height,
                });
                self.terminal_ime.set_caret(caret);
            }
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
            let cursor_layer: Option<AnyElement> = snapshot
                .cursor
                .as_ref()
                .filter(|_| active && pane.exit_status.is_none() && pane.cursor_blink.visible())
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
            let composition_layer: Option<AnyElement> =
                snapshot.cursor.as_ref().and_then(|cursor| {
                    let preview = self.terminal_ime.composition_for_pane(pane.id)?;
                    let x = geometry.padding + cursor.column as f32 * geometry.cell_width;
                    let y = geometry.padding + cursor.row as f32 * geometry.line_height;
                    Some(
                        div()
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .h(px(geometry.line_height))
                            .flex()
                            .items_center()
                            .bg(rgb(packed_color(theme.background)))
                            .text_color(rgb(packed_color(theme.foreground)))
                            .font_family(family.clone())
                            .text_size(px(size))
                            .line_height(px(geometry.line_height))
                            .whitespace_nowrap()
                            .underline()
                            .child(preview.to_owned())
                            .into_any_element(),
                    )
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
                .children(composition_layer)
                .when(tab.workspace.zoomed() == Some(pane.id), |element| {
                    element.border_1().border_color(rgb(CANVAS_COOL))
                })
                .when(
                    tab.panes.len() > 1 && active && tab.workspace.zoomed().is_none(),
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
        let sidebar_hint = TitlebarHint::session_sidebar(self.session_sidebar_open);
        let sidebar_toggle = chrome_control("session-sidebar-toggle")
            .child(chrome_sidebar_glyph(self.session_sidebar_open))
            .tooltip(move |_, cx| TitlebarHintView::into_any_view(sidebar_hint.clone(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     _: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.toggle_session_sidebar(cx);
                    },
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
            .gap(px(16.0))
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
            .child(sidebar_toggle);
        // Every top-right action — settings, update, the window buttons here
        // and the command library floating below — uses the same circular
        // outline control from `design::chrome_control`. Labels live in the
        // hover hints, leaving the chrome monochrome and free of prose.
        let settings_hint = TitlebarHint::settings();
        let update_hint = self.update_ui.tooltip();
        let settings_button = chrome_control("config-trigger")
            .child(
                svg()
                    .path("icons/config.svg")
                    .w(px(CHROME_GLYPH_SIZE))
                    .h(px(CHROME_GLYPH_SIZE))
                    .text_color(rgb(ON_PRIMARY)),
            )
            .tooltip(move |_, cx| TitlebarHintView::into_any_view(settings_hint.clone(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.open_config_file(window, cx);
                    },
                ),
            );
        let update_button = chrome_control("update-trigger")
            .child(
                svg()
                    .path("icons/update.svg")
                    .w(px(CHROME_GLYPH_SIZE))
                    .h(px(CHROME_GLYPH_SIZE))
                    .text_color(rgb(if self.update_ui.busy() {
                        ON_PRIMARY_MUTE
                    } else {
                        ON_PRIMARY
                    })),
            )
            .tooltip(move |_, cx| TitlebarHintView::into_any_view(update_hint.clone(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     _: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        root.on_update_action(cx);
                        cx.notify();
                    },
                ),
            );
        // Window controls keep their native glyph shapes (a line, an outlined
        // square and a cross) inside the shared circular outline.
        // Minimize on release: the shared :active style clears on mouse-up, and
        // hiding the window on mouse-down would leave no release to clear it.
        let minimize = chrome_control("window-minimize")
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseUpEvent,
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
        let maximize = chrome_control("window-maximize")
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
        let close = chrome_control("window-close")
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
            .child(chrome_close_glyph());
        // One evenly spaced action row: settings and update sit beside the
        // three window buttons instead of floating in separate pill outlines.
        let title_actions = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(8.0))
            .pr(px(24.0))
            .child(settings_button)
            .child(update_button)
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
            .child(title_actions);
        let mut config_banner = div()
            .id("config-status")
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(config_banner_height))
            .px(px(24.0))
            .overflow_hidden()
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .border_b_1()
            .border_color(rgb(if banner.as_ref().is_some_and(|(_, error)| *error) {
                0xfe7715
            } else {
                HAIRLINE_ON_DARK
            }))
            .font_family(FONT_DISPLAY)
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if banner.as_ref().is_some_and(|(_, error)| *error) {
                0xfe7715
            } else {
                CANVAS_COOL
            }));
        if let Some((notice, _)) = banner {
            config_banner =
                config_banner.child(div().overflow_hidden().whitespace_nowrap().child(notice));
        }
        let tab_count = self.tabs.len();
        let active_tab = self.tabs.active_index();
        let mut tab_strip = div()
            .id("terminal-tabs")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .gap(px(6.0))
            .px(px(12.0))
            .pb(px(14.0))
            .overflow_y_scroll()
            .track_scroll(&self.tab_scroll);
        for (index, tab) in self.tabs.iter().enumerate() {
            let tab_id = tab.id;
            let title = tab.title.clone();
            let selected = index == active_tab;
            let mut item = div()
                .id(("terminal-tab", tab_id as usize))
                .flex()
                .flex_row()
                .items_center()
                .flex_none()
                .w_full()
                .h(px(36.0))
                .gap(px(6.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .border_1()
                .cursor_pointer()
                .bg(rgb(if selected {
                    CANVAS_NIGHT_SOFT
                } else {
                    CANVAS_NIGHT
                }))
                .border_color(rgb(if selected {
                    ON_PRIMARY
                } else {
                    HAIRLINE_ON_DARK
                }))
                .hover(move |style| {
                    style
                        .bg(rgb(CANVAS_NIGHT_SOFT))
                        .border_color(rgb(if selected {
                            CANVAS_COOL
                        } else {
                            CONTROL_OUTLINE
                        }))
                })
                .active(move |style| {
                    style
                        .bg(rgb(COMMAND_SURFACE_HOVER))
                        .border_color(rgb(if selected { ON_PRIMARY } else { CANVAS_COOL }))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |root: &mut Root,
                              _: &MouseDownEvent,
                              _: &mut Window,
                              cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            if root.activate_tab(index) {
                                cx.notify();
                            }
                        },
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(rgb(if selected {
                            ON_PRIMARY
                        } else {
                            CONTROL_OUTLINE
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if selected {
                            ON_PRIMARY
                        } else {
                            TEXT_MUTED_ON_DARK
                        }))
                        .child(title.to_uppercase()),
                );
            if tab_count > 1 {
                item = item.child(
                    div()
                        .id(("terminal-tab-close", tab_id as usize))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(15.0))
                        .line_height(px(18.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .hover(|style| style.bg(rgb(CANVAS_COOL)).text_color(rgb(CANVAS_NIGHT)))
                        .active(|style| style.bg(rgb(ON_PRIMARY)).text_color(rgb(CANVAS_NIGHT)))
                        .child("×")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(
                                move |root: &mut Root,
                                      _: &MouseDownEvent,
                                      _: &mut Window,
                                      cx: &mut Context<Self>| {
                                    cx.stop_propagation();
                                    if root.close_tab(index) {
                                        cx.notify();
                                    }
                                },
                            ),
                        ),
                );
            }
            tab_strip = tab_strip.child(item);
        }
        let add_tab = div()
            .id("terminal-tab-add")
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(34.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(ON_PRIMARY))
            .bg(rgb(CANVAS_NIGHT))
            .cursor_pointer()
            .font_family(FONT_DISPLAY)
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(ON_PRIMARY))
            .hover(|style| {
                style
                    .bg(rgb(COMMAND_SURFACE_HOVER))
                    .border_color(rgb(CANVAS_COOL))
            })
            .active(|style| {
                style
                    .bg(rgb(ON_PRIMARY))
                    .border_color(rgb(ON_PRIMARY))
                    .text_color(rgb(CANVAS_NIGHT))
            })
            .child("+  NEW SESSION")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |root: &mut Root,
                     _: &MouseDownEvent,
                     _: &mut Window,
                     cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        if root.open_local_tab(cx) {
                            cx.notify();
                        }
                    },
                ),
            );
        let tab_sidebar = div()
            .id("session-sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(terminal_left))
            .h(px(content_height))
            .overflow_hidden()
            .bg(rgb(CANVAS_NIGHT))
            .border_r_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .w_full()
                    .px(px(12.0))
                    .pt(px(14.0))
                    .pb(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .font_family(FONT_DISPLAY)
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .line_height(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT_MUTED_ON_DARK))
                                    .child("WORKSPACE"),
                            )
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .line_height(px(19.0))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_color(rgb(ON_PRIMARY))
                                    .child("SESSIONS"),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(FONT_MONO)
                            .text_size(px(9.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child(format!("{tab_count:02} OPEN")),
                    ),
            )
            .child(div().w_full().flex_none().px(px(12.0)).child(add_tab))
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .px(px(12.0))
                    .pt(px(12.0))
                    .pb(px(8.0))
                    .child(div().w_full().h(px(1.0)).bg(rgb(HAIRLINE_ON_DARK))),
            )
            .child(tab_strip);
        let divider_elements: Vec<AnyElement> = self
            .tabs
            .active()
            .workspace
            .split_handles()
            .into_iter()
            .map(|handle| {
                let (left, top, width, height) = match handle.axis {
                    Axis::Horizontal => (
                        handle.boundary * workspace_width - 0.5,
                        handle.cross_start * content_height,
                        1.0,
                        handle.cross_extent * content_height,
                    ),
                    Axis::Vertical => (
                        handle.cross_start * workspace_width,
                        handle.boundary * content_height - 0.5,
                        handle.cross_extent * workspace_width,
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
        let command_trigger = self.command_panel.render_trigger(cx);
        let directory_trigger = self.directory_menu.render_trigger(cx);
        let ssh_trigger = self.ssh_panel.render_trigger(cx);
        let docker_trigger = self.docker_panel.render_trigger(cx);
        // Keep the tool buttons over the terminal even while the command
        // drawer is open. The drawer's own trigger closes it; the other
        // buttons stay usable beside it instead of covering its cards.
        let mut terminal_area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(workspace_width))
            .h(px(content_height))
            .overflow_hidden()
            .bg(rgb((u32::from(background.r) << 16)
                | (u32::from(background.g) << 8)
                | u32::from(background.b)))
            .children(pane_elements)
            .children(divider_elements)
            .child(directory_trigger)
            .child(ssh_trigger);
        if let Some(docker_trigger) = docker_trigger {
            terminal_area = terminal_area.child(docker_trigger);
        }
        let mut workspace = div()
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .w_full()
            .h(px(content_height))
            .overflow_hidden()
            .when(self.session_sidebar_open, |workspace| {
                workspace.child(tab_sidebar)
            })
            .child(terminal_area);
        if command_sidebar_open {
            workspace = workspace.child(self.command_panel.render_sidebar(
                width,
                self.session_sidebar_open,
                cx,
            ));
        }
        workspace = workspace.child(command_trigger);
        let directory_menu = self.directory_menu.render_menu(width, content_height, cx);
        let directory_context = self.directory_menu.render_context(width, cx);
        let ssh_menu = self.ssh_panel.render_panel(width, content_height, cx);
        let docker_menu = self.docker_panel.render_panel(width, content_height, cx);
        if let Some(ssh_menu) = ssh_menu {
            workspace = workspace.child(ssh_menu);
        }
        if let Some(docker_menu) = docker_menu {
            workspace = workspace.child(docker_menu);
        }
        if let Some(directory_menu) = directory_menu {
            workspace = workspace.child(directory_menu);
        }
        if let Some(directory_context) = directory_context {
            workspace = workspace.child(directory_context);
        }
        let shell = div()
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
            .when(config_banner_height > 0.0, |element| {
                element.child(config_banner)
            })
            .child(workspace)
            .into_any_element();
        RootInputElement::new(shell, cx.entity()).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource;

    use super::{
        BRAND_LOGO_HEIGHT, BRAND_SUBTITLE_HEIGHT, BRAND_WORDMARK_HEIGHT, EmbeddedAssets,
        TITLE_BAR_HEIGHT, TitlebarHint, UpdateStatus, UpdateUi, is_settings_chord,
        session_sidebar_width, tab_sidebar_width, updater,
    };

    #[test]
    fn session_sidebar_takes_space_before_the_terminal_on_narrow_windows() {
        assert_eq!(tab_sidebar_width(1120.0), 192.0);
        assert_eq!(tab_sidebar_width(464.0), 192.0);
        assert_eq!(tab_sidebar_width(424.0), 184.0);
        assert_eq!(tab_sidebar_width(400.0), 160.0);
        assert_eq!(tab_sidebar_width(240.0), 0.0);
        assert_eq!(tab_sidebar_width(100.0), 0.0);
    }

    #[test]
    fn collapsing_the_session_sidebar_releases_all_of_its_width() {
        assert_eq!(session_sidebar_width(1120.0, true), 192.0);
        assert_eq!(session_sidebar_width(1120.0, false), 0.0);
        assert_eq!(session_sidebar_width(400.0, true), 160.0);
        assert_eq!(session_sidebar_width(400.0, false), 0.0);
        assert_eq!(session_sidebar_width(240.0, true), 0.0);
        assert_eq!(session_sidebar_width(240.0, false), 0.0);
    }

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
    fn config_icon_is_an_embedded_outlined_sliders_glyph() {
        let path = "icons/config.svg";
        let embedded = EmbeddedAssets.load(path).unwrap().unwrap();
        let source = std::str::from_utf8(&embedded).unwrap();
        assert_eq!(
            embedded.as_ref(),
            include_bytes!("../../../assets/icons/config.svg").as_slice()
        );
        assert!(source.contains("viewBox=\"0 0 24 24\""));
        assert!(source.contains("fill=\"none\""));
        assert!(source.contains("stroke=\"#ffffff\""));
        assert_eq!(source.matches("<circle ").count(), 3);
        assert!(!source.contains("<text"));
        assert!(EmbeddedAssets.load("icons/missing.svg").unwrap().is_none());
    }

    #[test]
    fn folder_icon_is_an_embedded_outline_glyph() {
        let path = "icons/folder.svg";
        let embedded = EmbeddedAssets.load(path).unwrap().unwrap();
        let source = std::str::from_utf8(&embedded).unwrap();
        assert_eq!(
            embedded.as_ref(),
            include_bytes!("../../../assets/icons/folder.svg").as_slice()
        );
        assert!(source.contains("viewBox=\"0 0 24 24\""));
        assert!(source.contains("fill=\"none\""));
        assert!(source.contains("stroke=\"#ffffff\""));
        assert!(source.contains("stroke-width=\"1.8\""));
        assert!(source.contains("stroke-linecap=\"round\""));
        assert!(source.contains("stroke-linejoin=\"round\""));
        assert_eq!(source.matches("<path ").count(), 1);
        assert!(!source.contains("<text"));
        assert!(!source.contains("<image"));
    }

    #[test]
    fn update_icon_is_an_embedded_outlined_refresh_glyph() {
        let path = "icons/update.svg";
        let embedded = EmbeddedAssets.load(path).unwrap().unwrap();
        let source = std::str::from_utf8(&embedded).unwrap();
        assert_eq!(
            embedded.as_ref(),
            include_bytes!("../../../assets/icons/update.svg").as_slice()
        );
        assert!(source.contains("viewBox=\"0 0 24 24\""));
        assert!(source.contains("fill=\"none\""));
        assert!(source.contains("stroke=\"#ffffff\""));
        assert!(source.contains("stroke-linecap=\"round\""));
        assert_eq!(source.matches("<path ").count(), 4);
        assert!(!source.contains("<text"));
        assert!(!source.contains("<image"));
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
        assert_eq!(ui.tooltip().title, "检查更新");
        assert!(ui.tooltip().detail.contains("GitHub Releases"));
        assert!(ui.tooltip().shortcut.is_none());
        assert!(!ui.busy());
        assert!(ui.summary().contains(updater::CURRENT_VERSION));
        ui.candidate = Some(release_fixture());
        ui.status = UpdateStatus::Available;
        assert_eq!(ui.tooltip().title, "安装 v0.1.0-alpha.2");
        assert!(ui.tooltip().detail.contains("校验"));
        assert!(ui.summary().contains("发现新版本"));
        assert!(ui.detail().contains("SHA-256"));
        for busy in [
            UpdateStatus::Checking,
            UpdateStatus::Downloading,
            UpdateStatus::Installing,
        ] {
            ui.status = busy;
            assert!(ui.busy());
            assert!(!ui.tooltip().title.contains("安装"));
        }
        ui.status = UpdateStatus::Failed("校验失败".to_owned());
        assert!(!ui.busy());
        assert_eq!(ui.tooltip().title, "重试安装");
        assert!(ui.tooltip().detail.contains("没有被修改"));
        assert!(ui.summary().contains("校验失败"));
        // A failed check has no verified candidate and must never offer install.
        ui.candidate = None;
        assert_eq!(ui.tooltip().title, "重试检查");
        assert!(ui.tooltip().detail.contains("终端会话未受影响"));
        assert!(ui.detail().contains("终端会话未受影响"));
        ui.candidate = Some(release_fixture());
        ui.status = UpdateStatus::UpToDate;
        assert_eq!(ui.tooltip().title, "已是最新版本");
        assert!(ui.tooltip().detail.contains("再次检查"));
        assert!(ui.summary().contains("最新"));
    }

    #[test]
    fn titlebar_hints_distinguish_settings_and_updates_and_explain_in_chinese() {
        let settings = TitlebarHint::settings();
        assert_eq!(settings.title, "设置");
        assert_eq!(settings.shortcut, Some("Ctrl + ,"));
        assert!(settings.detail.contains("config.toml"));
        assert!(settings.detail.contains("保存后自动应用"));
        let update = UpdateUi::default().tooltip();
        assert_eq!(update.title, "检查更新");
        assert_ne!(settings.title, update.title);
        assert_ne!(settings.detail, update.detail);
        assert!(update.shortcut.is_none());
        for hint in [settings, update] {
            assert!(
                hint.title
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
            );
            assert!(
                hint.detail
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
            );
        }
    }
}
