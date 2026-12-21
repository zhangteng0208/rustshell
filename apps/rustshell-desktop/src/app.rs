//! Window lifecycle, input translation and PTY pumping for RustShell.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};
use rustshell_settings::{CursorStyle, Profile, Settings};
use rustshell_term_core::{
    CursorShape, MouseButton as TermMouseButton, MouseEvent as TermMouseEvent,
    MouseModifiers as TermMouseModifiers, SearchMatch, SelectionKind, Terminal, TerminalEvent,
    TerminalTheme,
};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    ElementState, Ime, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Icon, Window, WindowId};

use crate::cursor_blink::CursorBlink;
use crate::latency::LatencyTrace;
use crate::profile_picker::ProfilePicker;
use crate::render::{
    overlay_ime, overlay_profile_picker, overlay_search_bar, overlay_settings,
    overlay_theme_editor, overlay_wt_import, ProfilePickerView, RenderOutcome, Renderer,
    SettingsView, TabOverflowButton, TabView, ThemeEditorView, WtImportView,
};
use crate::settings_ui::{
    activate_setting, adjust_font_family, adjust_setting, adjust_theme_preset, zoom_font, FontZoom,
    SettingsPanel, SETTINGS_ROW_COUNT,
};
use crate::tab_window::{tab_window as compute_tab_window, TabWindow};
use crate::theme_editor::{
    adjust_theme_color, color_label, theme_color, theme_history_shortcut, ColorReset, HexSubmit,
    ThemeHistoryAction, THEME_COLOR_COUNT, THEME_EDITOR_VISIBLE_ROWS,
};
use crate::wt_import_ui::{
    default_windows_terminal_settings_path, load_import_candidate, WtImportPreview,
    WT_IMPORT_PAGE_LINES,
};

const WINDOW_ICON_SIZE: u32 = 256;
const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/rustshell-icon-256.rgba");

fn window_icon() -> Option<Icon> {
    Icon::from_rgba(
        WINDOW_ICON_RGBA.to_vec(),
        WINDOW_ICON_SIZE,
        WINDOW_ICON_SIZE,
    )
    .ok()
}

#[derive(Clone, Copy, Debug)]
pub enum UserEvent {
    Wake,
}

#[derive(Default)]
struct SearchState {
    open: bool,
    query: String,
    matches: Vec<SearchMatch>,
    current: Option<usize>,
    error: Option<String>,
}

impl SearchState {
    fn reset(&mut self) {
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.current = None;
        self.error = None;
    }

