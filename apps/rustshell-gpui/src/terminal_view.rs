//! Window-independent pieces of the GPUI terminal view: color-run shaping,
//! grid geometry, keyboard encoding, paste framing, and wheel accumulation.

use rustshell_term_core::{CellView, FrameSnapshot, RgbColor, TerminalTheme};

pub const TITLE_BAR_HEIGHT: f32 = 64.0;
pub const MAX_WHEEL_STEPS_PER_EVENT: i32 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRun {
    pub text: String,
    /// Width in terminal columns; a wide grapheme contributes two columns.
    pub columns: usize,
    pub fg: u32,
    pub bg: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub struck: bool,
}

fn packed(color: RgbColor) -> u32 {
    (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
}

pub fn packed_color(color: RgbColor) -> u32 {
    packed(color)
}

fn dim_color(foreground: u32, background: u32) -> u32 {
    fn channel(fg: u32, bg: u32, shift: u32) -> u32 {
        let f = (fg >> shift) & 0xff;
        let b = (bg >> shift) & 0xff;
        ((f * 3 + b * 2) / 5).min(255) << shift
    }
    channel(foreground, background, 16)
        | channel(foreground, background, 8)
        | channel(foreground, background, 0)
}

fn make_run(cell: &CellView, theme: &TerminalTheme) -> TextRun {
    let mut fg = packed(cell.fg);
    let mut bg = packed(cell.bg);
    if cell.selected {
        bg = packed(theme.selection);
    }
    if cell.attrs.dim {
        fg = dim_color(fg, bg);
    }
    let columns = if cell.attrs.wide { 2 } else { 1 };
    let text = if cell.attrs.hidden || cell.text.is_empty() {
        " ".repeat(columns)
    } else {
        cell.text.clone()
    };
    TextRun {
        text,
        columns,
        fg,
        bg,
        bold: cell.attrs.bold,
        italic: cell.attrs.italic,
        underline: !matches!(
            cell.attrs.underline,
            rustshell_term_core::UnderlineStyle::None
        ),
        struck: cell.attrs.strikethrough,
    }
}

fn same_style(left: &TextRun, right: &TextRun) -> bool {
    left.fg == right.fg
        && left.bg == right.bg
        && left.bold == right.bold
        && left.italic == right.italic
        && left.underline == right.underline
        && left.struck == right.struck
}

/// Convert the engine's owned snapshot into styled horizontal runs. Colors
/// come exclusively from the engine snapshot, whose palette was derived from
/// the same persisted settings value. Wide spacers are folded into the two-cell
/// width of their leading grapheme.
pub fn shape_frame(snapshot: &FrameSnapshot, theme: &TerminalTheme) -> Vec<Vec<TextRun>> {
    if snapshot.columns == 0 || snapshot.rows == 0 {
        return Vec::new();
    }
    let mut rows = Vec::with_capacity(snapshot.rows);
    for row in snapshot.cells.chunks_exact(snapshot.columns) {
        let mut runs: Vec<TextRun> = Vec::new();
        for cell in row {
            if cell.attrs.wide_spacer {
                continue;
            }
            let next = make_run(cell, theme);
            if let Some(last) = runs.last_mut().filter(|last| same_style(last, &next)) {
                last.text.push_str(&next.text);
                last.columns += next.columns;
            } else {
                runs.push(next);
            }
        }
        rows.push(runs);
    }
    rows
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridGeometry {
    pub columns: usize,
    pub rows: usize,
    pub terminal_height: f32,
    pub cell_width: f32,
    pub line_height: f32,
    pub padding: f32,
}

/// Fit whole cells inside the area below the title strip. The padding is
/// symmetric; no partial row/column is ever advertised to the PTY.
#[cfg(test)]
pub fn fit_grid(
    viewport_width: f32,
    viewport_height: f32,
    cell_width: f32,
    line_height: f32,
    padding: f32,
) -> GridGeometry {
    fit_pane_grid(
        viewport_width,
        (viewport_height - TITLE_BAR_HEIGHT).max(1.0),
        cell_width,
        line_height,
        padding,
    )
}

/// Fit whole terminal cells into one already-positioned pane. Unlike
/// `fit_grid`, the supplied height is the pane itself rather than the whole
/// window: the title strip and sibling panes have already been accounted for.
pub fn fit_pane_grid(
    pane_width: f32,
    pane_height: f32,
    cell_width: f32,
    line_height: f32,
    padding: f32,
) -> GridGeometry {
    let terminal_height = pane_height.max(1.0);
    let usable_width = (pane_width - padding * 2.0).max(cell_width);
    let usable_height = (terminal_height - padding * 2.0).max(line_height);
    let columns = if cell_width > 0.0 {
        (usable_width / cell_width).floor().max(1.0) as usize
    } else {
        1
    };
    let rows = if line_height > 0.0 {
        (usable_height / line_height).floor().max(1.0) as usize
    } else {
        1
    };
    GridGeometry {
        columns: columns.min(u16::MAX as usize),
        rows: rows.min(u16::MAX as usize),
        terminal_height,
        cell_width,
        line_height,
        padding,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyChord {
    pub key: String,
    pub key_char: Option<String>,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl KeyChord {
    #[cfg(test)]
    pub fn plain(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            key_char: None,
            ..Self::default()
        }
    }

    fn printable(&self) -> Option<String> {
        if let Some(character) = self.key_char.as_ref().filter(|text| !text.is_empty()) {
            return Some(character.clone());
        }
        // GPUI's Windows backend reports VK_SPACE as the named key "space"
        // with no key_char. It has no text of its own, so map it explicitly
        // to the ASCII space that a shell expects.
        if self.key.eq_ignore_ascii_case("space") {
            return Some(" ".to_owned());
        }
        self.key_char.clone().or_else(|| {
            let mut chars = self.key.chars();
            let first = chars.next()?;
            (chars.next().is_none() && !first.is_control()).then(|| first.to_string())
        })
    }
}

fn cursor_arrow(final_byte: u8, application_cursor: bool) -> Vec<u8> {
    if application_cursor {
        vec![0x1b, b'O', final_byte]
    } else {
        vec![0x1b, b'[', final_byte]
    }
}

/// Encode a pressed key for the shell. Window shortcuts are handled by the
/// caller first; this function owns terminal input semantics only.
pub fn encode_key(chord: &KeyChord, application_cursor: bool) -> Option<Vec<u8>> {
    let key = chord.key.to_ascii_lowercase();
    let named: Option<Vec<u8>> = match key.as_str() {
        "up" => Some(cursor_arrow(b'A', application_cursor)),
        "down" => Some(cursor_arrow(b'B', application_cursor)),
        "right" => Some(cursor_arrow(b'C', application_cursor)),
        "left" => Some(cursor_arrow(b'D', application_cursor)),
        "home" => Some(cursor_arrow(b'H', application_cursor)),
        "end" => Some(cursor_arrow(b'F', application_cursor)),
        "insert" => Some(b"\x1b[2~".to_vec()),
        "delete" => Some(b"\x1b[3~".to_vec()),
        "pageup" => Some(b"\x1b[5~".to_vec()),
        "pagedown" => Some(b"\x1b[6~".to_vec()),
        "tab" if chord.shift => Some(b"\x1b[Z".to_vec()),
        "enter" | "return" => Some(vec![b'\r']),
        "tab" => Some(vec![b'\t']),
        "escape" => Some(vec![0x1b]),
        "backspace" => Some(vec![0x7f]),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(b"\x1b[15~".to_vec()),
        "f6" => Some(b"\x1b[17~".to_vec()),
        "f7" => Some(b"\x1b[18~".to_vec()),
        "f8" => Some(b"\x1b[19~".to_vec()),
        "f9" => Some(b"\x1b[20~".to_vec()),
        "f10" => Some(b"\x1b[21~".to_vec()),
        "f11" => Some(b"\x1b[23~".to_vec()),
        "f12" => Some(b"\x1b[24~".to_vec()),
        _ => None,
    };
    if let Some(bytes) = named {
        // Ctrl/Alt with named navigation keys is intentionally not guessed;
        // plain navigation and Shift+Tab are deterministic on ConPTY.
        if chord.ctrl || chord.alt {
            return None;
        }
        return Some(bytes);
    }
    if chord.ctrl && chord.alt {
        // Windows AltGr arrives as Ctrl+Alt; prefer its composed character.
        return chord
            .key_char
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(|text| text.as_bytes().to_vec());
    }
    if chord.ctrl {
        let byte = match key.as_str() {
            "space" => Some(0),
            "[" => Some(0x1b),
            "\\" => Some(0x1c),
            "]" => Some(0x1d),
            "^" => Some(0x1e),
            "_" | "-" => Some(0x1f),
            other => {
                let mut chars = other.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch @ 'a'..='z'), None) => Some((ch as u8) & 0x1f),
                    _ => None,
                }
            }
        }?;
        return Some(vec![byte]);
    }
    let mut text = chord.printable()?;
    if chord.alt {
        let mut bytes = vec![0x1b];
        bytes.extend_from_slice(text.as_bytes());
        return Some(bytes);
    }
    if text.is_empty() {
        text = key;
    }
    Some(text.into_bytes())
}

/// Convert clipboard text into terminal input. Newlines become CR because
/// ConPTY expects Enter as carriage return; bracketed pastes strip ESC before
/// adding the framing delimiters, just like the legacy shell.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\n").replace('\n', "\r");
    if bracketed {
        let safe: String = normalized.chars().filter(|ch| *ch != '\x1b').collect();
        let mut bytes = b"\x1b[200~".to_vec();
        bytes.extend_from_slice(safe.as_bytes());
        bytes.extend_from_slice(b"\x1b[201~");
        bytes
    } else {
        normalized.into_bytes()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelAccumulator {
    remainder: f32,
}

impl WheelAccumulator {
    /// Accumulate pixel deltas until at least one whole line is available and
    /// return signed local scroll steps (positive means toward older output).
    pub fn push_pixels(&mut self, delta_y: f32, line_height: f32) -> i32 {
        if !delta_y.is_finite() || !line_height.is_finite() || line_height <= 0.0 {
            return 0;
        }
        self.remainder += delta_y;
        let steps = (self.remainder / line_height).trunc();
        if steps.abs() >= 1.0 {
            self.remainder -= steps * line_height;
            steps.clamp(
                -MAX_WHEEL_STEPS_PER_EVENT as f32,
                MAX_WHEEL_STEPS_PER_EVENT as f32,
            ) as i32
        } else {
            0
        }
    }
}

#[cfg(test)]
pub fn wheel_lines(remaining_pixels: &mut f32, delta_y: f32, line_height: f32) -> i32 {
    if !delta_y.is_finite() || line_height <= 0.0 {
        return 0;
    }
    *remaining_pixels += delta_y;
    let steps = (*remaining_pixels / line_height).trunc();
    if steps.abs() >= 1.0 {
        *remaining_pixels -= steps * line_height;
        steps.clamp(
            -MAX_WHEEL_STEPS_PER_EVENT as f32,
            MAX_WHEEL_STEPS_PER_EVENT as f32,
        ) as i32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustshell_settings::Settings;
    use rustshell_term_core::{CellAttributes, Terminal, UnderlineStyle};

    #[test]
    fn snapshot_runs_group_styles_and_preserve_wide_cells() {
        let theme = Settings::default()
            .appearance
            .theme
            .to_terminal_theme()
            .unwrap();
        let mut terminal = Terminal::new(8, 2, 100, theme.clone());
        terminal.feed(b"\x1b[0mAB\x1b[1;31mCD\x1b[0m\x1b[44;37mE\x1b[0m\r\n\xe4\xb8\xadZ");
        let snapshot = terminal.snapshot();
        let rows = shape_frame(&snapshot, &theme);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0]
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>()
                .trim_end(),
            "ABCDE"
        );
        assert_eq!(rows[0][0].columns, 2);
        assert_eq!(rows[0][1].columns, 2);
        assert!(rows[0][1].bold);
        // Bold SGR red is resolved by the terminal engine to its bright red.
        assert_eq!(rows[0][1].fg, packed(theme.palette[9]));
        assert_eq!(rows[0][1].fg, packed(snapshot.cells[2].fg));
        assert_eq!(rows[0][2].columns, 1);
        assert_eq!(rows[0][2].bg, packed(theme.palette[4]));
        let second = rows[1].iter().map(|r| r.text.as_str()).collect::<String>();
        assert!(second.starts_with('中'));
        // The wide glyph, following ASCII, and identically styled trailing
        // blanks form one run spanning all eight columns. The spacer cell is
        // omitted, so its two columns stay with the glyph instead of doubling.
        assert_eq!(rows[1][0].text.trim_end(), "中Z");
        assert_eq!(rows[1][0].columns, 8);
        // The whole row is covered including its trailing blanks.
        assert_eq!(rows[0].iter().map(|r| r.columns).sum::<usize>(), 8);
        assert_eq!(rows[1].iter().map(|r| r.columns).sum::<usize>(), 8);
    }

    #[test]
    fn styled_runs_cover_selection_dim_hidden_underline_and_strike() {
        let theme = Settings::default()
            .appearance
            .theme
            .to_terminal_theme()
            .unwrap();
        let mut snapshot = Terminal::new(7, 1, 0, theme.clone()).snapshot();
        for cell in &mut snapshot.cells {
            cell.text = "x".to_owned();
        }
        snapshot.cells[0].attrs = CellAttributes {
            bold: true,
            italic: true,
            dim: true,
            hidden: true,
            underline: UnderlineStyle::Single,
            strikethrough: true,
            ..CellAttributes::default()
        };
        snapshot.cells[1].selected = true;
        let runs = shape_frame(&snapshot, &theme)[0].clone();
        assert_eq!(runs[0].text, " ");
        assert!(runs[0].bold && runs[0].italic && runs[0].underline && runs[0].struck);
        assert_ne!(runs[0].fg, packed(theme.foreground));
        assert_eq!(runs[1].bg, packed(theme.selection));
        assert_eq!(runs.iter().map(|r| r.columns).sum::<usize>(), 7);
    }

    #[test]
    fn fit_grid_rounds_toward_safe_whole_cells_and_handles_tiny_views() {
        let g = fit_grid(1120.0, 720.0, 9.0, 20.1, 10.0);
        assert_eq!(g.terminal_height, 656.0);
        assert_eq!(g.columns, 122);
        assert_eq!(g.rows, 31);
        let tiny = fit_grid(1.0, 1.0, 12.0, 20.0, 10.0);
        assert_eq!((tiny.columns, tiny.rows), (1, 1));
        assert_eq!(tiny.terminal_height, 1.0);
        let zero = fit_grid(400.0, 400.0, 0.0, 0.0, 0.0);
        assert_eq!((zero.columns, zero.rows), (1, 1));
    }

    #[test]
    fn printable_controls_navigation_and_function_keys_encode_deterministically() {
        let plain = |key: &str, ch: Option<&str>| KeyChord {
            key: key.to_owned(),
            key_char: ch.map(str::to_owned),
            ..KeyChord::default()
        };
        assert_eq!(encode_key(&plain("a", Some("a")), false), Some(vec![b'a']));
        assert_eq!(
            encode_key(&plain("Enter", Some("\r")), false),
            Some(vec![b'\r'])
        );
        assert_eq!(
            encode_key(&plain("Escape", Some("\x1b")), false),
            Some(vec![0x1b])
        );
        assert_eq!(
            encode_key(&plain("Backspace", None), false),
            Some(vec![0x7f])
        );
        assert_eq!(
            encode_key(&plain("Tab", Some("\t")), false),
            Some(vec![b'\t'])
        );
        let mut chord = plain("Tab", Some("\t"));
        chord.shift = true;
        assert_eq!(encode_key(&chord, false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(
            encode_key(&plain("Up", None), false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key(&plain("Up", None), true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(&plain("Home", None), true),
            Some(b"\x1bOH".to_vec())
        );
        assert_eq!(
            encode_key(&plain("Delete", None), false),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode_key(&plain("F5", None), false),
            Some(b"\x1b[15~".to_vec())
        );
        assert_eq!(
            encode_key(&plain("F12", None), false),
            Some(b"\x1b[24~".to_vec())
        );
        assert_eq!(
            encode_key(&plain("中", Some("中")), false),
            Some("中".as_bytes().to_vec())
        );
        assert_eq!(encode_key(&plain("space", None), false), Some(vec![b' ']));
        assert_eq!(
            encode_key(&plain("space", Some(" ")), false),
            Some(vec![b' '])
        );
        assert_eq!(
            encode_key(&plain("space", Some("")), false),
            Some(vec![b' '])
        );
    }

    #[test]
    fn control_alt_and_altgr_have_distinct_semantics() {
        let mut chord = KeyChord::plain("c");
        chord.key_char = Some("c".to_owned());
        chord.ctrl = true;
        assert_eq!(encode_key(&chord, false), Some(vec![0x03]));
        chord.key = "v".to_owned();
        chord.key_char = Some("v".to_owned());
        assert_eq!(encode_key(&chord, false), Some(vec![0x16]));
        chord.ctrl = false;
        chord.alt = true;
        assert_eq!(encode_key(&chord, false), Some(vec![0x1b, b'v']));
        chord.ctrl = true;
        chord.key_char = Some("€".to_owned());
        assert_eq!(encode_key(&chord, false), Some("€".as_bytes().to_vec()));
        chord.shift = true;
        chord.key_char = None;
        chord.key = "up".to_owned();
        assert_eq!(encode_key(&chord, false), None);
        assert_eq!(encode_key(&KeyChord::default(), false), None);
    }

    #[test]
    fn space_sends_ascii_space_and_keeps_control_modifiers() {
        let mut space = KeyChord::plain("space");
        assert_eq!(encode_key(&space, false), Some(vec![b' ']));
        space.ctrl = true;
        assert_eq!(encode_key(&space, false), Some(vec![0]));
        space.ctrl = false;
        space.alt = true;
        assert_eq!(encode_key(&space, false), Some(vec![0x1b, b' ']));
    }

    #[test]
    fn paste_normalizes_newlines_and_brackets_escape_bytes() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(paste_bytes("a\r\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(
            paste_bytes("x\x1b[201~y", true),
            b"\x1b[200~x[201~y\x1b[201~"
        );
        assert_eq!(paste_bytes("", true), b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn wheel_accumulates_subline_pixels_and_clamps_large_steps() {
        let mut accumulator = WheelAccumulator::default();
        assert_eq!(accumulator.push_pixels(10.0, 20.0), 0);
        assert_eq!(accumulator.push_pixels(15.0, 20.0), 1);
        assert_eq!(accumulator.push_pixels(-30.0, 20.0), -1);
        // After the reversal, five pixels remain below one line; one more
        // full line crosses the threshold without losing fractional pixels.
        assert_eq!(accumulator.push_pixels(20.0, 20.0), 0);
        assert_eq!(accumulator.push_pixels(5.0, 20.0), 1);
        assert_eq!(
            accumulator.push_pixels(1.0e9, 20.0),
            MAX_WHEEL_STEPS_PER_EVENT
        );
        assert_eq!(accumulator.push_pixels(f32::NAN, 20.0), 0);
        let mut remainder = 0.0;
        assert_eq!(wheel_lines(&mut remainder, 10.0, 20.0), 0);
        assert_eq!(wheel_lines(&mut remainder, 10.0, 20.0), 1);
    }
}
