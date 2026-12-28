//! Terminal emulation boundary for RustShell.
//!
//! The rest of RustShell consumes owned grid snapshots and never depends on a
//! particular VT engine. M0 uses `alacritty_terminal` as the first adapter.

use std::sync::mpsc::{self, Receiver, Sender};
use std::{error::Error, fmt};

use alacritty_terminal::event::{Event as EngineEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::search::{RegexIter, RegexSearch};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Color, CursorShape as EngineCursorShape, NamedColor, Processor, Rgb,
};

/// A plain RGB color. Values are sRGB encoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn from_hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xff) as u8,
            g: ((value >> 8) & 0xff) as u8,
            b: (value & 0xff) as u8,
        }
    }

    fn from_engine(rgb: Rgb) -> Self {
        Self::new(rgb.r, rgb.g, rgb.b)
    }

    fn scale(self, factor: f32) -> Self {
        let channel = |value: u8| (value as f32 * factor).round().clamp(0.0, 255.0) as u8;
        Self::new(channel(self.r), channel(self.g), channel(self.b))
    }
}

/// Colors used to resolve SGR attributes. ANSI slots stay semantic; the chrome
/// around them follows the monochrome RustShell design language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalTheme {
    pub foreground: RgbColor,
    pub background: RgbColor,
    pub cursor: RgbColor,
    pub selection: RgbColor,
    pub palette: [RgbColor; 16],
}

impl Default for TerminalTheme {
    fn default() -> Self {
        Self {
            foreground: RgbColor::from_hex(0xf0f0fa),
            background: RgbColor::from_hex(0x000000),
            cursor: RgbColor::from_hex(0xf0f0fa),
            selection: RgbColor::from_hex(0x34343c),
            palette: [
                RgbColor::from_hex(0x17171b),
                RgbColor::from_hex(0xe06c75),
                RgbColor::from_hex(0x98c379),
                RgbColor::from_hex(0xe5c07b),
                RgbColor::from_hex(0x61afef),
                RgbColor::from_hex(0xc678dd),
                RgbColor::from_hex(0x56b6c2),
                RgbColor::from_hex(0xd7dae0),
                RgbColor::from_hex(0x5c6370),
                RgbColor::from_hex(0xff7b86),
                RgbColor::from_hex(0xb4dc8b),
                RgbColor::from_hex(0xf5d38f),
                RgbColor::from_hex(0x82c4ff),
                RgbColor::from_hex(0xdc96f0),
                RgbColor::from_hex(0x7dd6e0),
                RgbColor::from_hex(0xffffff),
            ],
        }
    }
}

/// Deferred side effects emitted by the VT engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    Title(String),
    ResetTitle,
    ClipboardStore(String),
    WriteToPty(Vec<u8>),
    Bell,
    Wakeup,
    Exit,
}

#[derive(Clone)]
struct EventSink(Sender<TerminalEvent>);