    fn status(&self) -> String {
        if self.error.is_some() {
            String::from("搜索过长")
        } else if self.query.is_empty() {
            String::from("输入文本")
        } else if self.matches.is_empty() {
            String::from("无匹配")
        } else {
            match self.current {
                Some(index) => format!("{}/{}", index + 1, self.matches.len()),
                None => format!("0/{}", self.matches.len()),
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ClickRecord {
    at: Instant,
    column: usize,
    row: usize,
    count: u8,
}

struct TabMeta {
    id: u64,
    label: String,
    exited: bool,
}

#[derive(Clone, Copy, Debug)]
struct TabDrag {
    id: u64,
}

/// A background tab keeps its terminal and PTY alive but releases the
/// foreground-only input, IME, selection and mouse state.
struct ParkedSession {
    id: u64,
    terminal: Option<Terminal>,
    pty: Option<PtySession>,
    pty_rx: Option<std::sync::mpsc::Receiver<PtyEvent>>,
    pty_closed: bool,
    profile_name: String,
    profile_id: String,
    search: SearchState,
    scroll_remainder: f32,
}

struct SpawnedSession {
    terminal: Terminal,
    pty: Option<PtySession>,
    pty_rx: Option<std::sync::mpsc::Receiver<PtyEvent>>,
    start_failed: bool,
}

pub struct App {
    settings_path: PathBuf,
    settings: Settings,
    profile_override: Option<String>,
    proxy: EventLoopProxy<UserEvent>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    terminal: Option<Terminal>,
    theme: TerminalTheme,
    pty: Option<PtySession>,
    pty_rx: Option<std::sync::mpsc::Receiver<PtyEvent>>,
    pty_closed: bool,
    exit_code: Option<u32>,
    profile_name: String,
    profile_id: String,
    modifiers: ModifiersState,
    selecting: bool,
    pressed_mouse: Option<TermMouseButton>,
    last_mouse_cell: Option<(usize, usize)>,
    last_click: Option<ClickRecord>,
    scroll_remainder: f32,
    cursor_position: PhysicalPosition<f64>,
    render_error_reported: bool,
    trace_input: bool,
    trace_events: bool,
    window_focused: bool,
    window_occluded: bool,
    terminal_focus_reported: bool,
    cursor_blink: CursorBlink,
    latency: Option<LatencyTrace>,
    ime_preedit: String,
    ime_preedit_cursor: Option<(usize, usize)>,
    search: SearchState,
    settings_panel: SettingsPanel,
    profile_picker: ProfilePicker,
    wt_import: Option<WtImportPreview>,
    font_families: Vec<String>,
    next_tab_id: u64,
    active_tab_id: u64,
    tabs: Vec<TabMeta>,
    tab_drag: Option<TabDrag>,
    tab_window_start: usize,
    parked: Vec<ParkedSession>,
}

impl App {
    pub fn new(
        settings_path: PathBuf,
        settings: Settings,
        profile_override: Option<String>,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Self {
        let theme = settings
            .appearance
            .theme
            .to_terminal_theme()
            .expect("validated settings contain a valid theme");
        Self {
            settings_path,
            settings,
            profile_override,
            proxy,
            window: None,
            renderer: None,
            terminal: None,
            theme,
            pty: None,
            pty_rx: None,
            pty_closed: false,
            exit_code: None,
            profile_name: String::from("RustShell"),
            profile_id: String::new(),
            modifiers: ModifiersState::empty(),
            selecting: false,
            pressed_mouse: None,
            last_mouse_cell: None,
            last_click: None,
            scroll_remainder: 0.0,
            cursor_position: PhysicalPosition::new(0.0, 0.0),
            render_error_reported: false,
            trace_input: std::env::var_os("RUSTSHELL_TRACE_INPUT").is_some(),
            trace_events: std::env::var_os("RUSTSHELL_TRACE_EVENTS").is_some(),
            window_focused: false,
            window_occluded: false,
            terminal_focus_reported: false,
            cursor_blink: CursorBlink::default(),
            latency: std::env::var("RUSTSHELL_TRACE_LATENCY")
                .is_ok_and(|value| !value.is_empty() && value != "0")
                .then(LatencyTrace::new),
            ime_preedit: String::new(),
            ime_preedit_cursor: None,
            search: SearchState::default(),
            settings_panel: SettingsPanel::default(),
            profile_picker: ProfilePicker::default(),
            wt_import: None,
            font_families: Vec::new(),
            next_tab_id: 1,
            active_tab_id: 0,
            tabs: Vec::new(),
            tab_drag: None,
            tab_window_start: 0,
            parked: Vec::new(),
        }
    }

    fn active_profile(&self) -> Result<Profile> {
        if let Some(id) = &self.profile_override {
            return self
                .settings
                .profile(id)
                .cloned()
                .ok_or_else(|| anyhow!("配置中没有 id 为 '{id}' 的终端配置"));
        }
        self.settings
            .active_profile()
            .cloned()
            .ok_or_else(|| anyhow!("没有可用的终端配置；请在设置中添加 profiles"))
    }

    fn spawn_session(&self, profile: &Profile, cols: usize, rows: usize) -> SpawnedSession {
        let theme = self.theme.clone();
        let mut start_failed = false;
        let mut terminal = Terminal::new(
            cols.max(1),
            rows.max(1),
            self.settings.terminal.scrollback,
            theme,
        );
        let config = PtyConfig {
            program: PathBuf::from(&profile.program),
            args: profile.args.clone(),
            cwd: profile.cwd.as_ref().map(PathBuf::from),
            env: profile
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            cols: cols.clamp(1, u16::MAX as usize) as u16,
            rows: rows.clamp(1, u16::MAX as usize) as u16,
        };
        let proxy = self.proxy.clone();
        let waker = Arc::new(move || {
            let _ = proxy.send_event(UserEvent::Wake);
        });
        let (pty, pty_rx) = match PtySession::spawn(&config, Some(waker)) {
            Ok((pty, rx)) => (Some(pty), Some(rx)),
            Err(error) => {
                start_failed = true;
                let message = format!(
                    "\r\nRustShell 启动终端失败\r\n配置：{} ({})\r\n程序：{}\r\n错误：{}\r\n\r\n按 Enter 关闭标签页。\r\n",
                    profile.name, profile.id, profile.program, error
                );
                terminal.feed(message.as_bytes());
                (None, None)
            }
        };
        terminal.drain_events();
        SpawnedSession {
            terminal,
            pty,
            pty_rx,
            start_failed,
        }
    }

    fn install_spawned(&mut self, profile: &Profile, spawned: SpawnedSession) {
        self.profile_name = profile.name.clone();
        self.profile_id = profile.id.clone();
        self.terminal = Some(spawned.terminal);
        self.pty = spawned.pty;
        self.pty_rx = spawned.pty_rx;
        self.pty_closed = spawned.start_failed;
        self.exit_code = None;
        self.search.reset();
        self.scroll_remainder = 0.0;
        self.terminal_focus_reported = false;
        self.reset_foreground_input();
    }

    fn reset_foreground_input(&mut self) {
        self.selecting = false;
        self.pressed_mouse = None;
        self.last_mouse_cell = None;
        self.last_click = None;
        self.tab_drag = None;
        self.ime_preedit.clear();
        self.ime_preedit_cursor = None;
    }

    fn start_session(&mut self, cols: usize, rows: usize) -> Result<()> {
        let profile = self.active_profile()?;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let spawned = self.spawn_session(&profile, cols, rows);
        let start_failed = spawned.start_failed;
        self.install_spawned(&profile, spawned);
        self.active_tab_id = id;
        self.tabs.push(TabMeta {
            id,
            label: profile.name.clone(),
            exited: start_failed,
        });
        if let Some(window) = &self.window {
            Self::apply_window_title(window, id, &self.tabs, start_failed);
        }
        Ok(())
    }

    fn apply_window_title(window: &Window, id: u64, tabs: &[TabMeta], start_failed: bool) {
        let title = if start_failed {
            "启动失败 — RustShell".to_owned()
        } else if let Some(tab) = tabs.iter().find(|tab| tab.id == id) {
            if tab.exited {
                "终端已退出 — RustShell".to_owned()
            } else {
                format!("{} — RustShell", tab.label)
            }
        } else {
            "RustShell".to_owned()
        };
        window.set_title(&title);
    }

    fn update_tab_meta(&mut self, id: u64, label: Option<String>, exited: Option<bool>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            if let Some(label) = label {
                tab.label = label;
            }
            if let Some(exited) = exited {
                tab.exited = exited;
            }
        }
    }

    fn park_active(&mut self) {
        if self.active_tab_id == 0 || self.terminal.is_none() {
            return;
        }
        // A parked child is no longer foreground even while the window stays
        // focused. Withdraw the notification before moving its PTY away.
        self.update_terminal_focus(false);
        let id = self.active_tab_id;
        self.parked.push(ParkedSession {
            id,
            terminal: self.terminal.take(),
            pty: self.pty.take(),
            pty_rx: self.pty_rx.take(),
            pty_closed: self.pty_closed,
            profile_name: std::mem::take(&mut self.profile_name),
            profile_id: std::mem::take(&mut self.profile_id),
            search: std::mem::take(&mut self.search),
            scroll_remainder: self.scroll_remainder,
        });
        self.pty_closed = true;
        self.exit_code = None;
        self.scroll_remainder = 0.0;
        self.reset_foreground_input();
        self.active_tab_id = 0;
    }

    fn activate_tab(&mut self, id: u64) -> bool {
        if id == self.active_tab_id || !self.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        // Each tab owns an independent PTY. park_active withdraws the old
        // foreground notification; the restored session is synchronized below
        // only if the window itself still owns keyboard focus.
        self.park_active();
        let Some(index) = self.parked.iter().position(|session| session.id == id) else {
            return false;
        };
        let session = self.parked.remove(index);
        self.terminal = session.terminal;
        self.pty = session.pty;
        self.pty_rx = session.pty_rx;
        self.pty_closed = session.pty_closed;
        self.exit_code = None;
        self.profile_name = session.profile_name;
        self.profile_id = session.profile_id;
        self.search = session.search;
        self.scroll_remainder = session.scroll_remainder;
        self.active_tab_id = id;
        self.reset_foreground_input();
        // Parked sessions can predate a font/line-height change or a window
        // resize. Bring the restored terminal and its ConPTY to this grid.
        self.resize_active_terminal_to_grid();
        if self.search.open && !self.search.query.is_empty() {
            self.refresh_search(false);
        }
        self.sync_terminal_focus();
        self.sync_tab_window();
        if let Some(window) = &self.window {
            Self::apply_window_title(window, id, &self.tabs, false);
            window.request_redraw();
        }
        true
    }

    fn new_tab(&mut self) {
        // Ctrl+Shift+T duplicates the shell of the active tab, including a
        // profile chosen from the picker or a different CLI/default profile.
        let profile = if self.profile_id.is_empty() {
            self.active_profile()
        } else {
            self.settings
                .profile(&self.profile_id)
                .cloned()
                .ok_or_else(|| anyhow!("配置中没有 id 为 '{}' 的终端配置", self.profile_id))
        };
        let profile = match profile {
            Ok(profile) => profile,
            Err(error) => {
                eprintln!("RustShell: {error}");
                return;
            }
        };
        self.new_tab_with_profile(profile);
    }

    fn new_tab_with_profile(&mut self, profile: Profile) {
        let show_strip = self
            .renderer
            .as_ref()
            .is_some_and(|renderer| !renderer.tab_strip_visible());
        if show_strip {
            if let Some(renderer) = &mut self.renderer {
                renderer.set_tab_strip_visible(true);
            }
            // Shrink the current session before it leaves the foreground so
            // both its grid and ConPTY agree with the new layout.
            self.resize_active_terminal_to_grid();
        }
        let Some((cols, rows)) = self.renderer.as_ref().map(Renderer::grid_size) else {
            return;
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.park_active();
        let spawned = self.spawn_session(&profile, cols, rows);
        let start_failed = spawned.start_failed;
        self.install_spawned(&profile, spawned);
        self.tabs.push(TabMeta {
            id,
            label: profile.name.clone(),
            exited: start_failed,
        });
        self.active_tab_id = id;
        self.sync_tab_window();
        if let Some(window) = &self.window {
            Self::apply_window_title(window, id, &self.tabs, start_failed);
            window.request_redraw();
        }
    }

    fn select_relative_tab(&mut self, direction: i32) {
        if self.tabs.len() < 2 {
            return;
        }
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.id == self.active_tab_id)
        else {
            return;
        };
        let Some(next) = relative_tab_index(index, self.tabs.len(), direction) else {
            return;
        };
        let id = self.tabs[next].id;
        self.activate_tab(id);
    }

    fn select_tab_number(&mut self, number: usize) {
        if let Some(id) = self.tabs.get(number).map(|tab| tab.id) {
            self.activate_tab(id);
        }
    }

    fn reorder_dragged_tab(&mut self, pointer_x: f32) -> bool {
        let Some(drag) = self.tab_drag else {
            return false;
        };
        let Some(slot) = self
            .renderer
            .as_ref()
            .and_then(|renderer| renderer.tab_slot_at_x(pointer_x))
        else {
            return false;
        };
        let Some(target) = self.tab_window().model_index(slot) else {
            return false;
        };
        self.move_tab(drag.id, target, "mouse")
    }

    fn move_tab(&mut self, id: u64, slot: usize, source: &str) -> bool {
        let Some((from, to)) = move_tab_to_slot(&mut self.tabs, id, slot) else {
            return false;
        };
        if self.trace_input {
            let order: Vec<u64> = self.tabs.iter().map(|tab| tab.id).collect();
            eprintln!("[rustshell:input] tab reorder id={id} from={from} to={to} order={order:?}");
            if source == "keyboard" {
                eprintln!("[rustshell:input] tab keymove id={id} from={from} to={to}");
            }
        }
        self.sync_tab_window();
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        true
    }

    fn reorder_active_tab(&mut self, direction: i32) -> bool {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.id == self.active_tab_id)
        else {
            return false;
        };
        let Some(slot) = adjacent_tab_slot(index, self.tabs.len(), direction) else {
            return false;
        };
        // Like a pointer reorder, this changes only display order. In
        // particular the active id, its foreground PTY and parked sessions
        // remain attached to the same tabs and need no swap or refocus.
        self.move_tab(self.active_tab_id, slot, "keyboard")
    }

    fn any_running(&self) -> bool {
        (self.terminal.is_some() && !self.pty_closed)
            || self
                .parked
                .iter()
                .any(|session| session.terminal.is_some() && !session.pty_closed)
    }

    fn sync_tab_strip_visibility(&mut self) {
        let visible = self.tabs.len() > 1;
        let changed = self
            .renderer
            .as_ref()
            .is_some_and(|renderer| renderer.tab_strip_visible() != visible);
        if changed {
            if let Some(renderer) = &mut self.renderer {
                renderer.set_tab_strip_visible(visible);
            }
            self.resize_active_terminal_to_grid();
        }
    }

    /// Current bounded strip view. The application keeps the requested start
    /// separately from the clamped layout so activating a tab only pans when
    /// the active tab would otherwise be hidden.
    fn tab_window(&self) -> TabWindow {
        let active_index = self
            .tabs
            .iter()
            .position(|tab| tab.id == self.active_tab_id)
            .unwrap_or(0);
        let capacity = self
            .renderer
            .as_ref()
            .map(Renderer::tab_capacity)
            .unwrap_or(1);
        compute_tab_window(
            self.tabs.len(),
            active_index,
            self.tab_window_start,
            capacity,
        )
    }

    fn sync_tab_window(&mut self) {
        let layout = self.tab_window();
        let changed = layout.start != self.tab_window_start;
        self.tab_window_start = layout.start;
        if self.trace_events {
            eprintln!(
                "[rustshell:event] tab window start={} end={} count={} capacity={}",
                layout.start, layout.end, layout.count, layout.capacity
            );
        }
        if changed {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn actual_tab_at_pointer(&self) -> Option<usize> {
        let slot = self
            .renderer
            .as_ref()?
            .tab_hit(self.cursor_position.x as f32, self.cursor_position.y as f32)?;
        self.tab_window().model_index(slot)
    }

    fn activate_overflow_tab(&mut self, direction: i32) -> bool {
        let layout = self.tab_window();
        let index = if direction < 0 {
            layout.start.checked_sub(1)
        } else {
            layout.has_next().then_some(layout.end)
        };
        let Some(id) = index
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.id)
        else {
            return false;
        };
        self.activate_tab(id)
    }

    fn close_active_tab(&mut self, event_loop: &ActiveEventLoop) {
        if self.terminal.is_none() {
            return;
        }
        if !self.pty_closed
            && !confirm_termination(
                "关闭标签页",
                "此标签页中的终端进程仍在运行。关闭标签页将终止该进程及其子进程。",
            )
        {
            return;
        }
        if self.tabs.len() <= 1 {
            event_loop.exit();
            return;
        }
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.id == self.active_tab_id)
        else {
            return;
        };
        let neighbor = if index + 1 < self.tabs.len() {
            self.tabs[index + 1].id
        } else {
            self.tabs[index - 1].id
        };
        self.tabs.remove(index);
        // Dropping the PTY closes its kill-on-close job and stops the writer.
        self.terminal = None;
        self.pty = None;
        self.pty_rx = None;
        self.pty_closed = true;
        self.terminal_focus_reported = false;
        self.exit_code = None;
        self.profile_name.clear();
        self.profile_id.clear();
        self.search.reset();
        self.scroll_remainder = 0.0;
        self.reset_foreground_input();
        self.active_tab_id = 0;
        if !self.activate_tab(neighbor) {
            event_loop.exit();
            return;
        }
        self.sync_tab_strip_visibility();
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn close_parked_tab(&mut self, id: u64) {
        let running = self
            .parked
            .iter()
            .find(|session| session.id == id)
            .is_some_and(|session| session.terminal.is_some() && !session.pty_closed);
        if running
            && !confirm_termination(
                "关闭标签页",
                "此标签页中的终端进程仍在运行。关闭标签页将终止该进程及其子进程。",
            )
        {
            return;
        }
        if let Some(index) = self.parked.iter().position(|session| session.id == id) {
            // Drop outside the retain closure so the process is reaped before
            // the tab disappears from the UI.
            let session = self.parked.remove(index);
            drop(session);
            self.tabs.retain(|tab| tab.id != id);
            self.sync_tab_strip_visibility();
            self.sync_tab_window();
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn pump_parked(&mut self) -> bool {
        let mut any_changed = false;
        let mut meta_updates: Vec<(u64, Option<String>, Option<bool>)> = Vec::new();
        for session in &mut self.parked {
            let mut changed = false;
            let mut terminal_events = Vec::new();
            if let Some(rx) = &session.pty_rx {
                while let Ok(event) = rx.try_recv() {
                    match event {
                        PtyEvent::Output(bytes) => {
                            if let Some(terminal) = &mut session.terminal {
                                terminal.feed(&bytes);
                                terminal_events.extend(terminal.drain_events());
                            }
                            changed = true;
                        }
                        PtyEvent::Closed(code) => {
                            session.pty_closed = true;
                            if let Some(terminal) = &mut session.terminal {
                                if terminal.alternate_screen() {
                                    terminal.feed(b"\x1b[?1049l");
                                }
                                terminal.feed(exit_notice(code).as_bytes());
                                terminal_events.extend(terminal.drain_events());
                            }
                            meta_updates.push((session.id, None, Some(true)));
                            changed = true;
                        }
                    }
                }
            }
            for event in terminal_events {
                match event {
                    TerminalEvent::Title(title) => {
                        let clean = clean_title(&title);
                        let label = if clean.is_empty() {
                            session.profile_name.clone()
                        } else {
                            friendly_tab_label(&clean)
                        };
                        meta_updates.push((session.id, Some(label), None));
                    }
                    TerminalEvent::ResetTitle => {
                        meta_updates.push((session.id, Some(session.profile_name.clone()), None));
                    }
                    TerminalEvent::ClipboardStore(text) => {
                        if let Err(error) = write_clipboard(&text) {
                            eprintln!("RustShell: {error}");
                        }
                    }
                    TerminalEvent::WriteToPty(bytes) => {
                        if let Some(pty) = &session.pty {
                            if let Err(error) = pty.write(&bytes) {
                                eprintln!("RustShell: 后台写入 PTY 失败：{error}");
                            }
                        }
                    }
                    TerminalEvent::Exit => {
                        session.pty_closed = true;
                        meta_updates.push((session.id, None, Some(true)));
                    }
                    TerminalEvent::Bell | TerminalEvent::Wakeup => {}
                }
            }
            if changed {
                if session.search.open && !session.search.query.is_empty() {
                    session.search.matches.clear();
                    session.search.current = None;
                }
                any_changed = true;
            }
        }
        for (id, label, exited) in meta_updates {
            self.update_tab_meta(id, label, exited);
        }
        any_changed
    }

    fn pump_pty(&mut self) {
        let mut changed = self.pump_parked();
        let mut active_closed = false;
        let mut received_bytes = 0usize;
        let mut closed_events = 0usize;
        if let Some(rx) = &self.pty_rx {
            let mut terminal_events = Vec::new();
            while let Ok(event) = rx.try_recv() {
                match event {
                    PtyEvent::Output(bytes) => {
                        received_bytes += bytes.len();
                        if let Some(trace) = &mut self.latency {
                            trace.on_output(Instant::now());
                        }
                        if let Some(terminal) = &mut self.terminal {
                            terminal.feed(&bytes);
                            terminal_events.extend(terminal.drain_events());
                        }
                        changed = true;
                    }
                    PtyEvent::Closed(code) => {
                        closed_events += 1;
                        self.pty_closed = true;
                        self.exit_code = code;
                        active_closed = true;
                        if let Some(terminal) = &mut self.terminal {
                            // A full-screen program can leave the alternate
                            // buffer active when it dies. Put the exit notice
                            // on the normal screen so it is actually visible.
                            if terminal.alternate_screen() {
                                terminal.feed(b"\x1b[?1049l");
                            }
                            terminal.feed(exit_notice(code).as_bytes());
                            terminal.drain_events();
                        }
                        if let Some(window) = &self.window {
                            window.set_title("终端已退出 — RustShell");
                        }
                        changed = true;
                    }
                }
            }
            self.handle_terminal_events(terminal_events);
        }
        // A child may enable or disable mode 1004 after it has started while
        // the window is already focused. Synchronize after output so the mode
        // transition produces exactly one focus-in, without polling or redraws.
        self.sync_terminal_focus();
        if received_bytes > 0 {
            // Output from the foreground shell (echo, prompt, TUI repaint) is
            // activity: keep the cursor solid and restart the blink interval.
            self.wake_cursor_blink(Instant::now());
        }
        if self.trace_events && (received_bytes > 0 || closed_events > 0) {
            eprintln!(
                "[rustshell:event] pty received_bytes={received_bytes} closed_events={closed_events}"
            );
        }
        if active_closed {
            let id = self.active_tab_id;
            self.update_tab_meta(id, None, Some(true));
        }
        if changed && self.search.open && !self.search.query.is_empty() {
            // Absolute grid coordinates move when new output enters scrollback.
            // Rebuild hits without stealing the viewport on every output burst.
            self.refresh_search(false);
        }
        if changed {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn handle_terminal_events(&mut self, events: Vec<TerminalEvent>) {
        for event in events {
            match event {
                TerminalEvent::Title(title) => {
                    let id = self.active_tab_id;
                    let clean = clean_title(&title);
                    let label = if clean.is_empty() {
                        self.profile_name.clone()
                    } else {
                        friendly_tab_label(&clean)
                    };
                    self.update_tab_meta(id, Some(label), None);
                    if let Some(window) = &self.window {
                        let title = if clean_title(&title).is_empty() {
                            format!("{} — RustShell", self.profile_name)
                        } else {
                            format!("{} — RustShell", clean_title(&title))
                        };
                        window.set_title(&title);
                    }
                }
                TerminalEvent::ResetTitle => {
                    let id = self.active_tab_id;
                    let label = self.profile_name.clone();
                    self.update_tab_meta(id, Some(label), None);
                    if let Some(window) = &self.window {
                        window.set_title(&format!("{} — RustShell", self.profile_name));
                    }
                }
                TerminalEvent::ClipboardStore(text) => {
                    if let Err(error) = write_clipboard(&text) {
                        eprintln!("RustShell: {error}");
                    }
                }
                TerminalEvent::WriteToPty(bytes) => self.write_pty(&bytes),
                TerminalEvent::Bell => {
                    if let Some(window) = &self.window {
                        window.request_user_attention(Some(
                            winit::window::UserAttentionType::Informational,
                        ));
                    }
                }
                TerminalEvent::Wakeup => {}
                TerminalEvent::Exit => {
                    // A shell may request its own exit through a private mode.
                    // Keep the window for the final output, then honour Enter.
                    self.pty_closed = true;
                    let id = self.active_tab_id;
                    self.update_tab_meta(id, None, Some(true));
                }
            }
        }
    }

    fn write_pty(&mut self, bytes: &[u8]) {
        let Some(pty) = &self.pty else {
            return;
        };
        if let Err(error) = pty.write(bytes) {
            eprintln!("RustShell: 写入 PTY 失败：{error}");
            // A full backlog or a dead writer must be visible even in the
            // release GUI build, where stderr is not attached to a console.
            if let Some(window) = &self.window {
                window.set_title(&format!("输入未发送：{error} — RustShell"));
            }
        }
    }

    /// Keep the child's focus-report state in step with what it actually
    /// requested. `may_focus` excludes parked children; the window focus and
    /// DECSET/DECRST 1004 state decide whether a notification is warranted.
    fn update_terminal_focus(&mut self, may_focus: bool) {
        let reporting = !self.pty_closed
            && self
                .terminal
                .as_ref()
                .is_some_and(Terminal::focus_reporting);
        if !reporting {
            self.terminal_focus_reported = false;
            return;
        }
        let wants_focus = may_focus && self.window_focused;
        if focus_report_transition(&mut self.terminal_focus_reported, wants_focus, reporting)
            .is_none()
        {
            return;
        }
        let Some(report) = self
            .terminal
            .as_ref()
            .and_then(|terminal| terminal.report_focus_event(wants_focus))
        else {
            self.terminal_focus_reported = false;
            return;
        };
        if self.trace_input {
            eprintln!(
                "[rustshell:input] focus {} bytes={report:?}",
                if wants_focus { "in" } else { "out" }
            );
        }
        self.write_pty(report);
    }

    fn sync_terminal_focus(&mut self) {
        self.update_terminal_focus(true);
    }

    fn send_text(&mut self, text: &str) {
        if self.trace_input {
            eprintln!("[rustshell:input] send {text:?}");
        }
        self.send_input_bytes(text.as_bytes());
    }

    fn send_input_bytes(&mut self, bytes: &[u8]) {
        self.return_to_live_viewport();
        if let Some(trace) = &mut self.latency {
            trace.on_user_input(Instant::now());
        }
        self.wake_cursor_blink(Instant::now());
        self.write_pty(bytes);
    }

    /// Sending terminal input resumes live output. Mouse reports and focus
    /// notifications use `write_pty` directly so they cannot move a viewport
    /// while the user is reading or selecting history.
    fn return_to_live_viewport(&mut self) {
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        let before = terminal.display_offset();
        if before == 0 {
            return;
        }
        terminal.scroll_to_bottom();
        if self.trace_input {
            eprintln!(
                "[rustshell:input] viewport input-return before={before} offset={}",
                terminal.display_offset()
            );
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Local scrollback shortcuts consume their key instead of sending a VT
    /// sequence to the foreground program. They can inspect retained history
    /// even after that program exits, but cannot change the alternate screen.
    fn apply_viewport_key(&mut self, action: ViewportKeyAction) {
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        let before = terminal.display_offset();
        let previous_history = terminal.history_size();
        let alternate = terminal.alternate_screen();
        let mut changed = false;
        if !alternate {
            match action {
                ViewportKeyAction::LineUp => terminal.scroll_display(1),
                ViewportKeyAction::LineDown => terminal.scroll_display(-1),
                ViewportKeyAction::PageUp => terminal.scroll_page(1),
                ViewportKeyAction::PageDown => terminal.scroll_page(-1),
                ViewportKeyAction::Top => terminal.scroll_to_top(),
                ViewportKeyAction::Bottom => terminal.scroll_to_bottom(),
                ViewportKeyAction::ClearScrollback => {
                    changed = terminal.clear_scrollback();
                }
            }
        }
        let offset = terminal.display_offset();
        if self.trace_input {
            if action == ViewportKeyAction::ClearScrollback {
                eprintln!(
                    "[rustshell:input] viewport clear-scrollback previous_history={previous_history} changed={changed} before={before} offset={offset} history={} alternate={alternate}",
                    terminal.history_size()
                );
            } else {
                eprintln!(
                    "[rustshell:input] viewport key-scroll action={} before={before} offset={offset} history={} alternate={alternate}",
                    action.label(),
                    terminal.history_size()
                );
            }
        }
        if offset != before || changed {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn copy_selection(&mut self) -> bool {
        let text = self.terminal.as_ref().and_then(|t| t.selection_text());
        if let Some(text) = text {
            if let Err(error) = write_clipboard(&text) {
                eprintln!("RustShell: {error}");
            }
            if let Some(terminal) = &mut self.terminal {
                terminal.clear_selection();
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            true
        } else {
            false
        }
    }

    fn mouse_modifiers(&self) -> TermMouseModifiers {
        TermMouseModifiers {
            shift: self.modifiers.shift_key(),
            alt: self.modifiers.alt_key(),
            ctrl: self.modifiers.control_key(),
        }
    }

    fn pointer_reports_to_terminal(&self) -> bool {
        !self.search.open
            && !self.settings_panel.open
            && !self.profile_picker.is_open()
            && self.wt_import.is_none()
            && !self.modifiers.shift_key()
            && self
                .terminal
                .as_ref()
                .is_some_and(|terminal| terminal.mouse_reporting())
    }

    fn report_mouse_event(&mut self, event: TermMouseEvent, column: usize, row: usize) {
        let report = self.terminal.as_ref().and_then(|terminal| {
            terminal.report_mouse_input(event, column, row, self.mouse_modifiers())
        });
        if let Some(bytes) = report {
            if self.trace_input {
                eprintln!(
                    "[rustshell:input] mouse {event:?} cell=({column},{row}) bytes={bytes:?}"
                );
            }
            self.write_pty(&bytes);
        }
    }

    fn begin_local_selection(&mut self, column: usize, row: usize) {
        let now = Instant::now();
        let click = next_click(self.last_click, now, column, row, multi_click_interval());
        self.last_click = Some(click);
        let kind = selection_kind_for_click(click.count);
        if let Some(terminal) = &mut self.terminal {
            terminal.start_selection(column, row, kind);
            self.selecting = true;
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn paste_clipboard(&mut self) {
        match read_clipboard() {
            Ok(text) => {
                let bracketed = self
                    .terminal
                    .as_ref()
                    .is_some_and(|terminal| terminal.bracketed_paste());
                let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
                if bracketed {
                    let safe = normalized.replace('\x1b', "");
                    self.send_text(&format!("\x1b[200~{safe}\x1b[201~"));
                } else {
                    self.send_text(&normalized);
                }
            }
            Err(error) => eprintln!("RustShell: {error}"),
        }
    }

    fn open_profile_picker(&mut self) {
        if self.terminal.is_none() || self.settings_panel.open || self.wt_import.is_some() {
            return;
        }
        let preferred = if self.profile_id.is_empty() {
            self.profile_override
                .clone()
                .or_else(|| self.settings.default_profile.clone())
        } else {
            Some(self.profile_id.clone())
        };
        if !self
            .profile_picker
            .open(&self.settings.profiles, preferred.as_deref())
        {
            eprintln!("RustShell: 没有可用的终端配置。");
            return;
        }
        if self.search.open {
            self.search.reset();
        }
        self.reset_foreground_input();
        if self.trace_events {
            eprintln!(
                "[rustshell:event] profile_picker open count={} selected={}",
                self.profile_picker.entries().len(),
                self.profile_picker.selected()
            );
        }
        if let Some(window) = &self.window {
            window.set_ime_allowed(false);
            window.request_redraw();
        }
    }

    fn close_profile_picker(&mut self) {
        if !self.profile_picker.is_open() {
            return;
        }
        self.profile_picker.close();
        if let Some(window) = &self.window {
            window.set_ime_allowed(true);
            window.request_redraw();
        }
        self.update_ime_cursor();
    }

    fn confirm_profile_picker(&mut self) {
        let Some(profile) = self.profile_picker.selected_profile().cloned() else {
            self.close_profile_picker();
            return;
        };
        let selected = self.profile_picker.selected();
        if self.trace_events {
            eprintln!("[rustshell:event] profile_picker confirm={selected}");
        }
        self.close_profile_picker();
        self.new_tab_with_profile(profile);
        self.update_ime_cursor();
    }

    fn handle_profile_picker_key(&mut self, event: &winit::event::KeyEvent) {
        if !self.profile_picker.is_open() {
            return;
        }
        if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
            if self.trace_events {
                eprintln!("[rustshell:event] profile_picker cancel");
            }
            self.close_profile_picker();
            return;
        }
        let modifiers = self.modifiers;
        if modifiers.alt_key()
            || modifiers.control_key()
            || modifiers.shift_key()
            || modifiers.super_key()
        {
            return;
        }
        let changed = match event.logical_key {
            Key::Named(NamedKey::ArrowUp) => self.profile_picker.move_selection(-1),
            Key::Named(NamedKey::ArrowDown) => self.profile_picker.move_selection(1),
            Key::Named(NamedKey::Home) => self.profile_picker.select_first(),
            Key::Named(NamedKey::End) => self.profile_picker.select_last(),
            Key::Named(NamedKey::Enter) => {
                self.confirm_profile_picker();
                return;
            }
            _ => false,
        };
        if changed {
            if self.trace_events {
                eprintln!(
                    "[rustshell:event] profile_picker select={}",
                    self.profile_picker.selected()
                );
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn open_settings(&mut self) {
        if self.terminal.is_none() {
            return;
        }
        // Ctrl+, is handled before modal delegates, so it can replace an open
        // picker with the settings sheet without leaving IME disabled.
        self.profile_picker.close();
        if self.search.open {
            self.search.reset();
        }
        self.settings_panel.open();
        self.reset_foreground_input();
        if self.trace_events {
            eprintln!(
                "[rustshell:event] settings open rows={} selected={} font={:?}",
                SETTINGS_ROW_COUNT,
                self.settings_panel.selected,
                self.settings.appearance.font_family
            );
        }
        if let Some(window) = &self.window {
            window.set_ime_allowed(false);
            window.request_redraw();
        }
    }

    fn close_settings(&mut self) {
        if !self.settings_panel.open {
            return;
        }
        self.settings_panel.close();
        if self.trace_events {
            eprintln!("[rustshell:event] settings close");
        }
        if let Some(window) = &self.window {
            window.set_ime_allowed(true);
            window.request_redraw();
        }
        self.update_ime_cursor();
    }

    fn open_wt_import_preview(&mut self) {
        if !self.settings_panel.open || self.terminal.is_none() {
            return;
        }
        let Some(source) = default_windows_terminal_settings_path() else {
            let message = "未找到已安装的 Windows Terminal 配置。";
            self.settings_panel.set_error(message);
            if self.trace_events {
                eprintln!("[rustshell:event] wt import open_failed source=missing");
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        };
        match load_import_candidate(&source, &self.settings, &self.settings_path) {
            Ok(import) => {
                let preview = WtImportPreview::open(source, import);
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] wt import preview applied={} unsupported={} warnings={} profiles={} lines={}",
                        preview.applied(),
                        preview.unsupported(),
                        preview.warnings(),
                        preview.candidate().profiles.len(),
                        preview.max_scroll() + 1
                    );
                }
                self.settings_panel.close();
                self.reset_foreground_input();
                self.wt_import = Some(preview);
                if let Some(window) = &self.window {
                    window.set_ime_allowed(false);
                    window.request_redraw();
                }
            }
            Err(error) => {
                self.settings_panel.set_error(error);
                if self.trace_events {
                    eprintln!("[rustshell:event] wt import open_failed source=unreadable");
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }
    }

    fn close_wt_import(&mut self) {
        let Some(preview) = self.wt_import.take() else {
            return;
        };
        if self.trace_events {
            eprintln!(
                "[rustshell:event] wt import cancel saved={}",
                preview.saved()
            );
        }
        if let Some(window) = &self.window {
            window.set_ime_allowed(true);
            window.request_redraw();
        }
        self.update_ime_cursor();
    }

    fn commit_wt_import(&mut self) {
        let Some(preview) = &mut self.wt_import else {
            return;
        };
        if preview.saved() {
            return;
        }
        let candidate = preview.candidate().clone();
        let profile_count = candidate.profiles.len();
        if let Err(error) = candidate.save(&self.settings_path) {
            preview.set_error(format!("保存失败：{error}"));
            if self.trace_events {
                eprintln!("[rustshell:event] wt import save_failed retryable=true");
            }
        } else {
            self.settings = candidate;
            preview.mark_saved();
            if self.trace_events {
                eprintln!(
                    "[rustshell:event] wt import saved profiles={} applied={} unsupported={} warnings={} restart_required=true",
                    profile_count,
                    preview.applied(),
                    preview.unsupported(),
                    preview.warnings()
                );
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn handle_wt_import_key(&mut self, event: &winit::event::KeyEvent) {
        if self.wt_import.is_none()
            || self.modifiers.alt_key()
            || self.modifiers.control_key()
            || self.modifiers.shift_key()
            || self.modifiers.super_key()
        {
            return;
        }
        let mut redraw = false;
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.close_wt_import();
                return;
            }
            Key::Named(NamedKey::Enter) => self.commit_wt_import(),
            Key::Named(NamedKey::ArrowUp) => {
                redraw = self
                    .wt_import
                    .as_mut()
                    .is_some_and(|preview| preview.scroll_by(-1));
            }
            Key::Named(NamedKey::ArrowDown) => {
                redraw = self
                    .wt_import
                    .as_mut()
                    .is_some_and(|preview| preview.scroll_by(1));
            }
            Key::Named(NamedKey::PageUp) => {
                redraw = self
                    .wt_import
                    .as_mut()
                    .is_some_and(|preview| preview.scroll_by(-(WT_IMPORT_PAGE_LINES as i32)));
            }
            Key::Named(NamedKey::PageDown) => {
                redraw = self
                    .wt_import
                    .as_mut()
                    .is_some_and(|preview| preview.scroll_by(WT_IMPORT_PAGE_LINES as i32));
            }
            Key::Named(NamedKey::Home) => {
                redraw = self.wt_import.as_mut().is_some_and(WtImportPreview::home);
            }
            Key::Named(NamedKey::End) => {
                redraw = self.wt_import.as_mut().is_some_and(WtImportPreview::end);
            }
            _ => return,
        }
        if redraw {
            if self.trace_events {
                if let Some(preview) = &self.wt_import {
                    eprintln!(
                        "[rustshell:event] wt import scroll={} max={}",
                        preview.scroll(),
                        preview.max_scroll()
                    );
                }
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn commit_settings_change(&mut self, previous: Settings, needs_font_layout: bool) {
        let scrollback_changed = previous.terminal.scrollback != self.settings.terminal.scrollback;
        let font_changed = previous.appearance.font_family != self.settings.appearance.font_family;
        let theme_changed = previous.appearance.theme != self.settings.appearance.theme;
        let candidate_theme = if theme_changed {
            match self.settings.appearance.theme.to_terminal_theme() {
                Ok(theme) => Some(theme),
                Err(error) => {
                    self.settings = previous;
                    self.settings_panel
                        .set_error(format!("配色应用失败：{error}"));
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                    return;
                }
            }
        } else {
            None
        };
        if needs_font_layout {
            let applied = match &mut self.renderer {
                Some(renderer) => renderer.set_appearance(&self.settings.appearance),
                None => Ok(()),
            };
            if let Err(error) = applied {
                // Renderer::set_appearance keeps the previous font resources on
                // error, so only the in-memory settings document needs undoing.
                self.settings = previous;
                self.settings_panel
                    .set_error(format!("外观应用失败：{error}"));
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                return;
            }
            self.resize_active_terminal_to_grid();
        }

        if let Err(error) = self.settings.save(&self.settings_path) {
            self.settings = previous;
            let mut rollback_error = None;
            if needs_font_layout {
                if let Some(renderer) = &mut self.renderer {
                    if let Err(restore_error) = renderer.set_appearance(&self.settings.appearance) {
                        rollback_error = Some(restore_error);
                    }
                }
                self.resize_active_terminal_to_grid();
            }
            if font_changed && self.trace_events {
                if let Some(renderer) = &self.renderer {
                    let (cell_width, cell_height) = renderer.cell_size();
                    eprintln!(
                            "[rustshell:event] font rollback family={:?} restored={} cell_width={cell_width:.3} cell_height={cell_height:.3} installed={} size={:.2}",
                            self.settings.appearance.font_family,
                            rollback_error.is_none(),
                            self.font_families.len(),
                            self.settings.appearance.font_size
                        );
                }
            }
            let message = match rollback_error {
                Some(restore_error) => {
                    format!("保存失败：{error}；外观回滚失败：{restore_error}")
                }
                None => format!("保存失败：{error}"),
            };
            self.settings_panel.set_error(message);
        } else {
            self.settings_panel.set_saved();
            if scrollback_changed {
                self.apply_scrollback_to_sessions();
            }
            if let Some(theme) = candidate_theme {
                self.apply_theme_to_sessions(theme);
            }
            if font_changed && self.trace_events {
                if let Some(renderer) = &self.renderer {
                    let (cell_width, cell_height) = renderer.cell_size();
                    eprintln!(
                        "[rustshell:event] font saved family={:?} cell_width={cell_width:.3} cell_height={cell_height:.3} installed={} size={:.2}",
                        self.settings.appearance.font_family,
                        self.font_families.len(),
                        self.settings.appearance.font_size
                    );
                }
            }
        }
        self.sync_tab_window();
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Resolve colors only after the new palette is durably saved. Existing
    /// cells retain their semantic attributes and are recolored on the next
    /// snapshot; parked tabs receive the same palette before they are shown.
    fn apply_theme_to_sessions(&mut self, theme: TerminalTheme) {
        self.theme = theme.clone();
        let mut active = 0usize;
        if let Some(terminal) = self.terminal.as_mut() {
            terminal.set_theme(theme.clone());
            active = 1;
        }
        let mut parked_updated = 0usize;
        for session in &mut self.parked {
            if let Some(terminal) = session.terminal.as_mut() {
                terminal.set_theme(theme.clone());
                parked_updated += 1;
            }
        }
        if self.trace_events {
            let [r, g, b] = [theme.background.r, theme.background.g, theme.background.b];
            let [fr, fg, fb] = [theme.foreground.r, theme.foreground.g, theme.foreground.b];
            let [r2, g2, b2] = [theme.cursor.r, theme.cursor.g, theme.cursor.b];
            eprintln!(
                "[rustshell:event] theme applied name={} background=#{r:02x}{g:02x}{b:02x} foreground=#{fr:02x}{fg:02x}{fb:02x} cursor=#{r2:02x}{g2:02x}{b2:02x} active={active} parked={parked_updated}",
                self.settings.appearance.theme.name
            );
        }
    }

    /// Apply a successfully persisted history cap to the active terminal and
    /// every parked tab. Cached search rows on background tabs are anchored
    /// to the old grid and are reset when that tab's grid changes.
    fn apply_scrollback_to_sessions(&mut self) {
        let lines = self.settings.terminal.scrollback;
        let mut updated = 0usize;
        if let Some(terminal) = self.terminal.as_mut() {
            if terminal.set_scrollback(lines) {
                updated += 1;
            }
        }
        for session in &mut self.parked {
            let Some(terminal) = session.terminal.as_mut() else {
                continue;
            };
            if terminal.set_scrollback(lines) {
                session.search.reset();
                updated += 1;
            }
        }
        if self.trace_input {
            let history = self
                .terminal
                .as_ref()
                .map(|terminal| terminal.history_size())
                .unwrap_or(0);
            eprintln!(
                "[rustshell:input] scrollback limit={lines} updated={updated} active_history={history}"
            );
        }
    }

    /// Window-level zoom goes through the same font rebuild, grid resize and
    /// atomic save as the sheet. A failed save restores the prior document and
    /// renderer before the trace reports the resulting state.
    fn apply_font_zoom(&mut self, action: FontZoom) {
        let previous = self.settings.clone();
        let previous_size = previous.appearance.font_size;
        if !zoom_font(&mut self.settings, action) {
            return;
        }
        let requested_size = self.settings.appearance.font_size;
        self.commit_settings_change(previous, true);
        if self.trace_events {
            if let Some(renderer) = &self.renderer {
                let (cell_width, cell_height) = renderer.cell_size();
                let saved = (self.settings.appearance.font_size - requested_size).abs() < 0.000_1;
                let action = match action {
                    FontZoom::Increase => "increase",
                    FontZoom::Decrease => "decrease",
                    FontZoom::Reset => "reset",
                };
                eprintln!(
                    "[rustshell:event] font zoom action={action} previous_size={previous_size:.2} requested_size={requested_size:.2} saved={saved} size={:.2} cell_width={cell_width:.3} cell_height={cell_height:.3}",
                    self.settings.appearance.font_size
                );
            }
        }
    }

    fn adjust_settings_row(&mut self, row: usize, direction: i8) -> bool {
        if !self.settings_panel.open || self.terminal.is_none() {
            return false;
        }
        let previous = self.settings.clone();
        let changed = if row == 7 {
            adjust_font_family(&mut self.settings, &self.font_families, direction)
        } else if row == 8 {
            adjust_theme_preset(&mut self.settings, direction)
        } else {
            adjust_setting(&mut self.settings, row, direction)
        };
        if !changed {
            return false;
        }
        self.commit_settings_change(previous, matches!(row, 0..=2 | 7));
        true
    }

    fn activate_settings_row(&mut self, row: usize) -> bool {
        if !self.settings_panel.open || self.terminal.is_none() {
            return false;
        }
        if row == 10 {
            self.open_wt_import_preview();
            return true;
        }
        if row == 11 {
            let entry_theme = self.settings.appearance.theme.clone();
            self.settings_panel.open_theme_editor(&entry_theme);
            if self.trace_events {
                let color = theme_color(&self.settings.appearance.theme, 0).unwrap_or("");
                eprintln!(
                    "[rustshell:event] theme editor open selected=0 label={:?} channel=R color={} colors={} visible={}",
                    color_label(0),
                    color,
                    THEME_COLOR_COUNT,
                    THEME_EDITOR_VISIBLE_ROWS
                );
            }
            return true;
        }
        let previous = self.settings.clone();
        if !activate_setting(&mut self.settings, row) {
            return false;
        }
        self.commit_settings_change(previous, false);
        true
    }

    fn adjust_theme_editor(&mut self, direction: i8) {
        if !self.settings_panel.open || self.terminal.is_none() {
            return;
        }
        let Some(editor) = &self.settings_panel.theme_editor else {
            return;
        };
        let (index, channel) = (editor.selected(), editor.channel());
        let previous = self.settings.clone();
        let prior_theme = previous.appearance.theme.clone();
        if !adjust_theme_color(
            &mut self.settings.appearance.theme,
            index,
            channel,
            direction,
        ) {
            return;
        }
        let requested = theme_color(&self.settings.appearance.theme, index)
            .unwrap_or_default()
            .to_owned();
        self.commit_settings_change(previous, false);
        if !self.settings_panel.failed {
            if let Some(editor) = self.settings_panel.theme_editor.as_mut() {
                editor.record_committed_change(prior_theme);
            }
            self.trace_theme_editor_history_record("adjust");
        }
        let current = theme_color(&self.settings.appearance.theme, index).unwrap_or("");
        if self.trace_events {
            eprintln!(
                "[rustshell:event] theme editor adjust index={index} label={:?} channel={} direction={direction} requested={requested} color={current} saved={}",
                color_label(index),
                channel.label(),
                current == requested
            );
        }
    }

    fn reset_theme_editor_color(&mut self) {
        if !self.settings_panel.open || self.terminal.is_none() {
            return;
        }
        let Some(editor) = &self.settings_panel.theme_editor else {
            return;
        };
        let index = editor.selected();
        let previous = self.settings.clone();
        let prior_theme = previous.appearance.theme.clone();
        let outcome = editor.reset_selected(&mut self.settings.appearance.theme);
        match outcome {
            ColorReset::Applied(requested) => {
                self.commit_settings_change(previous, false);
                if !self.settings_panel.failed {
                    if let Some(editor) = self.settings_panel.theme_editor.as_mut() {
                        editor.record_committed_change(prior_theme);
                    }
                    self.trace_theme_editor_history_record("reset");
                }
                let current =
                    theme_color(&self.settings.appearance.theme, index).unwrap_or_default();
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] theme editor reset index={index} label={:?} requested={requested} color={current} saved={}",
                        color_label(index),
                        current == requested
                    );
                }
            }
            ColorReset::Unchanged(canonical) => {
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] theme editor reset unchanged index={index} label={:?} requested={canonical} color={canonical} saved=false written=false",
                        color_label(index)
                    );
                }
            }
            ColorReset::Invalid => {}
        }
    }

    fn handle_theme_editor_key(&mut self, event: &winit::event::KeyEvent) {
        let key = &event.logical_key;
        let modifiers = self.modifiers;
        let chord = modifiers.control_key() || modifiers.alt_key() || modifiers.super_key();
        let editing = self
            .settings_panel
            .theme_editor
            .as_ref()
            .is_some_and(|editor| editor.hex_draft().is_some());
        if editing {
            // Text belongs to the draft until Enter submits or Escape cancels.
            // Alt/Ctrl/Super chords and navigation keys cannot move the target
            // role or channel behind a pending draft.
            if chord {
                return;
            }
            match key {
                Key::Named(NamedKey::Escape) => {
                    if let Some(editor) = self.settings_panel.theme_editor.as_mut() {
                        editor.cancel_hex_input();
                    }
                    self.trace_theme_editor_hex("cancel");
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                Key::Named(NamedKey::Enter) => self.submit_theme_editor_hex(),
                Key::Named(NamedKey::Backspace) => {
                    let changed = self
                        .settings_panel
                        .theme_editor
                        .as_mut()
                        .is_some_and(|editor| editor.backspace_hex());
                    if changed {
                        self.trace_theme_editor_hex("draft");
                        if let Some(window) = &self.window {
                            window.request_redraw();
                        }
                    }
                }
                Key::Character(text) => {
                    let mut chars = text.chars();
                    let single = match (chars.next(), chars.next()) {
                        (Some(character), None) => Some(character),
                        _ => None,
                    };
                    let changed = match (single, self.settings_panel.theme_editor.as_mut()) {
                        (Some(character), Some(editor)) => editor.push_hex_char(character),
                        _ => false,
                    };
                    if changed {
                        self.trace_theme_editor_hex("draft");
                    } else if single.is_some() {
                        self.trace_theme_editor_hex("reject");
                    }
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                _ => {}
            }
            return;
        }
        if let Key::Character(text) = key {
            if let Some(action) = theme_history_shortcut(
                text,
                modifiers.control_key(),
                modifiers.shift_key(),
                modifiers.alt_key(),
                modifiers.super_key(),
            ) {
                self.move_theme_editor_history(action);
                return;
            }
        }
        if matches!(key, Key::Named(NamedKey::Escape | NamedKey::Enter)) {
            self.settings_panel.close_theme_editor();
            if self.trace_events {
                eprintln!("[rustshell:event] theme editor close");
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        if !chord
            && (matches!(key, Key::Named(NamedKey::F2))
                || matches!(key, Key::Character(text) if text.eq_ignore_ascii_case("e")))
        {
            let started = self
                .settings_panel
                .theme_editor
                .as_mut()
                .is_some_and(|editor| editor.begin_hex_input());
            if started {
                self.trace_theme_editor_hex("open");
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            return;
        }
        if !chord && matches!(key, Key::Character(text) if text.eq_ignore_ascii_case("r")) {
            self.reset_theme_editor_color();
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        if matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)) {
            self.adjust_theme_editor(if matches!(key, Key::Named(NamedKey::ArrowLeft)) {
                -1
            } else {
                1
            });
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        let backwards = self.modifiers.shift_key();
        let Some(editor) = self.settings_panel.theme_editor.as_mut() else {
            return;
        };
        let changed = match key {
            Key::Named(NamedKey::ArrowUp) => editor.move_selection(-1),
            Key::Named(NamedKey::ArrowDown) => editor.move_selection(1),
            Key::Named(NamedKey::Home) => editor.select_first(),
            Key::Named(NamedKey::End) => editor.select_last(),
            Key::Named(NamedKey::Tab) => editor.cycle_channel(backwards),
            _ => return,
        };
        if changed && self.trace_events {
            let index = editor.selected();
            let channel = editor.channel();
            let color = theme_color(&self.settings.appearance.theme, index).unwrap_or("");
            eprintln!(
                "[rustshell:event] theme editor select index={index} label={:?} channel={} color={color}",
                color_label(index),
                channel.label()
            );
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn move_theme_editor_history(&mut self, action: ThemeHistoryAction) {
        if !self.settings_panel.open || self.terminal.is_none() {
            return;
        }
        let Some(editor) = self.settings_panel.theme_editor.as_ref() else {
            return;
        };
        let target = match action {
            ThemeHistoryAction::Undo => editor.undo_target(),
            ThemeHistoryAction::Redo => editor.redo_target(),
        }
        .cloned();
        let Some(target) = target else {
            if self.trace_events {
                if let Some(editor) = self.settings_panel.theme_editor.as_ref() {
                    eprintln!(
                        "[rustshell:event] theme editor history action={} unchanged=true saved=false written=false undo={} redo={}",
                        action.label(),
                        editor.undo_depth(),
                        editor.redo_depth()
                    );
                }
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        };

        let previous = self.settings.clone();
        self.settings.appearance.theme = target;
        self.commit_settings_change(previous.clone(), false);
        let saved = !self.settings_panel.failed;
        if saved {
            let advanced = match self.settings_panel.theme_editor.as_mut() {
                Some(editor) => match action {
                    ThemeHistoryAction::Undo => editor.confirm_undo(previous.appearance.theme),
                    ThemeHistoryAction::Redo => editor.confirm_redo(previous.appearance.theme),
                },
                None => false,
            };
            debug_assert!(advanced);
        }
        if self.trace_events {
            if let Some(editor) = self.settings_panel.theme_editor.as_ref() {
                let theme = &self.settings.appearance.theme;
                let foreground = theme.foreground.as_str();
                let background = theme.background.as_str();
                let ansi_one = theme.palette.get(1).map(String::as_str).unwrap_or("");
                eprintln!(
                    "[rustshell:event] theme editor history action={} saved={saved} written={saved} undo={} redo={} foreground={foreground} background={background} ansi1={ansi_one} name={:?}",
                    action.label(),
                    editor.undo_depth(),
                    editor.redo_depth(),
                    theme.name
                );
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn trace_theme_editor_history_record(&self, source: &str) {
        if !self.trace_events {
            return;
        }
        if let Some(editor) = self.settings_panel.theme_editor.as_ref() {
            let theme = &self.settings.appearance.theme;
            let foreground = theme.foreground.as_str();
            let background = theme.background.as_str();
            let ansi_one = theme.palette.get(1).map(String::as_str).unwrap_or("");
            eprintln!(
                "[rustshell:event] theme editor history record source={source} undo={} redo={} foreground={foreground} background={background} ansi1={ansi_one} name={:?}",
                editor.undo_depth(),
                editor.redo_depth(),
                theme.name
            );
        }
    }

    fn trace_theme_editor_hex(&self, action: &str) {
        if !self.trace_events {
            return;
        }
        if let Some(editor) = &self.settings_panel.theme_editor {
            eprintln!(
                "[rustshell:event] theme editor hex {action} index={} label={:?} draft={:?} error={:?}",
                editor.selected(),
                color_label(editor.selected()),
                editor.hex_draft(),
                editor.hex_error()
            );
        }
    }

    fn submit_theme_editor_hex(&mut self) {
        if !self.settings_panel.open || self.terminal.is_none() {
            return;
        }
        let previous = self.settings.clone();
        let prior_theme = previous.appearance.theme.clone();
        let Some(editor) = self.settings_panel.theme_editor.as_mut() else {
            return;
        };
        let index = editor.selected();
        let submitted_draft = editor.hex_draft().map(str::to_owned);
        let outcome = editor.submit_hex_input(&mut self.settings.appearance.theme);
        match outcome {
            HexSubmit::Applied(canonical) => {
                self.commit_settings_change(previous, false);
                if !self.settings_panel.failed {
                    if let Some(editor) = self.settings_panel.theme_editor.as_mut() {
                        editor.record_committed_change(prior_theme);
                    }
                    self.trace_theme_editor_history_record("hex");
                }
                let current = theme_color(&self.settings.appearance.theme, index).unwrap_or("");
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] theme editor hex applied index={index} label={:?} requested={canonical} color={current} saved={}",
                        color_label(index),
                        current == canonical
                    );
                }
            }
            HexSubmit::Unchanged(canonical) => {
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] theme editor hex unchanged index={index} label={:?} requested={canonical} color={canonical} saved=false written=false",
                        color_label(index)
                    );
                }
            }
            HexSubmit::Invalid(reason) => {
                if self.trace_events {
                    eprintln!(
                        "[rustshell:event] theme editor hex rejected index={index} label={:?} draft={submitted_draft:?} reason={reason:?}",
                        color_label(index)
                    );
                }
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn handle_settings_key(&mut self, event: &winit::event::KeyEvent) {
        if !self.settings_panel.open {
            return;
        }
        if self.settings_panel.theme_editor.is_some() {
            self.handle_theme_editor_key(event);
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.close_settings(),
            Key::Named(NamedKey::ArrowUp) => self.settings_panel.move_selection(-1),
            Key::Named(NamedKey::ArrowDown) => self.settings_panel.move_selection(1),
            Key::Named(NamedKey::Home) => self.settings_panel.select_first(),
            Key::Named(NamedKey::End) => self.settings_panel.select_last(),
            Key::Named(NamedKey::ArrowLeft) => {
                let selected = self.settings_panel.selected;
                self.adjust_settings_row(selected, -1);
            }
            Key::Named(NamedKey::ArrowRight) => {
                let selected = self.settings_panel.selected;
                self.adjust_settings_row(selected, 1);
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                let selected = self.settings_panel.selected;
                self.activate_settings_row(selected);
            }
            _ => return,
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn open_search(&mut self) {
        if self.terminal.is_none()
            || self.settings_panel.open
            || self.profile_picker.is_open()
            || self.wt_import.is_some()
        {
            return;
        }
        self.search.reset();
        self.search.open = true;
        self.selecting = false;
        self.ime_preedit.clear();
        self.ime_preedit_cursor = None;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn close_search(&mut self) {
        self.search.reset();
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn refresh_search(&mut self, choose_from_viewport: bool) {
        self.search.error = None;
        let result = self
            .terminal
            .as_ref()
            .map(|terminal| terminal.search_literal(&self.search.query));
        match result {
            Some(Ok(matches)) => {
                self.search.matches = matches;
                if self.search.matches.is_empty() {
                    self.search.current = None;
                } else if choose_from_viewport || self.search.current.is_none() {
                    let viewport_top = self
                        .terminal
                        .as_ref()
                        .map(|terminal| -(terminal.display_offset() as i32))
                        .unwrap_or(0);
                    let index = self
                        .search
                        .matches
                        .iter()
                        .position(|matched| matched.end_line >= viewport_top)
                        .unwrap_or(0);
                    self.search.current = Some(index);
                    self.reveal_current_search();
                } else {
                    let index = self
                        .search
                        .current
                        .unwrap_or(0)
                        .min(self.search.matches.len() - 1);
                    self.search.current = Some(index);
                }
            }
            Some(Err(error)) => {
                self.search.matches.clear();
                self.search.current = None;
                self.search.error = Some(error.to_string());
            }
            None => {
                self.search.matches.clear();
                self.search.current = None;
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn reveal_current_search(&mut self) {
        let Some(index) = self.search.current else {
            return;
        };
        let Some(matched) = self.search.matches.get(index).cloned() else {
            return;
        };
        if let Some(terminal) = &mut self.terminal {
            terminal.reveal_search_match(&matched);
        }
    }

    fn jump_search(&mut self, direction: i32) {
        let length = self.search.matches.len();
        if length == 0 {
            return;
        }
        let current = self.search.current.unwrap_or(0) as isize;
        let next = (current + direction as isize).rem_euclid(length as isize) as usize;
        self.search.current = Some(next);
        self.reveal_current_search();
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn append_search_text(&mut self, text: &str) {
        let mut changed = false;
        for character in text.chars() {
            if character.is_control() {
                continue;
            }
            if self.search.query.chars().count() >= 256 {
                break;
            }
            self.search.query.push(character);
            changed = true;
        }
        if changed {
            self.refresh_search(true);
        }
    }

    fn handle_search_key(&mut self, event: &winit::event::KeyEvent) {
        let mods = self.modifiers;
        let ctrl = mods.control_key();
        let alt = mods.alt_key();
        let shift = mods.shift_key();
        if mods.super_key() {
            return;
        }
        // While an IME is composing, text keys belong to the candidate session.
        // Escape explicitly cancels the local preedit; WinIT may also follow up
        // with an empty Preedit event.
        if !self.ime_preedit.is_empty() {
            if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
                self.ime_preedit.clear();
                self.ime_preedit_cursor = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            return;
        }
        let code = match event.physical_key {
            PhysicalKey::Code(code) => Some(code),
            PhysicalKey::Unidentified(_) => None,
        };
        let lower = match &event.logical_key {
            Key::Character(text) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(first), None) if first.is_ascii() => Some(first.to_ascii_lowercase()),
                    _ => None,
                }
            }
            _ => None,
        };
        let is_f = code == Some(KeyCode::KeyF) || lower == Some('f');
        let is_c = code == Some(KeyCode::KeyC) || lower == Some('c');
        let is_v = code == Some(KeyCode::KeyV) || lower == Some('v');

        if ctrl && !alt {
            if is_f && shift {
                self.close_search();
            } else if is_v {
                if let Ok(text) = read_clipboard() {
                    self.append_search_text(&text);
                }
            } else if is_c {
                let _ = write_clipboard(&self.search.query);
            }
            return;
        }
        if alt && !ctrl {
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.close_search();
                return;
            }
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::F3) => {
                self.jump_search(if shift { -1 } else { 1 });
                return;
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.jump_search(1);
                return;
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.jump_search(-1);
                return;
            }
            Key::Named(NamedKey::Backspace) => {
                if self.search.query.pop().is_some() {
                    self.refresh_search(true);
                }
                return;
            }
            _ => {}
        }
        if let Some(text) = event.text.as_deref() {
            self.append_search_text(text);
        } else if matches!(event.logical_key, Key::Named(NamedKey::Space)) {
            self.append_search_text(" ");
        }
    }

    fn handle_keyboard(&mut self, event: winit::event::KeyEvent, event_loop: &ActiveEventLoop) {
        if self.trace_input {
            eprintln!(
                "[rustshell:input] key state={:?} code={:?} logical={:?} text={:?} mods={:?}",
                event.state, event.physical_key, event.logical_key, event.text, self.modifiers
            );
        }
        if event.state != ElementState::Pressed {
            return;
        }
        self.wake_cursor_blink(Instant::now());
        let mods = self.modifiers;
        let ctrl = mods.control_key();
        let alt = mods.alt_key();
        let shift = mods.shift_key();
        let comma_shortcut = ctrl
            && !alt
            && !shift
            && (matches!(event.physical_key, PhysicalKey::Code(KeyCode::Comma))
                || matches!(&event.logical_key, Key::Character(text) if text == ","));
        if comma_shortcut {
            if self.wt_import.is_some() {
                return;
            }
            if self.settings_panel.open {
                self.close_settings();
            } else {
                self.open_settings();
            }
            return;
        }
        if self.wt_import.is_some() {
            self.handle_wt_import_key(&event);
            return;
        }
        if self.settings_panel.open {
            self.handle_settings_key(&event);
            return;
        }
        if self.profile_picker.is_open() {
            self.handle_profile_picker_key(&event);
            return;
        }
        // Window-level tab shortcuts are intentionally handled before search
        // and terminal input, but never while an IME composition is active.
        if self.ime_preedit.is_empty() {
            let code = match event.physical_key {
                PhysicalKey::Code(code) => Some(code),
                PhysicalKey::Unidentified(_) => None,
            };
            if ctrl && !alt {
                if shift && code == Some(KeyCode::KeyN) {
                    self.open_profile_picker();
                    return;
                }
                if shift && code == Some(KeyCode::KeyT) {
                    self.new_tab();
                    return;
                }
                if shift && code == Some(KeyCode::KeyW) && self.terminal.is_some() {
                    self.close_active_tab(event_loop);
                    return;
                }
                if shift && matches!(code, Some(KeyCode::ArrowLeft | KeyCode::ArrowRight)) {
                    let direction = if code == Some(KeyCode::ArrowLeft) {
                        -1
                    } else {
                        1
                    };
                    self.reorder_active_tab(direction);
                    return;
                }
                if matches!(event.logical_key, Key::Named(NamedKey::Tab)) {
                    self.select_relative_tab(if shift { -1 } else { 1 });
                    return;
                }
            }
            if alt && !ctrl && !shift && self.tabs.len() > 1 {
                if let Some(number) = code.and_then(keycode_digit) {
                    self.select_tab_number(number);
                    return;
                }
            }
        }
        if self.search.open {
            self.handle_search_key(&event);
            return;
        }
        if self.ime_preedit.is_empty() {
            if let Some(action) = font_zoom_action(&event.physical_key, ctrl, shift, alt) {
                self.apply_font_zoom(action);
                return;
            }
            if clear_scrollback_shortcut(&event.physical_key, ctrl, shift, alt) {
                self.apply_viewport_key(ViewportKeyAction::ClearScrollback);
                return;
            }
            if let Some(action) = viewport_key_action(&event.logical_key, ctrl, shift, alt) {
                self.apply_viewport_key(action);
                return;
            }
        }
        if self.pty_closed {
            if matches!(event.logical_key, Key::Named(NamedKey::Enter)) {
                self.close_active_tab(event_loop);
            }
            return;
        }
        let sup = mods.super_key();
        if sup {
            return;
        }
        let code = match event.physical_key {
            PhysicalKey::Code(code) => Some(code),
            PhysicalKey::Unidentified(_) => None,
        };
        let ch = match &event.logical_key {
            Key::Character(text) => Some(text.as_str()),
            _ => None,
        };
        let lower = ch.and_then(|text| {
            let mut chars = text.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                None
            } else {
                Some(first.to_ascii_lowercase())
            }
        });

        // Clipboard shortcuts take priority over sending control characters.
        let is_c = code == Some(KeyCode::KeyC) || lower == Some('c');
        let is_v = code == Some(KeyCode::KeyV) || lower == Some('v');
        let is_insert = matches!(event.logical_key, Key::Named(NamedKey::Insert));
        let is_f = code == Some(KeyCode::KeyF) || lower == Some('f');
        if ctrl && !alt && shift && is_f {
            self.open_search();
            return;
        }
        // AltGr is reported as Ctrl+Alt on Windows. Only consume these
        // shortcuts when Alt is absent so AltGr-produced characters still
        // reach the terminal through `event.text` below.
        if ctrl && !alt && shift && is_c {
            self.copy_selection();
            return;
        }
        if ctrl && !alt && ((!shift && is_c) || is_insert) {
            if self.copy_selection() {
                return;
            }
            if is_insert {
                return;
            }
        }
        if (ctrl && !alt && is_v) || (shift && !ctrl && !alt && is_insert) {
            self.paste_clipboard();
            return;
        }

        let app_cursor = self
            .terminal
            .as_ref()
            .is_some_and(|terminal| terminal.application_cursor());
        let named_sequence = named_key_sequence(&event.logical_key, app_cursor, shift, alt, ctrl);
        if let Some(sequence) = named_sequence {
            self.send_text(&sequence);
            return;
        }

        if ctrl && !alt {
            let control = code
                .and_then(keycode_letter)
                .or_else(|| lower.filter(|c| c.is_ascii_alphabetic()));
            if let Some(letter) = control {
                let byte = (letter as u8).wrapping_sub(b'a').wrapping_add(1);
                self.send_input_bytes(&[byte]);
                return;
            }
            if let Some(byte) = ch.and_then(|text| ctrl_symbol_byte(text.chars().next()?)) {
                self.send_input_bytes(&[byte]);
                return;
            }
        }

        if alt && !ctrl {
            if let Key::Character(text) = &event.logical_key {
                let mut bytes = Vec::with_capacity(text.len() + 1);
                bytes.push(0x1b);
                bytes.extend_from_slice(text.as_bytes());
                self.send_input_bytes(&bytes);
                return;
            }
        }

        if let Some(text) = event.text.as_deref() {
            if !text.is_empty() {
                // Windows may deliver a control code with Ctrl held. Forward
                // it verbatim when it is a real control character.
                if ctrl && !alt && !text.chars().all(|c| c.is_control()) {
                    // Unknown Ctrl combination with no terminal meaning.
                    if text.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return;
                    }
                }
                self.send_text(text);
                return;
            }
        }

        if matches!(event.logical_key, Key::Named(NamedKey::Space)) {
            self.send_text(" ");
        }
    }

    fn cell_at(&self, position: PhysicalPosition<f64>) -> Option<(usize, usize)> {
        let renderer = self.renderer.as_ref()?;
        let terminal = self.terminal.as_ref()?;
        let (cw, ch) = renderer.cell_size();
        let (origin_x, origin_y) = renderer.terminal_origin();
        let col = ((position.x as f32 - origin_x) / cw).floor() as isize;
        let row = ((position.y as f32 - origin_y) / ch).floor() as isize;
        Some((
            col.clamp(0, terminal.columns().saturating_sub(1) as isize) as usize,
            row.clamp(0, terminal.rows().saturating_sub(1) as isize) as usize,
        ))
    }

    /// Blink only the live foreground terminal cursor. Overlays own their own
    /// caret, unfocused/occluded windows make no timer demand, and an exited
    /// or scrolled-back session keeps its static rendering.
    fn wake_cursor_blink(&mut self, now: Instant) {
        if self.cursor_blink.wake(now) {
            if self.trace_events {
                eprintln!("[rustshell:event] cursor_blink activity visible=true");
            }
            // Input or output arriving during the hidden phase restores the
            // cursor immediately; do not wait for a later shell repaint.
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn cursor_blink_active(&self) -> bool {
        self.settings.terminal.cursor_blink
            && self.window.is_some()
            && self
                .terminal
                .as_ref()
                .is_some_and(|terminal| terminal.display_offset() == 0)
            && !self.pty_closed
            && self.window_focused
            && !self.window_occluded
            && !self.settings_panel.open
            && !self.profile_picker.is_open()
            && self.wt_import.is_none()
            && !self.search.open
            && self.ime_preedit.is_empty()
    }

    fn pump_cursor_blink(&mut self, event_loop: &ActiveEventLoop) {
        if self.cursor_blink_active() {
            let now = Instant::now();
            if self.cursor_blink.deadline().is_none() {
                self.cursor_blink.start(now);
            }
            if let Some(visible) = self.cursor_blink.advance(now) {
                if self.trace_events {
                    eprintln!("[rustshell:event] cursor_blink visible={visible}");
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            if let Some(deadline) = self.cursor_blink.deadline() {
                event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            }
        } else {
            let redraw_to_show = !self.cursor_blink.visible();
            self.cursor_blink.stop();
            event_loop.set_control_flow(ControlFlow::Wait);
            if redraw_to_show {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }
    }

    fn update_ime_cursor(&self) {
        if self.settings_panel.open || self.profile_picker.is_open() || self.wt_import.is_some() {
            return;
        }
        let (Some(window), Some(renderer), Some(terminal)) =
            (&self.window, &self.renderer, &self.terminal)
        else {
            return;
        };
        let mut snapshot = terminal.snapshot();
        if self.search.open {
            let mut input = self.search.query.clone();
            input.push_str(&self.ime_preedit);
            let status = self.search.status();
            overlay_search_bar(&mut snapshot, &input, &status, &self.theme);
        } else if !self.ime_preedit.is_empty() {
            overlay_ime(
                &mut snapshot,
                &self.ime_preedit,
                self.ime_preedit_cursor,
                &self.theme,
            );
        }
        let (cw, ch) = renderer.cell_size();
        let (origin_x, origin_y) = renderer.terminal_origin();
        let (col, row) = snapshot
            .cursor
            .map(|cursor| (cursor.column, cursor.row))
            .unwrap_or((0, 0));
        let x = origin_x + col as f32 * cw;
        let y = origin_y + row as f32 * ch;
        window.set_ime_cursor_area(
            PhysicalPosition::new(x.round() as i32, y.round() as i32),
            PhysicalSize::new(cw.ceil() as u32, ch.ceil() as u32),
        );
    }

    fn redraw(&mut self) {
        let started = Instant::now();
        let (Some(window), Some(renderer), Some(terminal)) =
            (&self.window, &mut self.renderer, &self.terminal)
        else {
            return;
        };
        if window.inner_size().width == 0 || window.inner_size().height == 0 {
            return;
        }
        let mut snapshot = terminal.snapshot();
        if let Some(cursor) = &mut snapshot.cursor {
            cursor.shape = match self.settings.terminal.cursor_style {
                CursorStyle::Block => CursorShape::Block,
                CursorStyle::Beam => CursorShape::Beam,
                CursorStyle::Underline => CursorShape::Underline,
            };
            if self.settings.terminal.cursor_blink && !self.cursor_blink.visible() {
                cursor.shape = CursorShape::Hidden;
            }
        }
        if self.wt_import.is_some() {
            if let Some(preview) = &self.wt_import {
                overlay_wt_import(
                    &mut snapshot,
                    &WtImportView {
                        lines: preview.visible_lines(),
                        applied: preview.applied(),
                        unsupported: preview.unsupported(),
                        warnings: preview.warnings(),
                        saved: preview.saved(),
                        error: preview.error(),
                        has_previous: preview.scroll() > 0,
                        has_next: preview.scroll() < preview.max_scroll(),
                    },
                    &self.theme,
                );
            }
        } else if self.settings_panel.open {
            if let Some(editor) = &self.settings_panel.theme_editor {
                overlay_theme_editor(
                    &mut snapshot,
                    &ThemeEditorView {
                        editor,
                        theme: &self.settings.appearance.theme,
                        status: &self.settings_panel.status,
                        failed: self.settings_panel.failed,
                    },
                    &self.theme,
                );
            } else {
                overlay_settings(
                    &mut snapshot,
                    &SettingsView {
                        settings: &self.settings,
                        selected: self.settings_panel.selected,
                        status: &self.settings_panel.status,
                        failed: self.settings_panel.failed,
                    },
                    &self.theme,
                );
            }
        } else if self.profile_picker.is_open() {
            overlay_profile_picker(
                &mut snapshot,
                &ProfilePickerView {
                    entries: self.profile_picker.entries(),
                    selected: self.profile_picker.selected(),
                },
                &self.theme,
            );
        } else if self.search.open {
            if !self.search.query.is_empty() {
                snapshot.highlight_search_matches(&self.search.matches, self.search.current);
            }
            let mut input = self.search.query.clone();
            input.push_str(&self.ime_preedit);
            let status = self.search.status();
            overlay_search_bar(&mut snapshot, &input, &status, &self.theme);
        } else if !self.ime_preedit.is_empty() {
            overlay_ime(
                &mut snapshot,
                &self.ime_preedit,
                self.ime_preedit_cursor,
                &self.theme,
            );
        }
        let tabs: Vec<TabView> = self
            .tabs
            .iter()
            .map(|tab| TabView {
                label: tab.label.clone(),
                active: tab.id == self.active_tab_id,
                exited: tab.exited,
            })
            .collect();
        match renderer.render(&snapshot, &self.theme, &tabs, self.tab_window_start) {
            Ok(RenderOutcome::Presented) => {
                self.render_error_reported = false;
                if let Some(trace) = &mut self.latency {
                    eprintln!("{}", trace.on_frame_presented(started, Instant::now()));
                }
                if self.trace_events && self.settings.terminal.cursor_blink {
                    // Timer/activity events are sampled before a frame is drawn;
                    // report the cursor state actually submitted, too. A pending
                    // redraw can be superseded or coalesced before presentation.
                    let presented = match snapshot.cursor.as_ref().map(|cursor| cursor.shape) {
                        Some(CursorShape::Hidden) => "hidden",
                        Some(_) => "visible",
                        None => "absent",
                    };
                    eprintln!("[rustshell:event] cursor_blink presented={presented}");
                }
            }
            Ok(RenderOutcome::Skipped) => {}
            Err(error) => {
                if !self.render_error_reported {
                    eprintln!("RustShell: {error}");
                    self.render_error_reported = true;
                }
            }
        }
    }

    fn resize_active_terminal_to_grid(&mut self) {
        let Some((cols, rows)) = self.renderer.as_ref().map(Renderer::grid_size) else {
            return;
        };
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        let mut resized = false;
        if terminal.columns() != cols || terminal.rows() != rows {
            terminal.resize(cols, rows);
            resized = true;
            if let Some(pty) = &mut self.pty {
                if !self.pty_closed {
                    let _ = pty.resize(
                        cols.clamp(1, u16::MAX as usize) as u16,
                        rows.clamp(1, u16::MAX as usize) as u16,
                    );
                }
            }
        }
        if resized && self.search.open && !self.search.query.is_empty() {
            // Reflow and resizing change absolute line positions and wrapping.
            self.refresh_search(false);
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn after_resize(&mut self, size: PhysicalSize<u32>) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        if size.width == 0 || size.height == 0 {
            return;
        }
        renderer.resize(size);
        self.sync_tab_window();
        self.resize_active_terminal_to_grid();
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("RustShell")
            .with_window_icon(window_icon())
            .with_inner_size(LogicalOrPhysical::default_size())
            .with_min_inner_size(winit::dpi::LogicalSize::new(360.0, 240.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("RustShell: 创建窗口失败：{error}");
                event_loop.exit();
                return;
            }
        };
        window.set_cursor(CursorIcon::Text);
        window.set_ime_allowed(true);
        match pollster::block_on(Renderer::new(
            window.clone(),
            event_loop.owned_display_handle(),
            &self.settings.appearance,
        )) {
            Ok(renderer) => {
                let (cols, rows) = renderer.grid_size();
                let font_families = renderer.monospace_families();
                if self.trace_events {
                    for (index, family) in font_families.iter().enumerate() {
                        eprintln!("[rustshell:event] font available index={index} name={family:?}");
                    }
                }
                self.font_families = font_families;
                self.window = Some(window.clone());
                self.renderer = Some(renderer);
                if self.trace_events {
                    if let Some(renderer) = &self.renderer {
                        let (cell_width, cell_height) = renderer.cell_size();
                        eprintln!(
                            "[rustshell:event] font startup family={:?} cell_width={cell_width:.3} cell_height={cell_height:.3} installed={} size={:.2}",
                            self.settings.appearance.font_family,
                            self.font_families.len(),
                            self.settings.appearance.font_size
                        );
                    }
                }
                if let Err(error) = self.start_session(cols, rows) {
                    eprintln!("RustShell: {error}");
                    event_loop.exit();
                    return;
                }
                self.update_ime_cursor();
                window.request_redraw();
            }
            Err(error) => {
                eprintln!("RustShell: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self
            .window
            .as_ref()
            .is_none_or(|window| window.id() != window_id)
        {
            return;
        }
        if self.trace_events
            && matches!(
                &event,
                WindowEvent::Focused(_)
                    | WindowEvent::Occluded(_)
                    | WindowEvent::RedrawRequested
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::ThemeChanged(_)
            )
        {
            eprintln!("[rustshell:event] window {event:?}");
        }
        match event {
            WindowEvent::CloseRequested => {
                if !self.any_running()
                    || confirm_termination(
                        "关闭 RustShell",
                        "仍有终端进程在运行。关闭窗口将终止所有标签页及其子进程。",
                    )
                {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => {
                self.pump_pty();
                self.redraw();
                self.update_ime_cursor();
            }
            WindowEvent::Resized(size) => self.after_resize(size),
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(renderer) = &mut self.renderer {
                    if let Err(error) = renderer.set_appearance(&self.settings.appearance) {
                        eprintln!("RustShell: DPI 变更后重建字体失败：{error}");
                    }
                }
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    self.after_resize(size);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_keyboard(event, event_loop);
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Commit(text) => {
                    if self.trace_input {
                        eprintln!("[rustshell:input] ime commit {text:?}");
                    }
                    self.ime_preedit.clear();
                    self.ime_preedit_cursor = None;
                    if self.settings_panel.open
                        || self.profile_picker.is_open()
                        || self.wt_import.is_some()
                    {
                        // Native IME is disabled while a modal is visible.
                        // Ignore a late commit already in flight.
                    } else if self.search.open {
                        self.append_search_text(&text);
                    } else if !self.pty_closed && !text.is_empty() {
                        self.send_text(&text);
                    }
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                Ime::Preedit(text, cursor) => {
                    if self.trace_input {
                        eprintln!("[rustshell:input] ime preedit {text:?} cursor={cursor:?}");
                    }
                    if self.settings_panel.open
                        || self.profile_picker.is_open()
                        || self.wt_import.is_some()
                    {
                        return;
                    }
                    self.ime_preedit = text;
                    self.ime_preedit_cursor = cursor;
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                Ime::Enabled => {}
                Ime::Disabled => {
                    self.ime_preedit.clear();
                    self.ime_preedit_cursor = None;
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            },
            WindowEvent::Focused(focused) => {
                // Focus alone does not change any rendered content: there is
                // no focus ornament. Re-presenting the same grid on activation
                // wakes the GPU and can rebuild text-layout resources even
                // though nothing changed. The opt-in cursor blink timer is
                // armed or paused separately in `about_to_wait`.
                if focused != self.window_focused {
                    self.window_focused = focused;
                    self.sync_terminal_focus();
                }
                if !focused {
                    self.selecting = false;
                    self.last_click = None;
                    self.last_mouse_cell = None;
                    self.tab_drag = None;
                    if let Some(button) = self.pressed_mouse.take() {
                        if let Some((column, row)) = self.cell_at(self.cursor_position) {
                            if !self.pty_closed {
                                self.report_mouse_event(TermMouseEvent::Up(button), column, row);
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.settings_panel.open
                    || self.profile_picker.is_open()
                    || self.wt_import.is_some()
                {
                    return;
                }
                if self.terminal.is_none() {
                    return;
                }
                self.wake_cursor_blink(Instant::now());
                if self.actual_tab_at_pointer().is_some() {
                    return;
                }
                let cell_h = self
                    .renderer
                    .as_ref()
                    .map(|renderer| renderer.cell_size().1)
                    .unwrap_or(20.0);
                let delta_lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / cell_h.max(1.0),
                };
                // Touchpads deliver fractional line and pixel deltas. Keep the
                // remainder so slow movement is not rounded to zero forever.
                let total = delta_lines + self.scroll_remainder;
                let lines = total.trunc() as i32;
                self.scroll_remainder = total - lines as f32;
                if lines == 0 {
                    return;
                }
                let steps = lines.unsigned_abs().min(256);
                if !self.pty_closed && self.pointer_reports_to_terminal() {
                    let (column, row) = self.cell_at(self.cursor_position).unwrap_or((0, 0));
                    let event = if lines > 0 {
                        TermMouseEvent::ScrollUp
                    } else {
                        TermMouseEvent::ScrollDown
                    };
                    let modifiers = self.mouse_modifiers();
                    let mut report = Vec::new();
                    for _ in 0..steps {
                        if let Some(bytes) = self.terminal.as_ref().and_then(|terminal| {
                            terminal.report_mouse_input(event, column, row, modifiers)
                        }) {
                            report.extend_from_slice(&bytes);
                        }
                    }
                    if !report.is_empty() {
                        if self.trace_input {
                            eprintln!(
                                "[rustshell:input] mouse {event:?} x{steps} cell=({column},{row}) bytes={report:?}"
                            );
                        }
                        self.write_pty(&report);
                        return;
                    }
                }
                let alternate_scroll = self.terminal.as_ref().is_some_and(|terminal| {
                    terminal.alternate_screen() && terminal.alternate_scroll()
                });
                if alternate_scroll && !self.pty_closed && !self.search.open {
                    let application_cursor = self
                        .terminal
                        .as_ref()
                        .is_some_and(|terminal| terminal.application_cursor());
                    let bytes = alternate_scroll_bytes(lines, application_cursor);
                    self.write_pty(&bytes);
                    return;
                }
                if let Some(terminal) = &mut self.terminal {
                    terminal.scroll_display(lines);
                }
                if self.trace_input {
                    if let Some(terminal) = &self.terminal {
                        eprintln!(
                            "[rustshell:input] viewport scroll lines={lines} offset={} history={} alternate={} shift={}",
                            terminal.display_offset(),
                            terminal.history_size(),
                            terminal.alternate_screen(),
                            self.modifiers.shift_key()
                        );
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.settings_panel.open
                    || self.profile_picker.is_open()
                    || self.wt_import.is_some()
                {
                    return;
                }
                if state == ElementState::Pressed {
                    self.wake_cursor_blink(Instant::now());
                }
                if state == ElementState::Released
                    && button == WinitMouseButton::Left
                    && self.tab_drag.take().is_some()
                {
                    return;
                }
                if state == ElementState::Pressed {
                    self.tab_drag = None;
                    let overflow = self.renderer.as_ref().and_then(|renderer| {
                        renderer.tab_overflow_hit(
                            self.cursor_position.x as f32,
                            self.cursor_position.y as f32,
                        )
                    });
                    let layout = self.tab_window();
                    match overflow {
                        Some(TabOverflowButton::Previous) if layout.has_previous() => {
                            self.activate_overflow_tab(-1);
                            return;
                        }
                        Some(TabOverflowButton::Next) if layout.has_next() => {
                            self.activate_overflow_tab(1);
                            return;
                        }
                        _ => {}
                    }
                    if let Some(index) = self.actual_tab_at_pointer() {
                        let id = self.tabs[index].id;
                        if button == WinitMouseButton::Middle {
                            if id == self.active_tab_id {
                                self.close_active_tab(event_loop);
                            } else {
                                self.close_parked_tab(id);
                            }
                        } else if button == WinitMouseButton::Left {
                            self.activate_tab(id);
                            self.tab_drag = Some(TabDrag { id });
                            if let Some(window) = &self.window {
                                window.request_redraw();
                            }
                        }
                        return;
                    }
                }
                if self.search.open {
                    return;
                }
                let terminal_button = winit_mouse_button(button);
                match state {
                    ElementState::Pressed => {
                        let Some(terminal_button) = terminal_button else {
                            return;
                        };
                        let Some((column, row)) = self.cell_at(self.cursor_position) else {
                            return;
                        };
                        if self.pty_closed {
                            return;
                        }
                        if !self.pointer_reports_to_terminal()
                            && right_click_pastes(button, self.settings.terminal.right_click_paste)
                        {
                            self.pressed_mouse = None;
                            self.last_mouse_cell = None;
                            self.paste_clipboard();
                            return;
                        }
                        if self.pointer_reports_to_terminal() {
                            self.last_click = None;
                            self.pressed_mouse = Some(terminal_button);
                            self.last_mouse_cell = Some((column, row));
                            self.report_mouse_event(
                                TermMouseEvent::Down(terminal_button),
                                column,
                                row,
                            );
                        } else if button == WinitMouseButton::Left {
                            self.pressed_mouse = None;
                            self.last_mouse_cell = None;
                            self.begin_local_selection(column, row);
                        }
                    }
                    ElementState::Released => {
                        if let Some(terminal_button) = terminal_button {
                            if self.pressed_mouse == Some(terminal_button) {
                                self.pressed_mouse = None;
                                if let Some((column, row)) = self.cell_at(self.cursor_position) {
                                    self.last_mouse_cell = Some((column, row));
                                    if !self.pty_closed {
                                        self.report_mouse_event(
                                            TermMouseEvent::Up(terminal_button),
                                            column,
                                            row,
                                        );
                                    }
                                }
                                return;
                            }
                        }
                        if button == WinitMouseButton::Left && self.selecting {
                            self.selecting = false;
                            if self.settings.terminal.copy_on_select {
                                self.copy_selection();
                            }
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_position = position;
                if self.tab_drag.is_some() {
                    self.reorder_dragged_tab(position.x as f32);
                    return;
                }
                if self.selecting {
                    if let Some((col, row)) = self.cell_at(position) {
                        if let Some(terminal) = &mut self.terminal {
                            terminal.update_selection(col, row);
                            if let Some(window) = &self.window {
                                window.request_redraw();
                            }
                        }
                    }
                    return;
                }
                if self.pty_closed || !self.pointer_reports_to_terminal() {
                    return;
                }
                let Some((column, row)) = self.cell_at(position) else {
                    return;
                };
                if self.last_mouse_cell == Some((column, row)) {
                    return;
                }
                self.last_mouse_cell = Some((column, row));
                let event = match self.pressed_mouse {
                    Some(button) => TermMouseEvent::Drag(button),
                    None => TermMouseEvent::Motion,
                };
                self.report_mouse_event(event, column, row);
            }
            WindowEvent::Occluded(occluded) => {
                self.window_occluded = occluded;
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Wake => self.pump_pty(),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.pump_pty();
        self.pump_cursor_blink(event_loop);
    }
}

struct LogicalOrPhysical;

impl LogicalOrPhysical {
    fn default_size() -> winit::dpi::Size {
        winit::dpi::LogicalSize::new(1120.0, 700.0).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewportKeyAction {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    ClearScrollback,
}

impl ViewportKeyAction {
    fn label(self) -> &'static str {
        match self {
            Self::LineUp => "line-up",
            Self::LineDown => "line-down",
            Self::PageUp => "page-up",
            Self::PageDown => "page-down",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::ClearScrollback => "clear-scrollback",
        }
    }
}

/// Ctrl+Shift+K discards retained history rather than reaching the foreground
/// application. Match the physical key so keyboard layouts that change the
/// character produced by Shift+K still address the same command.
fn clear_scrollback_shortcut(
    physical_key: &PhysicalKey,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> bool {
    ctrl && shift && !alt && matches!(physical_key, PhysicalKey::Code(KeyCode::KeyK))
}

/// Ctrl with the main-row plus/minus/zero keys, or the numeric keypad.
/// Shift is meaningful for typing `+` on the main row, but a shifted minus or
/// zero is a different chord and continues through ordinary routing.
fn font_zoom_action(
    physical_key: &PhysicalKey,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> Option<FontZoom> {
    if !ctrl || alt {
        return None;
    }
    let PhysicalKey::Code(code) = physical_key else {
        return None;
    };
    match code {
        KeyCode::Equal | KeyCode::NumpadAdd => Some(FontZoom::Increase),
        KeyCode::Minus | KeyCode::NumpadSubtract if !shift => Some(FontZoom::Decrease),
        KeyCode::Digit0 | KeyCode::Numpad0 if !shift => Some(FontZoom::Reset),
        _ => None,
    }
}

/// Window-level viewport shortcuts. Ctrl+Shift+arrows/page/Home/End follow
/// Windows Terminal conventions; Shift+PageUp/Down are the common xterm alias.
/// Ordinary modified keys, including AltGr, remain terminal input.
fn viewport_key_action(key: &Key, ctrl: bool, shift: bool, alt: bool) -> Option<ViewportKeyAction> {
    if alt || !shift {
        return None;
    }
    let Key::Named(named) = key else {
        return None;
    };
    match named {
        NamedKey::ArrowUp if ctrl => Some(ViewportKeyAction::LineUp),
        NamedKey::ArrowDown if ctrl => Some(ViewportKeyAction::LineDown),
        NamedKey::PageUp => Some(ViewportKeyAction::PageUp),
        NamedKey::PageDown => Some(ViewportKeyAction::PageDown),
        NamedKey::Home if ctrl => Some(ViewportKeyAction::Top),
        NamedKey::End if ctrl => Some(ViewportKeyAction::Bottom),
        _ => None,
    }
}

/// Encode named keys as xterm-compatible byte sequences. Modified cursor and
/// function keys use the `CSI 1 ; modifier final` form instead of losing their
/// modifiers; unmodified arrows and Home/End still honour DECCKM (application
/// cursor mode). The modifier parameter is 1 + Shift(1) + Alt(2) + Ctrl(4).
fn named_key_sequence(
    key: &Key,
    app_cursor: bool,
    shift: bool,
    alt: bool,
    ctrl: bool,
) -> Option<String> {
    let Key::Named(named) = key else {
        return None;
    };
    let modifier = 1 + u8::from(shift) + (u8::from(alt) << 1) + (u8::from(ctrl) << 2);
    let cursor = |final_byte: char| -> String {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{final_byte}")
        } else if app_cursor {
            format!("\x1bO{final_byte}")
        } else {
            format!("\x1b[{final_byte}")
        }
    };
    let tilde = |number: u8| -> String {
        if modifier > 1 {
            format!("\x1b[{number};{modifier}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    let function_key = |final_byte: char| -> String {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{final_byte}")
        } else {
            format!("\x1bO{final_byte}")
        }
    };
    Some(match named {
        NamedKey::ArrowUp => cursor('A'),
        NamedKey::ArrowDown => cursor('B'),
        NamedKey::ArrowRight => cursor('C'),
        NamedKey::ArrowLeft => cursor('D'),
        NamedKey::Home => cursor('H'),
        NamedKey::End => cursor('F'),
        NamedKey::Insert => tilde(2),
        NamedKey::Delete => tilde(3),
        NamedKey::PageUp => tilde(5),
        NamedKey::PageDown => tilde(6),
        NamedKey::F1 => function_key('P'),
        NamedKey::F2 => function_key('Q'),
        NamedKey::F3 => function_key('R'),
        NamedKey::F4 => function_key('S'),
        NamedKey::F5 => tilde(15),
        NamedKey::F6 => tilde(17),
        NamedKey::F7 => tilde(18),
        NamedKey::F8 => tilde(19),
        NamedKey::F9 => tilde(20),
        NamedKey::F10 => tilde(21),
        NamedKey::F11 => tilde(23),
        NamedKey::F12 => tilde(24),
        NamedKey::Tab if shift && !alt && !ctrl => String::from("\x1b[Z"),
        NamedKey::Tab if !shift && !alt && !ctrl => String::from("\t"),
        NamedKey::Enter => String::from("\r"),
        NamedKey::Backspace if ctrl && !alt => String::from("\x17"),
        NamedKey::Backspace if alt && !ctrl => String::from("\x1b\x7f"),
        NamedKey::Backspace => String::from("\x7f"),
        NamedKey::Escape => String::from("\x1b"),
        // Ctrl+Alt is AltGr on Windows; leave a character produced by that
        // chord to the text path instead of replacing it with an ASCII space.
        NamedKey::Space if ctrl && alt => return None,
        NamedKey::Space if ctrl && !alt => String::from("\0"),
        NamedKey::Space => String::from(" "),
        _ => return None,
    })
}

fn keycode_letter(code: KeyCode) -> Option<char> {
    let letter = match code {
        KeyCode::KeyA => 'a',
        KeyCode::KeyB => 'b',
        KeyCode::KeyC => 'c',
        KeyCode::KeyD => 'd',
        KeyCode::KeyE => 'e',
        KeyCode::KeyF => 'f',
        KeyCode::KeyG => 'g',
        KeyCode::KeyH => 'h',
        KeyCode::KeyI => 'i',
        KeyCode::KeyJ => 'j',
        KeyCode::KeyK => 'k',
        KeyCode::KeyL => 'l',
        KeyCode::KeyM => 'm',
        KeyCode::KeyN => 'n',
        KeyCode::KeyO => 'o',
        KeyCode::KeyP => 'p',
        KeyCode::KeyQ => 'q',
        KeyCode::KeyR => 'r',
        KeyCode::KeyS => 's',
        KeyCode::KeyT => 't',
        KeyCode::KeyU => 'u',
        KeyCode::KeyV => 'v',
        KeyCode::KeyW => 'w',
        KeyCode::KeyX => 'x',
        KeyCode::KeyY => 'y',
        KeyCode::KeyZ => 'z',
        _ => return None,
    };
    Some(letter)
}

fn keycode_digit(code: KeyCode) -> Option<usize> {
    let index = match code {
        KeyCode::Digit1 => 0,
        KeyCode::Digit2 => 1,
        KeyCode::Digit3 => 2,
        KeyCode::Digit4 => 3,
        KeyCode::Digit5 => 4,
        KeyCode::Digit6 => 5,
        KeyCode::Digit7 => 6,
        KeyCode::Digit8 => 7,
        KeyCode::Digit9 => 8,
        _ => return None,
    };
    Some(index)
}

fn relative_tab_index(current: usize, count: usize, direction: i32) -> Option<usize> {
    if count < 2 || current >= count {
        return None;
    }
    Some((current as i32 + direction).rem_euclid(count as i32) as usize)
}

/// Move a dragged tab into the pointer slot, clamping a drag beyond either
/// end to the outermost tab. Only the display metadata moves: the active id,
/// parked sessions and every PTY stay bound to their original tab.
fn move_tab_to_slot(tabs: &mut [TabMeta], id: u64, slot: usize) -> Option<(usize, usize)> {
    if tabs.len() < 2 {
        return None;
    }
    let from = tabs.iter().position(|tab| tab.id == id)?;
    let to = slot.min(tabs.len() - 1);
    if from == to {
        return None;
    }
    if from < to {
        tabs[from..=to].rotate_left(1);
    } else {
        tabs[to..=from].rotate_right(1);
    }
    Some((from, to))
}

/// Keyboard reordering moves the active tab one visible slot and stops at the
/// edges instead of wrapping, so repeated shortcuts cannot jump across the bar.
fn adjacent_tab_slot(current: usize, count: usize, direction: i32) -> Option<usize> {
    if count < 2 || current >= count || direction == 0 {
        return None;
    }
    let target = if direction < 0 {
        current.checked_sub(1)?
    } else {
        current.checked_add(1)?
    };
    (target < count).then_some(target)
}

/// Return the focus notification that must be sent to keep `reported` aligned
/// with the child's mode-1004 state and its actual foreground ownership.
fn focus_report_transition(
    reported: &mut bool,
    wants_focus: bool,
    reporting_enabled: bool,
) -> Option<bool> {
    if !reporting_enabled {
        // DECRST 1004 retires the child's request; no focus-out is owed.
        *reported = false;
        return None;
    }
    if *reported == wants_focus {
        return None;
    }
    *reported = wants_focus;
    Some(wants_focus)
}

fn confirm_termination(title: &str, message: &str) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO,
        };
        let wide =
            |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
        let title = wide(title);
        let message = wide(message);
        let result = unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            )
        };
        result == IDYES
    }
    #[cfg(not(windows))]
    {
        let _ = (title, message);
        false
    }
}

fn ctrl_symbol_byte(ch: char) -> Option<u8> {
    match ch {
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

fn clean_title(title: &str) -> String {
    title
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Shells commonly publish their full executable path as the window title.
/// Keep that on the caption, but show the executable name in a tab so several
/// shells share a useful label instead of the same truncated `C:\Program...`.
fn friendly_tab_label(title: &str) -> String {
    let path = std::path::Path::new(title);
    if path.is_absolute() {
        if let Some(stem) = path.file_stem() {
            let stem = stem.to_string_lossy();
            if !stem.is_empty() {
                return stem.into_owned();
            }
        }
    }
    title.to_owned()
}

fn exit_notice(code: Option<u32>) -> String {
    match code {
        Some(code) => {
            format!("\r\n[RustShell] 终端进程已退出（退出代码 {code}）。按 Enter 关闭此标签页（仅剩一个时将关闭窗口）。\r\n")
        }
        None => {
            "\r\n[RustShell] 终端进程已退出（退出代码未知）。按 Enter 关闭此标签页（仅剩一个时将关闭窗口）。\r\n".to_owned()
        }
    }
}

fn winit_mouse_button(button: WinitMouseButton) -> Option<TermMouseButton> {
    match button {
        WinitMouseButton::Left => Some(TermMouseButton::Left),
        WinitMouseButton::Middle => Some(TermMouseButton::Middle),
        WinitMouseButton::Right => Some(TermMouseButton::Right),
        WinitMouseButton::Back | WinitMouseButton::Forward | WinitMouseButton::Other(_) => None,
    }
}

/// Local right-button paste is strictly opt-in and bound to one button. It is
/// checked only after the tab strip and modal guards, and only when pointer
/// reporting is not taking the gesture for the terminal application.
fn right_click_pastes(button: WinitMouseButton, enabled: bool) -> bool {
    enabled && button == WinitMouseButton::Right
}

fn alternate_scroll_bytes(lines: i32, application_cursor: bool) -> Vec<u8> {
    let sequence: &[u8] = match (lines > 0, application_cursor) {
        (true, true) => b"\x1bOA",
        (true, false) => b"\x1b[A",
        (false, true) => b"\x1bOB",
        (false, false) => b"\x1b[B",
    };
    let mut bytes = Vec::with_capacity(sequence.len() * lines.unsigned_abs().min(256) as usize);
    for _ in 0..lines.unsigned_abs().min(256) {
        bytes.extend_from_slice(sequence);
    }
    bytes
}

fn multi_click_interval() -> Duration {
    #[cfg(windows)]
    {
        // Respect the user's Windows double-click setting (clamped by Win32).
        let milliseconds =
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
        Duration::from_millis(u64::from(milliseconds))
    }
    #[cfg(not(windows))]
    {
        Duration::from_millis(500)
    }
}

fn next_click(
    previous: Option<ClickRecord>,
    now: Instant,
    column: usize,
    row: usize,
    interval: Duration,
) -> ClickRecord {
    let count = match previous {
        Some(previous)
            if previous.column == column
                && previous.row == row
                && now.saturating_duration_since(previous.at) <= interval =>
        {
            if previous.count >= 3 {
                1
            } else {
                previous.count + 1
            }
        }
        _ => 1,
    };
    ClickRecord {
        at: now,
        column,
        row,
        count,
    }
}

fn selection_kind_for_click(count: u8) -> SelectionKind {
    match count {
        2 => SelectionKind::Word,
        3 => SelectionKind::Line,
        _ => SelectionKind::Simple,
    }
}

fn write_clipboard(text: &str) -> std::result::Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败：{e}"))?;
    clipboard
        .set_text(text.to_owned())
        .map_err(|e| format!("写入剪贴板失败：{e}"))
}

fn read_clipboard() -> std::result::Result<String, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败：{e}"))?;
    clipboard
        .get_text()
        .map_err(|e| format!("读取剪贴板失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::{
        adjacent_tab_slot, alternate_scroll_bytes, clear_scrollback_shortcut, exit_notice,
        focus_report_transition, font_zoom_action, friendly_tab_label, keycode_digit,
        move_tab_to_slot, named_key_sequence, next_click, relative_tab_index, right_click_pastes,
        selection_kind_for_click, viewport_key_action, ClickRecord, TabMeta, ViewportKeyAction,
    };
    use crate::settings_ui::FontZoom;
    use rustshell_term_core::SelectionKind;
    use std::time::{Duration, Instant};
    use winit::event::MouseButton as WinitMouseButton;
    use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

    #[test]
    fn exit_notice_is_readable_for_known_and_unknown_codes() {
        let known = exit_notice(Some(42));
        assert!(known.contains("终端进程已退出"));
        assert!(known.contains("退出代码 42"));
        assert!(known.contains("按 Enter 关闭此标签页"));
        let unknown = exit_notice(None);
        assert!(unknown.contains("退出代码未知"));
    }

    #[test]
    fn click_streak_selects_words_and_lines_then_resets() {
        let start = Instant::now();
        let interval = Duration::from_millis(500);
        let first = next_click(None, start, 5, 2, interval);
        assert_eq!(first.count, 1);
        assert_eq!(selection_kind_for_click(first.count), SelectionKind::Simple);

        let second = next_click(
            Some(first),
            start + Duration::from_millis(200),
            5,
            2,
            interval,
        );
        assert_eq!(second.count, 2);
        assert_eq!(selection_kind_for_click(second.count), SelectionKind::Word);

        let third = next_click(
            Some(second),
            start + Duration::from_millis(350),
            5,
            2,
            interval,
        );
        assert_eq!(third.count, 3);
        assert_eq!(selection_kind_for_click(third.count), SelectionKind::Line);

        let fourth = next_click(
            Some(third),
            start + Duration::from_millis(450),
            5,
            2,
            interval,
        );
        assert_eq!(fourth.count, 1, "a fourth click begins a new streak");
    }

    #[test]
    fn click_streak_breaks_on_distance_delay_and_cell_change() {
        let start = Instant::now();
        let interval = Duration::from_millis(500);
        let first = next_click(None, start, 5, 2, interval);
        let slow = next_click(
            Some(first),
            start + Duration::from_millis(501),
            5,
            2,
            interval,
        );
        assert_eq!(slow.count, 1);

        let elsewhere = next_click(
            Some(ClickRecord { count: 2, ..slow }),
            start + Duration::from_millis(600),
            6,
            2,
            interval,
        );
        assert_eq!(elsewhere.count, 1);
    }

    #[test]
    fn alternate_scroll_emits_normal_or_application_cursor_arrows() {
        assert_eq!(alternate_scroll_bytes(2, false), b"\x1b[A\x1b[A");
        assert_eq!(alternate_scroll_bytes(-1, false), b"\x1b[B");
        assert_eq!(alternate_scroll_bytes(2, true), b"\x1bOA\x1bOA");
        assert_eq!(alternate_scroll_bytes(-1, true), b"\x1bOB");
        assert_eq!(alternate_scroll_bytes(0, false), b"");
    }

    #[test]
    fn right_click_paste_is_opt_in_and_never_claims_other_mouse_buttons() {
        assert!(!right_click_pastes(WinitMouseButton::Right, false));
        assert!(right_click_pastes(WinitMouseButton::Right, true));
        for button in [
            WinitMouseButton::Left,
            WinitMouseButton::Middle,
            WinitMouseButton::Back,
            WinitMouseButton::Forward,
            WinitMouseButton::Other(7),
        ] {
            assert!(!right_click_pastes(button, true));
            assert!(!right_click_pastes(button, false));
        }
    }

    #[test]
    fn tab_navigation_wraps_and_digits_map_to_zero_based_positions() {
        assert_eq!(relative_tab_index(0, 3, 1), Some(1));
        assert_eq!(relative_tab_index(2, 3, 1), Some(0));
        assert_eq!(relative_tab_index(0, 3, -1), Some(2));
        assert_eq!(relative_tab_index(0, 1, 1), None);
        assert_eq!(relative_tab_index(3, 3, 1), None);
        assert_eq!(keycode_digit(KeyCode::Digit1), Some(0));
        assert_eq!(keycode_digit(KeyCode::Digit3), Some(2));
        assert_eq!(keycode_digit(KeyCode::Digit9), Some(8));
        assert_eq!(keycode_digit(KeyCode::Digit0), None);
    }

    #[test]
    fn dragged_tab_reorders_visible_metadata_and_clamps_at_both_edges() {
        let tab = |id, label: &str| TabMeta {
            id,
            label: label.to_owned(),
            exited: false,
        };
        let ids = |tabs: &[TabMeta]| tabs.iter().map(|tab| tab.id).collect::<Vec<_>>();
        let mut tabs = vec![tab(11, "ALPHA"), tab(22, "BRAVO"), tab(33, "CHARLIE")];

        assert_eq!(move_tab_to_slot(&mut tabs, 11, 2), Some((0, 2)));
        assert_eq!(ids(&tabs), [22, 33, 11]);
        assert_eq!(tabs[2].label, "ALPHA", "the identity keeps its label");
        assert_eq!(move_tab_to_slot(&mut tabs, 11, 0), Some((2, 0)));
        assert_eq!(ids(&tabs), [11, 22, 33]);
        assert_eq!(move_tab_to_slot(&mut tabs, 22, 99), Some((1, 2)));
        assert_eq!(ids(&tabs), [11, 33, 22]);
        assert_eq!(move_tab_to_slot(&mut tabs, 99, 0), None);
        assert_eq!(move_tab_to_slot(&mut tabs, 33, 1), None);
        assert_eq!(ids(&tabs), [11, 33, 22], "no-op moves preserve order");

        let mut single = vec![tab(11, "ONLY")];
        assert_eq!(move_tab_to_slot(&mut single, 11, 0), None);
        assert_eq!(ids(&single), [11]);
    }

    #[test]
    fn keyboard_tab_reorder_moves_one_slot_stops_at_edges_and_keeps_active_id() {
        assert_eq!(adjacent_tab_slot(2, 3, -1), Some(1));
        assert_eq!(adjacent_tab_slot(1, 3, -1), Some(0));
        assert_eq!(adjacent_tab_slot(0, 3, -1), None);
        assert_eq!(adjacent_tab_slot(0, 3, 1), Some(1));
        assert_eq!(adjacent_tab_slot(1, 3, 1), Some(2));
        assert_eq!(adjacent_tab_slot(2, 3, 1), None);
        assert_eq!(adjacent_tab_slot(0, 3, 0), None);
        assert_eq!(adjacent_tab_slot(0, 1, 1), None);
        assert_eq!(adjacent_tab_slot(3, 3, -1), None);

        let tab = |id, label: &str| TabMeta {
            id,
            label: label.to_owned(),
            exited: false,
        };
        let ids = |tabs: &[TabMeta]| tabs.iter().map(|tab| tab.id).collect::<Vec<_>>();
        let mut tabs = vec![tab(11, "ALPHA"), tab(22, "BRAVO"), tab(33, "CHARLIE")];
        let active = 33;
        let left = adjacent_tab_slot(2, tabs.len(), -1).unwrap();
        assert_eq!(move_tab_to_slot(&mut tabs, active, left), Some((2, 1)));
        assert_eq!(ids(&tabs), [11, 33, 22]);
        assert_eq!(tabs[1].label, "CHARLIE", "the restored tab keeps its label");
        let left = adjacent_tab_slot(1, tabs.len(), -1).unwrap();
        assert_eq!(move_tab_to_slot(&mut tabs, active, left), Some((1, 0)));
        assert_eq!(ids(&tabs), [33, 11, 22]);
        assert_eq!(move_tab_to_slot(&mut tabs, 22, 2), None);
        assert_eq!(ids(&tabs), [33, 11, 22], "the right edge is a no-op");
        assert_eq!(move_tab_to_slot(&mut tabs, active, 0), None);
        assert_eq!(ids(&tabs), [33, 11, 22], "the left edge is a no-op");
        assert_eq!(
            tabs.iter().find(|tab| tab.id == active).unwrap().label,
            "CHARLIE"
        );
    }

    #[test]
    fn focus_reports_follow_mode_window_and_tab_foreground_state() {
        let mut reported = false;
        // A new child enables 1004 while its window is already focused.
        assert_eq!(
            focus_report_transition(&mut reported, true, true),
            Some(true)
        );
        // Repeated output or a duplicate event cannot produce another report.
        assert_eq!(focus_report_transition(&mut reported, true, true), None);
        // Moving to another tab withdraws focus once.
        assert_eq!(
            focus_report_transition(&mut reported, false, true),
            Some(false)
        );
        assert_eq!(focus_report_transition(&mut reported, false, true), None);
        // An unfocused window cannot send focus-in merely because a tab is active.
        assert_eq!(focus_report_transition(&mut reported, false, true), None);
        // Regaining focus reports once.
        assert_eq!(
            focus_report_transition(&mut reported, true, true),
            Some(true)
        );
        assert_eq!(focus_report_transition(&mut reported, true, true), None);
        // Disabling the mode retires state without inventing focus-out.
        assert_eq!(focus_report_transition(&mut reported, true, false), None);
        assert!(!reported);
        // Re-enabling while focused warrants a fresh focus-in.
        assert_eq!(
            focus_report_transition(&mut reported, true, true),
            Some(true)
        );
        assert_eq!(focus_report_transition(&mut reported, false, false), None);
        assert!(!reported);
        // Enabling in a background tab stays silent until it becomes active.
        assert_eq!(focus_report_transition(&mut reported, false, true), None);
        assert!(!reported);
    }

    #[test]
    fn tab_labels_shorten_executable_paths_but_keep_explicit_titles() {
        assert_eq!(
            friendly_tab_label(
                r"C:\Program Files\WindowsApps\Microsoft.PowerShell_7.7.1.0_x64__8wekyb3d8bbwe\pwsh.exe"
            ),
            "pwsh"
        );
        assert_eq!(friendly_tab_label("TAB2_SMOKE_MARK"), "TAB2_SMOKE_MARK");
        assert_eq!(friendly_tab_label("构建日志 — 项目"), "构建日志 — 项目");
        assert_eq!(friendly_tab_label(r"D:\tools\my.shell.cmd"), "my.shell");
    }

    #[test]
    fn named_keys_keep_unmodified_cursor_protocol_and_shift_tab() {
        let key = |named| Key::Named(named);
        assert_eq!(
            named_key_sequence(&key(NamedKey::ArrowUp), false, false, false, false).as_deref(),
            Some("\x1b[A")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::ArrowUp), true, false, false, false).as_deref(),
            Some("\x1bOA")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::End), true, false, false, false).as_deref(),
            Some("\x1bOF")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F1), false, false, false, false).as_deref(),
            Some("\x1bOP")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F5), false, false, false, false).as_deref(),
            Some("\x1b[15~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Tab), false, true, false, false).as_deref(),
            Some("\x1b[Z")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Backspace), false, false, true, false).as_deref(),
            Some("\x1b\x7f")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Space), false, false, false, true).as_deref(),
            Some("\0")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Enter), false, false, false, false).as_deref(),
            Some("\r")
        );
    }

    #[test]
    fn viewport_shortcuts_are_scoped_to_shifted_navigation_keys() {
        let key = |named| Key::Named(named);
        assert_eq!(
            viewport_key_action(&key(NamedKey::ArrowUp), true, true, false),
            Some(ViewportKeyAction::LineUp)
        );
        assert_eq!(
            viewport_key_action(&key(NamedKey::ArrowDown), true, true, false),
            Some(ViewportKeyAction::LineDown)
        );
        for (named, expected) in [
            (NamedKey::PageUp, ViewportKeyAction::PageUp),
            (NamedKey::PageDown, ViewportKeyAction::PageDown),
            (NamedKey::Home, ViewportKeyAction::Top),
            (NamedKey::End, ViewportKeyAction::Bottom),
        ] {
            assert_eq!(
                viewport_key_action(&key(named), true, true, false),
                Some(expected)
            );
        }
        // The xterm-style page aliases need Shift but not Ctrl.
        assert_eq!(
            viewport_key_action(&key(NamedKey::PageUp), false, true, false),
            Some(ViewportKeyAction::PageUp)
        );
        assert_eq!(
            viewport_key_action(&key(NamedKey::PageDown), false, true, false),
            Some(ViewportKeyAction::PageDown)
        );
        // Unmodified paging, line arrows without Ctrl, AltGr and other
        // shortcuts still belong to the terminal or window routing.
        for (named, ctrl, shift, alt) in [
            (NamedKey::PageUp, false, false, false),
            (NamedKey::ArrowUp, false, true, false),
            (NamedKey::ArrowDown, false, true, false),
            (NamedKey::Home, false, true, false),
            (NamedKey::End, false, true, false),
            (NamedKey::Home, true, false, false),
            (NamedKey::End, true, false, false),
            (NamedKey::PageUp, true, true, true),
            (NamedKey::PageDown, false, true, true),
            (NamedKey::ArrowLeft, true, true, false),
            (NamedKey::ArrowRight, true, true, false),
            (NamedKey::F1, true, true, false),
        ] {
            assert_eq!(viewport_key_action(&key(named), ctrl, shift, alt), None);
        }
        assert_eq!(
            viewport_key_action(&Key::Character("A".into()), true, true, false),
            None
        );

        let k = PhysicalKey::Code(KeyCode::KeyK);
        assert!(clear_scrollback_shortcut(&k, true, true, false));
        for (ctrl, shift, alt) in [
            (true, false, false),
            (false, true, false),
            (false, false, false),
            (true, true, true),
            (true, false, true),
        ] {
            assert!(!clear_scrollback_shortcut(&k, ctrl, shift, alt));
        }
        assert!(!clear_scrollback_shortcut(
            &PhysicalKey::Code(KeyCode::KeyL),
            true,
            true,
            false
        ));
    }

    #[test]
    fn font_zoom_shortcuts_distinguish_unshifted_reduce_reset_and_altgr() {
        let key = |code| PhysicalKey::Code(code);
        for (code, shift) in [
            (KeyCode::Equal, false),
            (KeyCode::Equal, true),
            (KeyCode::NumpadAdd, false),
            (KeyCode::NumpadAdd, true),
        ] {
            assert_eq!(
                font_zoom_action(&key(code), true, shift, false),
                Some(FontZoom::Increase)
            );
        }
        for code in [KeyCode::Minus, KeyCode::NumpadSubtract] {
            assert_eq!(
                font_zoom_action(&key(code), true, false, false),
                Some(FontZoom::Decrease)
            );
            assert_eq!(font_zoom_action(&key(code), true, true, false), None);
        }
        for code in [KeyCode::Digit0, KeyCode::Numpad0] {
            assert_eq!(
                font_zoom_action(&key(code), true, false, false),
                Some(FontZoom::Reset)
            );
            assert_eq!(font_zoom_action(&key(code), true, true, false), None);
        }
        // Unmodified keys stay terminal input. AltGr is represented by
        // Ctrl+Alt and must not trigger a zoom on common layouts.
        for code in [
            KeyCode::Equal,
            KeyCode::NumpadAdd,
            KeyCode::Minus,
            KeyCode::NumpadSubtract,
            KeyCode::Digit0,
            KeyCode::Numpad0,
        ] {
            assert_eq!(font_zoom_action(&key(code), false, false, false), None);
            assert_eq!(font_zoom_action(&key(code), true, false, true), None);
            assert_eq!(font_zoom_action(&key(code), false, false, true), None);
        }
        assert_eq!(
            font_zoom_action(&key(KeyCode::KeyL), true, false, false),
            None
        );
    }

    #[test]
    fn modified_cursor_and_function_keys_use_xterm_modifier_parameters() {
        let key = |named| Key::Named(named);
        for app_cursor in [false, true] {
            assert_eq!(
                named_key_sequence(&key(NamedKey::ArrowRight), app_cursor, false, false, true)
                    .as_deref(),
                Some("\x1b[1;5C")
            );
            assert_eq!(
                named_key_sequence(&key(NamedKey::ArrowLeft), app_cursor, false, false, true)
                    .as_deref(),
                Some("\x1b[1;5D")
            );
            assert_eq!(
                named_key_sequence(&key(NamedKey::ArrowUp), app_cursor, true, false, false)
                    .as_deref(),
                Some("\x1b[1;2A")
            );
            assert_eq!(
                named_key_sequence(&key(NamedKey::ArrowDown), app_cursor, false, true, false)
                    .as_deref(),
                Some("\x1b[1;3B")
            );
        }
        assert_eq!(
            named_key_sequence(&key(NamedKey::Home), true, false, false, true).as_deref(),
            Some("\x1b[1;5H")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::End), false, true, false, true).as_deref(),
            Some("\x1b[1;6F")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Delete), false, false, false, true).as_deref(),
            Some("\x1b[3;5~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::Insert), false, true, false, false).as_deref(),
            Some("\x1b[2;2~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::PageUp), false, false, false, true).as_deref(),
            Some("\x1b[5;5~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::PageDown), false, false, true, false).as_deref(),
            Some("\x1b[6;3~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F1), true, true, false, false).as_deref(),
            Some("\x1b[1;2P")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F4), false, false, true, true).as_deref(),
            Some("\x1b[1;7S")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F5), true, false, false, true).as_deref(),
            Some("\x1b[15;5~")
        );
        assert_eq!(
            named_key_sequence(&key(NamedKey::F12), false, false, false, true).as_deref(),
            Some("\x1b[24;5~")
        );
    }

    #[test]
    fn altgr_space_and_character_keys_stay_on_the_text_path() {
        let space = Key::Named(NamedKey::Space);
        assert_eq!(named_key_sequence(&space, false, false, true, true), None);
        assert_eq!(
            named_key_sequence(&space, false, false, false, false).as_deref(),
            Some(" ")
        );
        assert_eq!(
            named_key_sequence(&Key::Character("@".into()), false, false, true, true),
            None
        );
        // Window-level tab shortcuts consume Ctrl(+Shift)+Tab first.
        assert_eq!(
            named_key_sequence(&Key::Named(NamedKey::Tab), false, true, false, true),
            None
        );
    }
}