impl EventListener for EventSink {
    fn send_event(&self, event: EngineEvent) {
        let event = match event {
            EngineEvent::Title(title) => TerminalEvent::Title(title),
            EngineEvent::ResetTitle => TerminalEvent::ResetTitle,
            EngineEvent::ClipboardStore(_, text) => TerminalEvent::ClipboardStore(text),
            EngineEvent::PtyWrite(text) => TerminalEvent::WriteToPty(text.into_bytes()),
            EngineEvent::Bell => TerminalEvent::Bell,
            EngineEvent::Wakeup => TerminalEvent::Wakeup,
            EngineEvent::Exit => TerminalEvent::Exit,
            _ => return,
        };
        let _ = self.0.send(event);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScreenSize {
    columns: usize,
    screen_lines: usize,
}

impl Dimensions for ScreenSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnderlineStyle {
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// Text attributes carried into the renderer. Geometry stays in the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellAttributes {
    pub bold: bool,
    pub italic: bool,
    pub dim: bool,
    pub hidden: bool,
    pub underline: UnderlineStyle,
    pub strikethrough: bool,
    pub wide: bool,
    pub wide_spacer: bool,
}

impl Default for CellAttributes {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            dim: false,
            hidden: false,
            underline: UnderlineStyle::None,
            strikethrough: false,
            wide: false,
            wide_spacer: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellView {
    /// Grapheme cluster for this cell. Combining marks are already attached.
    pub text: String,
    pub fg: RgbColor,
    pub bg: RgbColor,
    pub attrs: CellAttributes,
    pub selected: bool,
    /// Search decorations are applied to the owned snapshot, never to grid state.
    pub search: Option<SearchHighlight>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchHighlight {
    Match,
    Current,
}

/// Inclusive grid coordinates of one literal search hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub start_line: i32,
    pub start_column: usize,
    pub end_line: i32,
    pub end_column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchError {
    message: String,
}

impl fmt::Display for SearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for SearchError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorView {
    /// Viewport-relative column and row.
    pub column: usize,
    pub row: usize,
    pub shape: CursorShape,
}

/// Owned, renderer-ready view of exactly one visible terminal grid.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameSnapshot {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<CellView>,
    pub cursor: Option<CursorView>,
    pub display_offset: usize,
    pub alternate_screen: bool,
    pub mouse_mode: bool,
}

impl FrameSnapshot {
    /// Mark every visible cell covered by a search result. The current hit wins
    /// over ordinary hits when adjacent results overlap the same cell.
    pub fn highlight_search_matches(&mut self, matches: &[SearchMatch], current: Option<usize>) {
        let columns = self.columns;
        let rows = self.rows;
        if columns == 0 || rows == 0 {
            return;
        }
        let viewport_top = -(self.display_offset as i32);
        let viewport_bottom = viewport_top + rows as i32 - 1;

        for (index, matched) in matches.iter().enumerate() {
            let kind = if current == Some(index) {
                SearchHighlight::Current
            } else {
                SearchHighlight::Match
            };
            let first_line = matched.start_line.max(viewport_top);
            let last_line = matched.end_line.min(viewport_bottom);
            if first_line > last_line {
                continue;
            }
            for line in first_line..=last_line {
                let row = (line - viewport_top) as usize;
                if row >= rows {
                    continue;
                }
                let first_column = if line == matched.start_line {
                    matched.start_column.min(columns - 1)
                } else {
                    0
                };
                let last_column = if line == matched.end_line {
                    matched.end_column.min(columns - 1)
                } else {
                    columns - 1
                };
                if first_column > last_column {
                    continue;
                }
                for column in first_column..=last_column {
                    let cell_index = row * columns + column;
                    let wide = self.cells[cell_index].attrs.wide;
                    mark_search(&mut self.cells[cell_index], kind);
                    // A wide glyph has a spacer to its right. Cover both cells
                    // so a hit never leaves a one-column hole in its highlight.
                    if wide && column + 1 < columns {
                        mark_search(&mut self.cells[cell_index + 1], kind);
                    }
                }
            }
        }
    }
}

fn mark_search(cell: &mut CellView, kind: SearchHighlight) {
    match kind {
        SearchHighlight::Current => cell.search = Some(kind),
        SearchHighlight::Match if cell.search != Some(SearchHighlight::Current) => {
            cell.search = Some(kind);
        }
        SearchHighlight::Match => {}
    }
}

fn button_code(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    Simple,
    Word,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEvent {
    Down(MouseButton),
    Up(MouseButton),
    Drag(MouseButton),
    Motion,
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseModifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

const MAX_OSC_BYTES: usize = 131_072;

#[derive(Clone, Copy, Default)]
enum DirectoryScanState {
    #[default]
    Ground,
    Escape,
    Osc,
    OscEscape,
}

/// Extract working-directory announcements while the same bytes continue to
/// the VT engine. The state survives arbitrary PTY reading chunk boundaries.
#[derive(Default)]
struct DirectoryScanner {
    state: DirectoryScanState,
    payload: Vec<u8>,
    overflow: bool,
}

impl DirectoryScanner {
    fn feed(&mut self, bytes: &[u8], directory: &mut Option<String>) {
        for &byte in bytes {
            self.state = match self.state {
                DirectoryScanState::Ground => {
                    if byte == 0x1b {
                        DirectoryScanState::Escape
                    } else {
                        DirectoryScanState::Ground
                    }
                }
                DirectoryScanState::Escape => {
                    if byte == b']' {
                        self.payload.clear();
                        self.overflow = false;
                        DirectoryScanState::Osc
                    } else if byte == 0x1b {
                        DirectoryScanState::Escape
                    } else {
                        DirectoryScanState::Ground
                    }
                }
                DirectoryScanState::Osc => {
                    if byte == 0x07 {
                        self.finish(directory);
                        DirectoryScanState::Ground
                    } else if byte == 0x1b {
                        DirectoryScanState::OscEscape
                    } else {
                        if !self.overflow {
                            if self.payload.len() >= MAX_OSC_BYTES {
                                self.overflow = true;
                            } else {
                                self.payload.push(byte);
                            }
                        }
                        DirectoryScanState::Osc
                    }
                }
                DirectoryScanState::OscEscape => {
                    if byte == b'\\' {
                        self.finish(directory);
                        DirectoryScanState::Ground
                    } else {
                        // ESC inside an OSC abandons it. Preserve a new ESC as
                        // the start of the next control sequence.
                        self.payload.clear();
                        self.overflow = false;
                        if byte == 0x1b {
                            DirectoryScanState::Escape
                        } else {
                            DirectoryScanState::Ground
                        }
                    }
                }
            };
        }
    }

    fn finish(&mut self, directory: &mut Option<String>) {
        if !self.overflow {
            if let Some(path) = parse_working_directory_osc(&self.payload) {
                *directory = Some(path);
            }
        }
        self.payload.clear();
        self.overflow = false;
    }
}

fn parse_working_directory_osc(payload: &[u8]) -> Option<String> {
    if let Some(uri) = payload.strip_prefix(b"7;") {
        parse_file_uri(uri)
    } else if let Some(path) = payload.strip_prefix(b"9;9;") {
        percent_decode(path).and_then(|path| normalize_directory_path(&path))
    } else {
        None
    }
}

fn parse_file_uri(uri: &[u8]) -> Option<String> {
    let uri = percent_decode(uri)?;
    if uri.len() <= 7 || !uri[..7].eq_ignore_ascii_case("file://") {
        return None;
    }
    let remainder = &uri[7..];
    let path_start = remainder.find('/')?;
    let authority = &remainder[..path_start];
    if !authority.is_empty()
        && !authority.eq_ignore_ascii_case("localhost")
        && std::env::var("COMPUTERNAME")
            .ok()
            .filter(|host| authority.trim_end_matches('.').eq_ignore_ascii_case(host))
            .is_none()
        && std::env::var("HOSTNAME")
            .ok()
            .filter(|host| authority.trim_end_matches('.').eq_ignore_ascii_case(host))
            .is_none()
    {
        return None;
    }
    normalize_directory_path(&remainder[path_start..])
}

fn percent_decode(bytes: &[u8]) -> Option<String> {
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(decoded).ok()
}

fn normalize_directory_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    if !cfg!(windows) {
        if !path.starts_with('/') {
            return None;
        }
        let trimmed = path.trim_start_matches('/');
        return Some(format!("/{trimmed}"));
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let windows = path.replace('/', "\\");
        return Some(if windows.len() == 2 {
            format!("{windows}\\")
        } else {
            windows
        });
    }
    if !path.starts_with('/') && !path.starts_with('\\') {
        return None;
    }
    let slashes = path.replace('/', "\\");
    if let Some(unc) = slashes.strip_prefix("\\\\") {
        let unc = unc.trim_start_matches('\\');
        if unc.is_empty() {
            return None;
        }
        return Some(format!("\\\\{}", unc.replace('/', "\\")));
    }
    // An extra slash can come from a percent-encoded absolute POSIX path or
    // from the URI delimiter before an encoded Windows drive letter.
    let windows = slashes.trim_start_matches('\\');
    let bytes = windows.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        if windows.len() == 2 {
            return Some(format!("{windows}\\"));
        }
        return Some(windows.to_owned());
    }
    None
}

/// The engine adapter. Bytes enter in PTY order; snapshots leave as plain data.
pub struct Terminal {
    term: Term<EventSink>,
    parser: Processor,
    working_directory: Option<String>,
    directory_scanner: DirectoryScanner,
    events: Receiver<TerminalEvent>,
    config: Config,
    columns: usize,
    rows: usize,
    theme: TerminalTheme,
}

impl Terminal {
    pub fn new(columns: usize, rows: usize, scrollback_lines: usize, theme: TerminalTheme) -> Self {
        let columns = columns.max(2);
        let rows = rows.max(1);
        let (events_tx, events) = mpsc::channel();
        let config = Config {
            scrolling_history: scrollback_lines,
            ..Config::default()
        };
        let term = Term::new(
            config.clone(),
            &ScreenSize {
                columns,
                screen_lines: rows,
            },
            EventSink(events_tx),
        );
        Self {
            term,
            parser: Processor::new(),
            working_directory: None,
            directory_scanner: DirectoryScanner::default(),
            events,
            config,
            columns,
            rows,
            theme,
        }
    }

    /// Change the retained-history cap without restarting the terminal.
    ///
    /// Lowering it immediately discards the oldest history and clamps the
    /// viewport. Raising it leaves retained lines in place and permits new
    /// lines to roll into the added capacity. The alternate screen keeps its
    /// own history policy; while it is active the normal grid's limit is
    /// updated for the return. A changed limit clears a selection because its
    /// absolute row anchors may no longer exist. Returns whether it changed.
    pub fn set_scrollback(&mut self, lines: usize) -> bool {
        if self.config.scrolling_history == lines {
            return false;
        }
        self.config.scrolling_history = lines;
        self.term.selection = None;
        self.term.set_options(self.config.clone());
        true
    }

    /// Discard the normal screen's retained history without clearing its
    /// visible cells, changing the configured limit, or touching the PTY.
    ///
    /// The viewport returns to the live bottom and any selection is dropped
    /// because its row anchors may refer to discarded history. On an active
    /// alternate grid this is a no-op: the normal screen and its history stay
    /// intact for when the application leaves alternate mode.
    pub fn clear_scrollback(&mut self) -> bool {
        if self.alternate_screen() {
            return false;
        }
        let changed =
            self.history_size() > 0 || self.display_offset() > 0 || self.term.selection.is_some();
        if changed {
            self.term.grid_mut().clear_history();
            self.term.selection = None;
        }
        changed
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.directory_scanner
            .feed(bytes, &mut self.working_directory);
    }

    /// Parse bytes in chunks. Splitting at any byte boundary must produce the
    /// same grid as feeding the concatenated stream.
    pub fn feed_chunks<'a>(&mut self, chunks: impl IntoIterator<Item = &'a [u8]>) {
        for chunk in chunks {
            self.feed(chunk);
        }
    }

    /// The directory last announced by the shell inside this pane using the
    /// `OSC 7;file://…` (BEL or ST terminated) or Windows Terminal
    /// `OSC 9;9;<path>` convention. This is stream metadata, never read from
    /// another process's memory.
    pub fn working_directory(&self) -> Option<&str> {
        self.working_directory.as_deref()
    }

    pub fn resize(&mut self, columns: usize, rows: usize) {
        let columns = columns.max(2);
        let rows = rows.max(1);
        if columns == self.columns && rows == self.rows {
            return;
        }
        self.term.resize(ScreenSize {
            columns,
            screen_lines: rows,
        });
        self.columns = columns;
        self.rows = rows;
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn set_theme(&mut self, theme: TerminalTheme) {
        self.theme = theme;
    }

    pub fn theme(&self) -> &TerminalTheme {
        &self.theme
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn application_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    pub fn mouse_reporting(&self) -> bool {
        self.term.mode().intersects(TermMode::MOUSE_MODE)
    }

    pub fn sgr_mouse(&self) -> bool {
        self.term.mode().contains(TermMode::SGR_MOUSE)
    }

    pub fn alternate_scroll(&self) -> bool {
        self.term.mode().contains(TermMode::ALTERNATE_SCROLL)
    }

    /// Whether the application asked the terminal to report focus changes
    /// (xterm private mode 1004). Reporting is opt-in and independent of the
    /// alternate screen and mouse modes.
    pub fn focus_reporting(&self) -> bool {
        self.term.mode().contains(TermMode::FOCUS_IN_OUT)
    }

    /// Encode an application focus change for an xterm-compatible program.
    /// Input is reported only while mode 1004 is active; no cursor coordinates
    /// or keyboard data are involved.
    pub fn report_focus_event(&self, focused: bool) -> Option<&'static [u8]> {
        if !self.focus_reporting() {
            return None;
        }
        Some(if focused { b"\x1b[I" } else { b"\x1b[O" })
    }

    /// Encode one pointer event for the mouse protocol the application enabled.
    ///
    /// `column` and `row` are zero-based cells in the visible viewport. Modes
    /// follow xterm: 9/1000 report presses and releases, 1002 adds drags while
    /// a button is held, and 1003 adds button-free motion. The decoder mirrors
    /// this contract with SGR (1006) and legacy/X10 or UTF-8 (1005) encodings.
    pub fn report_mouse_input(
        &self,
        event: MouseEvent,
        column: usize,
        row: usize,
        modifiers: MouseModifiers,
    ) -> Option<Vec<u8>> {
        let mode = *self.term.mode();
        if !mode.intersects(TermMode::MOUSE_MODE) {
            return None;
        }

        let mut code = match event {
            MouseEvent::Down(button) | MouseEvent::Up(button) => button_code(button),
            MouseEvent::Drag(button) => {
                if !mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                    return None;
                }
                button_code(button) + 32
            }
            MouseEvent::Motion => {
                if !mode.contains(TermMode::MOUSE_MOTION) {
                    return None;
                }
                3 + 32
            }
            MouseEvent::ScrollUp => 64,
            MouseEvent::ScrollDown => 65,
            MouseEvent::ScrollLeft => 66,
            MouseEvent::ScrollRight => 67,
        };
        code += u32::from(modifiers.shift) * 4
            + u32::from(modifiers.alt) * 8
            + u32::from(modifiers.ctrl) * 16;

        let release = matches!(event, MouseEvent::Up(_));
        if mode.contains(TermMode::SGR_MOUSE) {
            let final_byte = if release { 'm' } else { 'M' };
            return Some(
                format!("\x1b[<{code};{};{}{}", column + 1, row + 1, final_byte).into_bytes(),
            );
        }

        // X10 cannot address a cell beyond the last byte. Xterm's UTF-8
        // extension (1005) carries each coordinate as its own code point.
        if !mode.contains(TermMode::UTF8_MOUSE) && (column > 222 || row > 222) {
            return None;
        }
        let legacy_code = if release { code & !3 | 3 } else { code };
        let mut report = Vec::with_capacity(12);
        report.extend_from_slice(b"\x1b[M");
        report.push((legacy_code + 32) as u8);
        if mode.contains(TermMode::UTF8_MOUSE) {
            let x = char::from_u32(column as u32 + 33)?;
            let y = char::from_u32(row as u32 + 33)?;
            let mut encoded_x = [0u8; 4];
            let mut encoded_y = [0u8; 4];
            report.extend_from_slice(x.encode_utf8(&mut encoded_x).as_bytes());
            report.extend_from_slice(y.encode_utf8(&mut encoded_y).as_bytes());
        } else {
            report.push((column + 33) as u8);
            report.push((row + 33) as u8);
        }
        Some(report)
    }

    /// Positive values move the viewport toward older scrollback.
    pub fn scroll_display(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_page(&mut self, pages: i32) {
        for _ in 0..pages.unsigned_abs() {
            self.term.scroll_display(if pages > 0 {
                Scroll::PageUp
            } else {
                Scroll::PageDown
            });
        }
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Jump to the oldest retained line in the normal screen's scrollback.
    pub fn scroll_to_top(&mut self) {
        self.term.scroll_display(Scroll::Top);
    }

    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    pub fn history_size(&self) -> usize {
        self.term.grid().history_size()
    }

    /// Find every occurrence of `query` as a literal string, including wrapped
    /// lines and scrollback. Matching follows the engine's smart-case rule:
    /// all-lowercase queries are case-insensitive; any uppercase makes it exact.
    pub fn search_literal(&self, query: &str) -> Result<Vec<SearchMatch>, SearchError> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = escape_regex_literal(query);
        let mut regex = RegexSearch::new(&pattern).map_err(|error| SearchError {
            message: error.to_string(),
        })?;
        let start = Point::new(self.term.topmost_line(), Column(0));
        let end = Point::new(self.term.bottommost_line(), self.term.last_column());
        Ok(
            RegexIter::new(start, end, Direction::Right, &self.term, &mut regex)
                .map(|range| {
                    let start = *range.start();
                    let end = *range.end();
                    SearchMatch {
                        start_line: start.line.0,
                        start_column: start.column.0,
                        end_line: end.line.0,
                        end_column: end.column.0,
                    }
                })
                .collect(),
        )
    }

    /// Center a hit vertically and clamp the viewport to available history.
    pub fn reveal_search_match(&mut self, matched: &SearchMatch) {
        let desired_offset = self.rows as i32 / 2 - matched.start_line;
        let new_offset = desired_offset.clamp(0, self.history_size() as i32);
        let delta = new_offset - self.display_offset() as i32;
        if delta != 0 {
            self.term.scroll_display(Scroll::Delta(delta));
        }
    }

    pub fn drain_events(&self) -> Vec<TerminalEvent> {
        self.events.try_iter().collect()
    }

    pub fn start_selection(&mut self, column: usize, row: usize, kind: SelectionKind) {
        let point = self.viewport_point(column, row);
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
        };
        self.term.selection = Some(Selection::new(ty, point, Side::Left));
    }

    pub fn update_selection(&mut self, column: usize, row: usize) {
        let point = self.viewport_point(column, row);
        if let Some(selection) = self.term.selection.as_mut() {
            selection.update(point, Side::Right);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn has_selection(&self) -> bool {
        self.term
            .selection_to_string()
            .is_some_and(|text| !text.is_empty())
    }

    pub fn selection_text(&self) -> Option<String> {
        self.term.selection_to_string()
    }

    fn viewport_point(&self, column: usize, row: usize) -> Point {
        let column = column.min(self.columns.saturating_sub(1));
        let row = row.min(self.rows.saturating_sub(1));
        let line = row as i32 - self.term.grid().display_offset() as i32;
        Point::new(Line(line), Column(column))
    }

    pub fn snapshot(&self) -> FrameSnapshot {
        let content = self.term.renderable_content();
        let blank = CellView {
            text: String::from(" "),
            fg: self.theme.foreground,
            bg: self.theme.background,
            attrs: CellAttributes::default(),
            selected: false,
            search: None,
        };
        let mut cells = vec![blank; self.columns * self.rows];

        for indexed in content.display_iter {
            let row = indexed.point.line.0 + content.display_offset as i32;
            let column = indexed.point.column.0;
            if row < 0 || row as usize >= self.rows || column >= self.columns {
                continue;
            }
            let cell = indexed.cell;
            let selected = content
                .selection
                .as_ref()
                .is_some_and(|range| range.contains(indexed.point));
            cells[row as usize * self.columns + column] =
                self.view_cell(cell, content.colors, selected);
        }

        let cursor_row = content.cursor.point.line.0 + content.display_offset as i32;
        let cursor_column = content.cursor.point.column.0;
        let cursor_shape = match content.cursor.shape {
            EngineCursorShape::Block => CursorShape::Block,
            EngineCursorShape::Underline => CursorShape::Underline,
            EngineCursorShape::Beam => CursorShape::Beam,
            EngineCursorShape::HollowBlock => CursorShape::HollowBlock,
            EngineCursorShape::Hidden => CursorShape::Hidden,
        };
        let cursor = (cursor_shape != CursorShape::Hidden
            && cursor_row >= 0
            && (cursor_row as usize) < self.rows
            && cursor_column < self.columns)
            .then_some(CursorView {
                column: cursor_column,
                row: cursor_row as usize,
                shape: cursor_shape,
            });

        FrameSnapshot {
            columns: self.columns,
            rows: self.rows,
            cells,
            cursor,
            display_offset: content.display_offset,
            alternate_screen: content.mode.contains(TermMode::ALT_SCREEN),
            mouse_mode: content.mode.intersects(TermMode::MOUSE_MODE),
        }
    }

    fn view_cell(&self, cell: &Cell, overrides: &Colors, selected: bool) -> CellView {
        let flags = cell.flags;
        let attrs = CellAttributes {
            bold: flags.contains(Flags::BOLD),
            italic: flags.contains(Flags::ITALIC),
            dim: flags.contains(Flags::DIM),
            hidden: flags.contains(Flags::HIDDEN),
            underline: if flags.contains(Flags::UNDERLINE) {
                UnderlineStyle::Single
            } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
                UnderlineStyle::Double
            } else if flags.contains(Flags::UNDERCURL) {
                UnderlineStyle::Curly
            } else if flags.contains(Flags::DOTTED_UNDERLINE) {
                UnderlineStyle::Dotted
            } else if flags.contains(Flags::DASHED_UNDERLINE) {
                UnderlineStyle::Dashed
            } else {
                UnderlineStyle::None
            },
            strikethrough: flags.contains(Flags::STRIKEOUT),
            wide: flags.contains(Flags::WIDE_CHAR),
            wide_spacer: flags.contains(Flags::WIDE_CHAR_SPACER)
                || flags.contains(Flags::LEADING_WIDE_CHAR_SPACER),
        };

        let bold_named = attrs.bold
            && matches!(
                cell.fg,
                Color::Named(
                    NamedColor::Black
                        | NamedColor::Red
                        | NamedColor::Green
                        | NamedColor::Yellow
                        | NamedColor::Blue
                        | NamedColor::Magenta
                        | NamedColor::Cyan
                        | NamedColor::White
                )
            );
        let mut fg = self.resolve_color(cell.fg, overrides, true);
        if bold_named {
            fg = self.theme.palette[(named_index(cell.fg) + 8).min(15)];
        }
        let mut bg = self.resolve_color(cell.bg, overrides, false);
        if attrs.dim {
            fg = fg.scale(2.0 / 3.0);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }

        let mut text = String::new();
        if !attrs.wide_spacer {
            text.push(cell.c);
            if let Some(extra) = cell.zerowidth() {
                text.extend(extra.iter());
            }
        }

        CellView {
            text,
            fg,
            bg,
            attrs,
            selected,
            search: None,
        }
    }

    fn resolve_color(&self, color: Color, overrides: &Colors, foreground: bool) -> RgbColor {
        if let Color::Named(named) = color {
            if let Some(rgb) = overrides[named] {
                return RgbColor::from_engine(rgb);
            }
        }
        match color {
            Color::Spec(rgb) => RgbColor::from_engine(rgb),
            Color::Named(named) => match named {
                NamedColor::Foreground | NamedColor::BrightForeground => self.theme.foreground,
                NamedColor::Background => self.theme.background,
                NamedColor::Cursor => self.theme.cursor,
                NamedColor::Black
                | NamedColor::Red
                | NamedColor::Green
                | NamedColor::Yellow
                | NamedColor::Blue
                | NamedColor::Magenta
                | NamedColor::Cyan
                | NamedColor::White => self.theme.palette[named_index(color)],
                NamedColor::BrightBlack
                | NamedColor::BrightRed
                | NamedColor::BrightGreen
                | NamedColor::BrightYellow
                | NamedColor::BrightBlue
                | NamedColor::BrightMagenta
                | NamedColor::BrightCyan
                | NamedColor::BrightWhite => self.theme.palette[named_index(color)],
                NamedColor::DimBlack
                | NamedColor::DimRed
                | NamedColor::DimGreen
                | NamedColor::DimYellow
                | NamedColor::DimBlue
                | NamedColor::DimMagenta
                | NamedColor::DimCyan
                | NamedColor::DimWhite => {
                    self.theme.palette[named_index(color) - 259].scale(2.0 / 3.0)
                }
                NamedColor::DimForeground => {
                    if foreground {
                        self.theme.foreground.scale(2.0 / 3.0)
                    } else {
                        self.theme.background.scale(2.0 / 3.0)
                    }
                }
            },
            Color::Indexed(index) => self.indexed_color(index),
        }
    }

    fn indexed_color(&self, index: u8) -> RgbColor {
        if index < 16 {
            return self.theme.palette[index as usize];
        }
        if index < 232 {
            let index = index - 16;
            let level = |value: u8| if value == 0 { 0 } else { 55 + value * 40 };
            RgbColor::new(level(index / 36), level((index / 6) % 6), level(index % 6))
        } else {
            let gray = 8 + (index - 232) * 10;
            RgbColor::new(gray, gray, gray)
        }
    }
}

fn named_index(color: Color) -> usize {
    match color {
        Color::Named(named) => named as usize,
        _ => 0,
    }
}

fn escape_regex_literal(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len() + 8);
    for character in query.chars() {
        if matches!(
            character,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(snapshot: &FrameSnapshot) -> Vec<String> {
        snapshot
            .cells
            .chunks(snapshot.columns)
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        if cell.attrs.wide_spacer {
                            ""
                        } else {
                            cell.text.as_str()
                        }
                    })
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn plain_ascii_and_cursor() {
        let mut terminal = Terminal::new(20, 3, 100, TerminalTheme::default());
        terminal.feed(b"hello\r\nworld");
        let snapshot = terminal.snapshot();
        assert_eq!(&text_of(&snapshot)[..2], ["hello", "world"]);
        let cursor = snapshot.cursor.unwrap();
        assert_eq!((cursor.column, cursor.row), (5, 1));
    }

    #[test]
    fn cjk_wide_cells_and_combining_mark() {
        let mut terminal = Terminal::new(16, 2, 100, TerminalTheme::default());
        terminal.feed("Rust终端 e\u{301}\r\n".as_bytes());
        let snapshot = terminal.snapshot();
        assert_eq!(snapshot.cells[0].text, "R");
        assert_eq!(snapshot.cells[4].text, "终");
        assert!(snapshot.cells[4].attrs.wide);
        assert!(snapshot.cells[5].attrs.wide_spacer);
        assert_eq!(snapshot.cells[6].text, "端");
        // e + combining acute occupies one cell as one grapheme cluster.
        assert_eq!(snapshot.cells[9].text, "e\u{301}");
        assert_eq!(snapshot.cursor.unwrap().row, 1);
    }

    #[test]
    fn split_utf8_and_escape_sequences_preserve_state() {
        let mut whole = Terminal::new(30, 3, 100, TerminalTheme::default());
        let mut split = Terminal::new(30, 3, 100, TerminalTheme::default());
        let bytes = "A中B\x1b[31m红\x1b[0m\x1b[1;4mC\x1b[2;5HZ".as_bytes();
        whole.feed(bytes);
        for chunk in bytes.chunks(1) {
            split.feed(chunk);
        }
        assert_eq!(whole.snapshot(), split.snapshot());
        let snapshot = split.snapshot();
        assert_eq!(snapshot.cells[4].fg, TerminalTheme::default().palette[1]);
        assert!(snapshot.cells[6].attrs.bold);
        assert_eq!(snapshot.cells[6].attrs.underline, UnderlineStyle::Single);
        // CUP is 1-based: ESC[2;5H lands on zero-based column 4, then Z
        // advances the cursor to column 5.
        assert_eq!(snapshot.cells[4].text, "红");
        assert_eq!(snapshot.cells[snapshot.columns + 4].text, "Z");
        assert_eq!(snapshot.cursor.unwrap().column, 5);
        assert_eq!(snapshot.cursor.unwrap().row, 1);
    }

    #[test]
    fn truecolor_indexed_and_inverse() {
        let mut terminal = Terminal::new(20, 2, 100, TerminalTheme::default());
        terminal.feed(b"\x1b[38;2;1;2;3;48;5;196;7mX");
        let snapshot = terminal.snapshot();
        let cell = &snapshot.cells[0];
        assert_eq!(cell.fg, RgbColor::new(255, 0, 0));
        assert_eq!(cell.bg, RgbColor::new(1, 2, 3));
    }

    #[test]
    fn scrollback_and_viewport_snapshot() {
        let mut terminal = Terminal::new(10, 3, 30, TerminalTheme::default());
        for i in 0..8 {
            terminal.feed(format!("line-{i}\r\n").as_bytes());
        }
        assert!(terminal.history_size() >= 6);
        terminal.scroll_display(3);
        assert_eq!(terminal.display_offset(), 3);
        let snapshot = terminal.snapshot();
        assert_eq!(snapshot.display_offset, 3);
        assert!(text_of(&snapshot)
            .iter()
            .any(|line| line.starts_with("line-")));
        terminal.scroll_to_bottom();
        assert_eq!(terminal.display_offset(), 0);
    }

    #[test]
    fn viewport_page_steps_and_top_bottom_are_bounded() {
        let mut terminal = Terminal::new(10, 4, 100, TerminalTheme::default());
        for i in 0..30 {
            terminal.feed(format!("viewport-{i:02}\r\n").as_bytes());
        }
        let history = terminal.history_size();
        assert!(history > 8, "need multiple pages of retained history");

        // One page advances by the visible row count, not by a hard-coded
        // viewport size. Individual line steps compose with paging.
        terminal.scroll_page(1);
        assert_eq!(terminal.display_offset(), 4);
        terminal.scroll_display(1);
        assert_eq!(terminal.display_offset(), 5);
        terminal.scroll_page(-1);
        assert_eq!(terminal.display_offset(), 1);

        terminal.scroll_to_top();
        assert_eq!(terminal.display_offset(), history);
        terminal.scroll_to_top();
        terminal.scroll_display(1);
        terminal.scroll_page(1);
        assert_eq!(terminal.display_offset(), history, "top stays clamped");

        terminal.scroll_page(-1);
        assert_eq!(terminal.display_offset(), history - 4);
        terminal.scroll_to_bottom();
        assert_eq!(terminal.display_offset(), 0);
        terminal.scroll_page(-1);
        terminal.scroll_display(-1);
        assert_eq!(terminal.display_offset(), 0, "bottom stays clamped");
    }

    #[test]
    fn clear_scrollback_preserves_the_live_screen_and_resets_navigation_and_selection() {
        let mut terminal = Terminal::new(18, 4, 100, TerminalTheme::default());
        for index in 0..40 {
            terminal.feed(format!("history-{index:02}\r\n").as_bytes());
        }
        terminal.feed(b"live-tail");
        let history = terminal.history_size();
        let live_rows = text_of(&terminal.snapshot());
        assert!(history > 20);
        terminal.scroll_to_top();
        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(4, 0);
        assert!(terminal.display_offset() > 0);
        assert!(terminal.selection_text().is_some());

        assert!(terminal.clear_scrollback());
        assert_eq!(terminal.history_size(), 0);
        assert_eq!(terminal.display_offset(), 0);
        assert!(terminal.selection_text().is_none());
        assert_eq!(
            text_of(&terminal.snapshot()),
            live_rows,
            "clearing history must leave every visible cell untouched"
        );
        assert!(!terminal.clear_scrollback(), "a cleared screen is a no-op");

        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(3, 0);
        assert!(terminal.clear_scrollback());
        assert!(terminal.selection_text().is_none());
        terminal.scroll_page(-1);
        assert_eq!(terminal.display_offset(), 0);
        assert!(!terminal.clear_scrollback());
        terminal.scroll_to_top();
        assert_eq!(terminal.display_offset(), 0);

        // Clearing history does not lower the user's configured limit.
        for index in 40..90 {
            terminal.feed(format!("later-{index:02}\r\n").as_bytes());
        }
        assert!(terminal.history_size() <= 100);
        assert!(terminal.history_size() > 20);
        assert!(terminal.clear_scrollback());
        assert_eq!(terminal.history_size(), 0);
    }

    #[test]
    fn clear_scrollback_is_a_noop_on_the_alternate_screen() {
        let mut terminal = Terminal::new(18, 3, 100, TerminalTheme::default());
        for index in 0..30 {
            terminal.feed(format!("normal-{index:02}\r\n").as_bytes());
        }
        let history = terminal.history_size();
        assert!(history > 10);
        terminal.feed(b"\x1b[?1049h\x1b[2J\x1b[Halternate-view");
        let alternate_rows = text_of(&terminal.snapshot());
        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(4, 0);
        assert!(!terminal.clear_scrollback());
        assert_eq!(terminal.history_size(), 0, "alternate grid is untouched");
        assert_eq!(text_of(&terminal.snapshot()), alternate_rows);
        assert!(terminal.selection_text().is_some(), "no-op keeps selection");

        terminal.feed(b"\x1b[?1049l");
        assert_eq!(terminal.history_size(), history);
        assert!(terminal.clear_scrollback());
        assert_eq!(terminal.history_size(), 0);
        assert!(!terminal.clear_scrollback());
    }

    #[test]
    fn runtime_scrollback_shrinks_history_and_grows_with_new_output() {
        let mut terminal = Terminal::new(16, 4, 100, TerminalTheme::default());
        for index in 0..60 {
            terminal.feed(format!("hist-{index:03} alpha\r\n").as_bytes());
        }
        let original = terminal.history_size();
        assert!(original > 40, "need enough history to discard");
        terminal.scroll_to_top();
        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(3, 0);
        assert!(terminal.selection_text().is_some());

        // Shrinking applies to the live grid immediately, retains the newest
        // lines, clamps the offset, and drops anchors into discarded rows.
        assert!(terminal.set_scrollback(8));
        assert_eq!(terminal.history_size(), 8);
        assert!(terminal.display_offset() <= 8);
        assert!(terminal.selection_text().is_none());
        let top = text_of(&terminal.snapshot()).join("\n");
        assert!(!top.contains("hist-000"), "oldest row must be discarded");
        assert!(!top.contains("hist-030"), "discard more than one page");
        assert!(top.contains("hist-0"), "newer history remains browsable");

        // A repeated value is a true no-op, including an existing selection.
        terminal.scroll_to_bottom();
        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(1, 0);
        assert!(!terminal.set_scrollback(8));
        assert!(terminal.selection_text().is_some());

        for index in 60..110 {
            terminal.feed(format!("hist-{index:03} alpha\r\n").as_bytes());
        }
        assert_eq!(terminal.history_size(), 8, "new output obeys the small cap");
        terminal.scroll_to_top();
        let after_shrink = text_of(&terminal.snapshot()).join("\n");
        assert!(
            !after_shrink.contains("hist-060"),
            "old retained tail rolled off"
        );
        terminal.scroll_to_bottom();
        assert!(text_of(&terminal.snapshot())
            .iter()
            .any(|line| line.starts_with("hist-109")));

        // Raising does not fabricate old rows, but subsequent output fills
        // the newly available capacity instead of stopping at eight rows.
        assert!(terminal.set_scrollback(24));
        assert_eq!(terminal.history_size(), 8);
        for index in 110..160 {
            terminal.feed(format!("hist-{index:03} alpha\r\n").as_bytes());
        }
        let grown = terminal.history_size();
        assert!(
            grown > 8 && grown <= 24,
            "history should refill only up to the raised cap: {grown}"
        );
        terminal.scroll_to_top();
        let top_after_growth = text_of(&terminal.snapshot()).join("\n");
        assert!(!top_after_growth.contains("hist-109"));
        assert!(top_after_growth.contains("hist-1"));
        terminal.scroll_to_bottom();
        assert!(text_of(&terminal.snapshot())
            .iter()
            .any(|line| line.starts_with("hist-159")));
    }

    #[test]
    fn runtime_scrollback_updates_the_normal_grid_while_alternate_is_active() {
        let mut terminal = Terminal::new(18, 3, 100, TerminalTheme::default());
        for index in 0..30 {
            terminal.feed(format!("normal-{index:02}\r\n").as_bytes());
        }
        assert!(terminal.history_size() > 10);
        terminal.feed(b"\x1b[?1049h\x1b[2J\x1b[Halternate-view");
        assert_eq!(terminal.history_size(), 0);
        assert!(terminal.set_scrollback(4));
        assert_eq!(terminal.history_size(), 0, "alternate grid is untouched");
        assert!(text_of(&terminal.snapshot())[0].starts_with("alternate-view"));
        terminal.scroll_to_bottom();
        assert_eq!(terminal.display_offset(), 0);

        terminal.feed(b"\x1b[?1049l");
        assert_eq!(terminal.history_size(), 4);
        terminal.scroll_to_top();
        let top = text_of(&terminal.snapshot()).join("\n");
        assert!(!top.contains("normal-00"));
        assert!(top.contains("normal-"));
        assert!(!terminal.set_scrollback(4));
        terminal.scroll_to_bottom();
        for index in 30..50 {
            terminal.feed(format!("normal-{index:02}\r\n").as_bytes());
        }
        assert_eq!(terminal.history_size(), 4);
        terminal.scroll_to_top();
        let later = text_of(&terminal.snapshot()).join("\n");
        assert!(!later.contains("normal-20"));
        assert!(later.contains("normal-"));
    }

    #[test]
    fn selection_to_text() {
        let mut terminal = Terminal::new(20, 3, 100, TerminalTheme::default());
        terminal.feed("alpha beta\r\ngamma".as_bytes());
        terminal.start_selection(0, 0, SelectionKind::Simple);
        terminal.update_selection(4, 0);
        let text = terminal.selection_text().unwrap_or_default();
        assert!(text.starts_with("alpha"), "selection was {text:?}");
    }

    #[test]
    fn title_and_alternate_screen_events() {
        let mut terminal = Terminal::new(20, 3, 100, TerminalTheme::default());
        terminal.feed(b"\x1b]0;RustShell title\x07\x1b[?1049h\x1b[2J\x1b[Halt");
        assert_eq!(
            terminal
                .drain_events()
                .iter()
                .find_map(|event| match event {
                    TerminalEvent::Title(title) => Some(title.clone()),
                    _ => None,
                }),
            Some("RustShell title".into())
        );
        assert!(terminal.alternate_screen());
        assert_eq!(text_of(&terminal.snapshot())[0], "alt");
    }

    #[test]
    fn working_directory_announcements_survive_chunk_boundaries_and_keep_grid() {
        let mut terminal = Terminal::new(40, 3, 100, TerminalTheme::default());
        let stream = b"before\x1b]7;file://localhost/E%3A/My%20Code/%E6%B5%8B%E8%AF%95\x07after\x1b]7;file:///E%3A/Next%20Folder\x1b\\tail";
        for chunk in stream.chunks(3) {
            terminal.feed(chunk);
        }
        let expected = if cfg!(windows) {
            r"E:\Next Folder"
        } else {
            "/E:/Next Folder"
        };
        assert_eq!(terminal.working_directory(), Some(expected));
        let screen = text_of(&terminal.snapshot()).join("");
        assert!(screen.contains("beforeaftertail"));
        assert!(!screen.contains("file://"));
    }

    #[test]
    fn working_directory_accepts_windows_terminal_and_ignores_foreign_hosts() {
        let mut terminal = Terminal::new(30, 3, 100, TerminalTheme::default());
        terminal.feed(b"\x1b]7;file://remote.invalid/tmp\x07");
        assert_eq!(terminal.working_directory(), None);
        let path = if cfg!(windows) {
            r"C:\Program Files\Rust Shell"
        } else {
            "/tmp/Rust Shell"
        };
        let sequence = format!("\x1b]9;9;{path}\x1b\\");
        terminal.feed(sequence.as_bytes());
        assert_eq!(terminal.working_directory(), Some(path));
        terminal.feed(b"\x1b]0;Title only\x07");
        assert_eq!(terminal.working_directory(), Some(path));
    }

    #[test]
    fn focus_reporting_is_explicit_and_can_be_toggled() {
        let mut terminal = Terminal::new(20, 3, 100, TerminalTheme::default());
        assert!(!terminal.focus_reporting());
        assert_eq!(terminal.report_focus_event(true), None);
        assert_eq!(terminal.report_focus_event(false), None);
        terminal.feed(b"\x1b[?1004h");
        assert!(terminal.focus_reporting());
        assert_eq!(terminal.report_focus_event(true), Some(&b"\x1b[I"[..]));
        assert_eq!(terminal.report_focus_event(false), Some(&b"\x1b[O"[..]));
        // Mouse and alternate-screen reporting stay independent.
        assert!(!terminal.mouse_reporting());
        assert!(!terminal.alternate_screen());
        terminal.feed(b"\x1b[?1049h\x1b[?1000h\x1b[?1004l");
        assert!(!terminal.focus_reporting());
        assert_eq!(terminal.report_focus_event(true), None);
        assert!(terminal.alternate_screen());
        assert!(terminal.mouse_reporting());
    }

    #[test]
    fn resize_clamps_and_preserves_content() {
        let mut terminal = Terminal::new(20, 4, 100, TerminalTheme::default());
        terminal.feed(b"0123456789\r\nsecond");
        terminal.resize(6, 2);
        let snapshot = terminal.snapshot();
        assert_eq!((snapshot.columns, snapshot.rows), (6, 2));
        assert_eq!(snapshot.cells.len(), 12);
    }

    #[test]
    fn literal_search_finds_scrollback_in_order() {
        let mut terminal = Terminal::new(24, 3, 100, TerminalTheme::default());
        for index in 0..20 {
            terminal.feed(format!("row-{index:02} needle {index}\r\n").as_bytes());
        }
        let matches = terminal.search_literal("needle").expect("literal search");
        assert_eq!(matches.len(), 20);
        assert!(matches
            .windows(2)
            .all(|pair| pair[0].start_line < pair[1].start_line));
        assert!(matches[0].start_line < 0, "oldest hits live in scrollback");
    }

    #[test]
    fn literal_search_escapes_regex_metacharacters_and_uses_smart_case() {
        let mut terminal = Terminal::new(60, 4, 100, TerminalTheme::default());
        terminal.feed(b"a.b axb a+b aaab [x] RustShell rustshell RUSTSHELL\r\n");

        let dotted = terminal.search_literal("a.b").expect("literal punctuation");
        assert_eq!(dotted.len(), 1);
        assert_eq!(
            terminal.search_literal("a+b").expect("literal plus").len(),
            1
        );
        assert_eq!(
            terminal
                .search_literal("[x]")
                .expect("literal brackets")
                .len(),
            1
        );
        assert_eq!(
            terminal
                .search_literal("rustshell")
                .expect("smart-case lowercase")
                .len(),
            3
        );
        assert_eq!(
            terminal
                .search_literal("RustShell")
                .expect("smart-case uppercase")
                .len(),
            1
        );
        assert!(terminal.search_literal("").expect("empty query").is_empty());
    }

    #[test]
    fn literal_search_spans_wrapped_lines_and_wide_glyphs() {
        let mut wrapped = Terminal::new(8, 3, 100, TerminalTheme::default());
        wrapped.feed(b"abcdefghijkl");
        let matches = wrapped.search_literal("ghij").expect("wrapped literal");
        assert_eq!(matches.len(), 1);
        assert!(matches[0].end_line > matches[0].start_line);

        let mut wide = Terminal::new(20, 2, 100, TerminalTheme::default());
        wide.feed("终端 RustShell 终端\r\n".as_bytes());
        let matches = wide.search_literal("终端").expect("wide literal");
        assert_eq!(matches.len(), 2);
        assert_eq!((matches[0].start_line, matches[0].start_column), (0, 0));
        let mut snapshot = wide.snapshot();
        snapshot.highlight_search_matches(&matches, Some(1));
        assert_eq!(snapshot.cells[0].search, Some(SearchHighlight::Match));
        assert_eq!(snapshot.cells[1].search, Some(SearchHighlight::Match));
        let second = 16;
        assert_eq!(
            snapshot.cells[second].search,
            Some(SearchHighlight::Current)
        );
        assert_eq!(
            snapshot.cells[second + 1].search,
            Some(SearchHighlight::Current),
            "wide spacer is decorated with its glyph"
        );
    }

    #[test]
    fn reveal_search_match_scrolls_history_into_view() {
        let mut terminal = Terminal::new(24, 4, 100, TerminalTheme::default());
        for index in 0..30 {
            terminal.feed(format!("line-{index:02} target\r\n").as_bytes());
        }
        let matches = terminal.search_literal("target").expect("search");
        let old_hit = &matches[3];
        terminal.reveal_search_match(old_hit);
        let offset = terminal.display_offset() as i32;
        assert!(offset > 0);
        let row = old_hit.start_line + offset;
        assert!((0..terminal.rows() as i32).contains(&row));
        assert_eq!(row, terminal.rows() as i32 / 2);
    }

    #[test]
    fn sgr_mouse_reports_clicks_releases_modifiers_and_wheel() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        let none = MouseModifiers::default();
        assert_eq!(
            terminal.report_mouse_input(MouseEvent::Down(MouseButton::Left), 4, 2, none),
            None,
            "normal screen input stays local until the application opts in"
        );

        terminal.feed(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Down(MouseButton::Left), 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<0;5;3M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Up(MouseButton::Left), 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<0;5;3m".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Down(MouseButton::Middle), 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<1;5;3M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Down(MouseButton::Right), 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<2;5;3M".as_slice())
        );
        let modified = MouseModifiers {
            shift: true,
            alt: true,
            ctrl: true,
        };
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Down(MouseButton::Left), 4, 2, modified)
                .as_deref(),
            Some(b"\x1b[<28;5;3M".as_slice())
        );
        let ctrl = MouseModifiers {
            ctrl: true,
            ..MouseModifiers::default()
        };
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::ScrollUp, 4, 2, ctrl)
                .as_deref(),
            Some(b"\x1b[<80;5;3M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::ScrollDown, 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<65;5;3M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::ScrollLeft, 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<66;5;3M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::ScrollRight, 4, 2, none)
                .as_deref(),
            Some(b"\x1b[<67;5;3M".as_slice())
        );
    }

    #[test]
    fn mouse_tracking_modes_gate_drag_and_button_free_motion() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        let none = MouseModifiers::default();
        terminal.feed(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(
            terminal.report_mouse_input(MouseEvent::Drag(MouseButton::Left), 1, 1, none),
            None
        );
        assert_eq!(
            terminal.report_mouse_input(MouseEvent::Motion, 1, 1, none),
            None
        );

        terminal.feed(b"\x1b[?1002h");
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Drag(MouseButton::Left), 1, 1, none)
                .as_deref(),
            Some(b"\x1b[<32;2;2M".as_slice())
        );
        assert_eq!(
            terminal.report_mouse_input(MouseEvent::Motion, 1, 1, none),
            None
        );

        terminal.feed(b"\x1b[?1003h");
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Drag(MouseButton::Right), 1, 1, none)
                .as_deref(),
            Some(b"\x1b[<34;2;2M".as_slice())
        );
        assert_eq!(
            terminal
                .report_mouse_input(MouseEvent::Motion, 1, 1, none)
                .as_deref(),
            Some(b"\x1b[<35;2;2M".as_slice())
        );

        terminal.feed(b"\x1b[?1003l");
        assert!(!terminal.mouse_reporting());
        assert_eq!(
            terminal.report_mouse_input(MouseEvent::Down(MouseButton::Left), 1, 1, none),
            None
        );
    }

    #[test]
    fn legacy_and_utf8_mouse_encodings_match_xterm_coordinates() {
        let mut legacy = Terminal::new(80, 24, 100, TerminalTheme::default());
        let none = MouseModifiers::default();
        legacy.feed(b"\x1b[?1000h\x1b[?1002h");
        assert_eq!(
            legacy
                .report_mouse_input(MouseEvent::Down(MouseButton::Left), 0, 0, none)
                .as_deref(),
            Some(b"\x1b[M\x20\x21\x21".as_slice())
        );
        assert_eq!(
            legacy
                .report_mouse_input(MouseEvent::Up(MouseButton::Left), 0, 0, none)
                .as_deref(),
            Some(b"\x1b[M\x23\x21\x21".as_slice())
        );
        assert_eq!(
            legacy
                .report_mouse_input(MouseEvent::Drag(MouseButton::Left), 3, 1, none)
                .as_deref(),
            Some([0x1b, b'[', b'M', 0x40, 0x24, 0x22].as_slice())
        );
        assert_eq!(
            legacy
                .report_mouse_input(MouseEvent::ScrollUp, 0, 0, none)
                .as_deref(),
            Some(b"\x1b[M\x60\x21\x21".as_slice())
        );

        let mut wide = Terminal::new(240, 230, 100, TerminalTheme::default());
        wide.feed(b"\x1b[?1000h");
        assert_eq!(
            wide.report_mouse_input(MouseEvent::Down(MouseButton::Left), 230, 10, none),
            None,
            "a legacy byte cannot represent cell 231"
        );
        wide.feed(b"\x1b[?1005h");
        assert_eq!(
            wide.report_mouse_input(MouseEvent::Down(MouseButton::Left), 230, 10, none)
                .as_deref(),
            Some([0x1b, b'[', b'M', 0x20, 0xC4, 0x87, 0x2B].as_slice())
        );
        wide.feed(b"\x1b[?1006h");
        assert_eq!(
            wide.report_mouse_input(MouseEvent::Down(MouseButton::Left), 230, 10, none)
                .as_deref(),
            Some(b"\x1b[<0;231;11M".as_slice())
        );
    }

    #[test]
    fn alternate_scroll_mode_is_visible_to_the_host() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        terminal.feed(b"\x1b[?1049h\x1b[?1007h");
        assert!(terminal.alternate_screen());
        assert!(terminal.alternate_scroll());
        terminal.feed(b"\x1b[?1007l");
        assert!(!terminal.alternate_scroll());
    }

    #[test]
    fn replacing_theme_recolors_semantic_cells_without_altering_text_or_truecolor() {
        let dark = TerminalTheme::default();
        let mut light = dark.clone();
        light.foreground = RgbColor::new(0x20, 0x26, 0x31);
        light.background = RgbColor::new(0xf7, 0xf4, 0xed);
        light.cursor = RgbColor::new(0x20, 0x26, 0x31);
        light.selection = RgbColor::new(0xb8, 0xd6, 0xf0);
        light.palette[1] = RgbColor::new(0xa3, 0x26, 0x38);
        light.palette[4] = RgbColor::new(0x17, 0x5c, 0xa8);
        light.palette[9] = RgbColor::new(0xc0, 0x3d, 0x4f);
        let mut terminal = Terminal::new(14, 2, 10, dark.clone());
        terminal.feed(b"A\x1b[31mR\x1b[1mB\x1b[0m\x1b[44mX\x1b[0m\x1b[38;2;1;2;3mT");
        let before = terminal.snapshot();
        assert_eq!(before.cells[0].fg, dark.foreground);
        assert_eq!(before.cells[0].bg, dark.background);
        assert_eq!(before.cells[1].fg, dark.palette[1]);
        assert_eq!(before.cells[2].fg, dark.palette[9]);
        assert_eq!(before.cells[3].bg, dark.palette[4]);
        assert_eq!(before.cells[4].fg, RgbColor::new(1, 2, 3));

        terminal.set_theme(light.clone());
        assert_eq!(terminal.theme(), &light);
        let after = terminal.snapshot();
        let texts: Vec<_> = after.cells.iter().map(|cell| cell.text.as_str()).collect();
        assert_eq!(&texts[..6], ["A", "R", "B", "X", "T", " "]);
        assert_eq!(after.cells[0].fg, light.foreground);
        assert_eq!(after.cells[0].bg, light.background);
        assert_eq!(after.cells[1].fg, light.palette[1]);
        assert_eq!(after.cells[2].fg, light.palette[9]);
        assert_eq!(after.cells[3].bg, light.palette[4]);
        assert_eq!(after.cells[4].fg, RgbColor::new(1, 2, 3));
        assert_ne!(after.cells[0].fg, before.cells[0].fg);
        assert_ne!(after.cells[0].bg, before.cells[0].bg);
    }
}
