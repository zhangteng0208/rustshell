//! Keyboard model for the in-window custom theme color editor.
//!
//! The editor holds navigation state and a read-only snapshot of the theme
//! from when it opened. Color changes mutate the regular `ThemeConfig` and go
//! through the same atomic save and live-recolor path as built-in theme
//! presets, so there is no second unsaved theme document.

use rustshell_settings::ThemeConfig;

pub const THEME_COLOR_COUNT: usize = 20;
pub const THEME_EDITOR_VISIBLE_ROWS: usize = 10;
/// Maximum number of whole-theme snapshots retained in each direction while
/// one editor session is open. Closing the editor discards this history.
pub const THEME_EDITOR_HISTORY_LIMIT: usize = 32;
/// Left/right adjust one channel by this many 8-bit steps. Values clamp to
/// 0..=255; a step that would leave a component unchanged is a no-op.
pub const THEME_COLOR_STEP: i16 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeHistoryAction {
    Undo,
    Redo,
}

impl ThemeHistoryAction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }
}

/// Map a committed-edit history chord while the browser, rather than the hex
/// draft, owns the keyboard. Ctrl+Z undoes; Ctrl+Y and Ctrl+Shift+Z redo.
/// Alt/AltGr and Super combinations stay outside this local editor history.
pub fn theme_history_shortcut(
    character: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    super_key: bool,
) -> Option<ThemeHistoryAction> {
    if !ctrl || alt || super_key {
        return None;
    }
    if character.eq_ignore_ascii_case("z") {
        Some(if shift {
            ThemeHistoryAction::Redo
        } else {
            ThemeHistoryAction::Undo
        })
    } else if character.eq_ignore_ascii_case("y") && !shift {
        Some(ThemeHistoryAction::Redo)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorChannel {
    Red,
    Green,
    Blue,
}

impl ColorChannel {
    pub const ALL: [Self; 3] = [Self::Red, Self::Green, Self::Blue];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "R",
            Self::Green => "G",
            Self::Blue => "B",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Red => 0,
            Self::Green => 1,
            Self::Blue => 2,
        }
    }

    fn adjacent(self, backwards: bool) -> Self {
        let step = if backwards { -1 } else { 1 };
        let next = (self.index() as i32 + step).rem_euclid(Self::ALL.len() as i32) as usize;
        Self::ALL[next]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeColorEditor {
    selected: usize,
    channel: ColorChannel,
    hex_draft: Option<String>,
    hex_error: Option<&'static str>,
    entry_theme: Option<ThemeConfig>,
    undo: Vec<ThemeConfig>,
    redo: Vec<ThemeConfig>,
}

impl Default for ThemeColorEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeColorEditor {
    pub const fn new() -> Self {
        Self {
            selected: 0,
            channel: ColorChannel::Red,
            hex_draft: None,
            hex_error: None,
            entry_theme: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Capture the persisted colors at the moment the subeditor opens. The
    /// snapshot is never updated by edits, so one role can be restored to its
    /// entry color without discarding changes to any other role.
    pub fn with_baseline(theme: &ThemeConfig) -> Self {
        Self {
            entry_theme: Some(theme.clone()),
            ..Self::new()
        }
    }

    pub const fn selected(&self) -> usize {
        self.selected
    }

    pub const fn channel(&self) -> ColorChannel {
        self.channel
    }

    pub fn hex_draft(&self) -> Option<&str> {
        self.hex_draft.as_deref()
    }

    pub const fn hex_error(&self) -> Option<&'static str> {
        self.hex_error
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// Record a committed whole-theme edit after its save and recolor have
    /// succeeded. A new edit abandons the old redo branch. Older entries are
    /// evicted at the fixed limit; the entry baseline used by `R` is separate.
    pub fn record_committed_change(&mut self, previous: ThemeConfig) {
        if self.undo.len() == THEME_EDITOR_HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
    }

    pub fn undo_target(&self) -> Option<&ThemeConfig> {
        self.undo.last()
    }

    pub fn redo_target(&self) -> Option<&ThemeConfig> {
        self.redo.last()
    }

    /// Advance the history cursor after an undo candidate has been durably
    /// saved and applied. `current` is the theme being left behind for redo.
    pub fn confirm_undo(&mut self, current: ThemeConfig) -> bool {
        if self.undo.pop().is_none() {
            return false;
        }
        self.redo.push(current);
        true
    }

    /// Advance the history cursor after a redo candidate has been durably
    /// saved and applied. `current` becomes the next undo target.
    pub fn confirm_redo(&mut self, current: ThemeConfig) -> bool {
        if self.redo.pop().is_none() {
            return false;
        }
        if self.undo.len() == THEME_EDITOR_HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(current);
        true
    }

    /// Restore only the selected role to the captured entry color, using the
    /// same canonical RGB comparison as an explicit hexadecimal submission.
    pub fn reset_selected(&self, theme: &mut ThemeConfig) -> ColorReset {
        let Some(baseline) = &self.entry_theme else {
            return ColorReset::Invalid;
        };
        reset_theme_color(theme, self.selected, baseline)
    }

    /// Open a blank draft for the selected role. Navigation and channel
    /// stepping are suspended by the caller until the draft is submitted or
    /// cancelled, so the target cannot change while text is being entered.
    pub fn begin_hex_input(&mut self) -> bool {
        if self.hex_draft.is_some() {
            return false;
        }
        self.hex_draft = Some(String::new());
        self.hex_error = None;
        true
    }

    pub fn cancel_hex_input(&mut self) -> bool {
        let active = self.hex_draft.take().is_some();
        self.hex_error = None;
        active
    }

    /// Append one character to the active draft. An optional leading `#` and
    /// three or six ASCII hexadecimal digits are accepted. Rejected characters
    /// never alter the draft; the reason stays visible until the next edit.
    pub fn push_hex_char(&mut self, character: char) -> bool {
        let Some(draft) = self.hex_draft.as_mut() else {
            return false;
        };
        if character == '#' {
            if !draft.is_empty() {
                self.hex_error = Some("井号只能出现在开头");
                return false;
            }
            draft.push('#');
            self.hex_error = None;
            return true;
        }
        if !character.is_ascii_hexdigit() {
            self.hex_error = Some("仅可输入 0–9、a–f 或开头的 #");
            return false;
        }
        if draft.strip_prefix('#').unwrap_or(draft).len() >= 6 {
            self.hex_error = Some("十六进制色值最多六位");
            return false;
        }
        draft.push(character.to_ascii_lowercase());
        self.hex_error = None;
        true
    }

    pub fn backspace_hex(&mut self) -> bool {
        let Some(draft) = self.hex_draft.as_mut() else {
            return false;
        };
        let changed = draft.pop().is_some();
        let had_error = self.hex_error.take().is_some();
        changed || had_error
    }

    /// Validate the active draft and write only the selected role. Three
    /// digits expand exactly as when loading a theme; every accepted value is
    /// stored as canonical lowercase `#rrggbb`. Invalid drafts stay open and
    /// leave the theme untouched. Text equal to the stored canonical value is
    /// reported as `Unchanged` so the caller does not write an identical file.
    pub fn submit_hex_input(&mut self, theme: &mut ThemeConfig) -> HexSubmit {
        let Some(draft) = self.hex_draft.as_deref() else {
            return HexSubmit::Invalid("当前没有色值输入");
        };
        let Some(rgb) = parse_rgb(draft) else {
            let reason = "请输入 3 或 6 位十六进制色值";
            self.hex_error = Some(reason);
            return HexSubmit::Invalid(reason);
        };
        let canonical = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        let index = self.selected;
        let Some(slot) = theme_color_mut(theme, index) else {
            return HexSubmit::Invalid("当前颜色角色不可用");
        };
        if *slot == canonical {
            self.hex_draft = None;
            self.hex_error = None;
            HexSubmit::Unchanged(canonical)
        } else {
            *slot = canonical.clone();
            self.hex_draft = None;
            self.hex_error = None;
            HexSubmit::Applied(canonical)
        }
    }

    pub fn move_selection(&mut self, delta: i32) -> bool {
        let count = THEME_COLOR_COUNT as i32;
        let next = (self.selected as i32 + delta).rem_euclid(count) as usize;
        let changed = next != self.selected;
        self.selected = next;
        changed
    }

    pub fn select_first(&mut self) -> bool {
        let changed = self.selected != 0;
        self.selected = 0;
        changed
    }

    pub fn select_last(&mut self) -> bool {
        let next = THEME_COLOR_COUNT - 1;
        let changed = self.selected != next;
        self.selected = next;
        changed
    }

    pub fn cycle_channel(&mut self, backwards: bool) -> bool {
        let next = self.channel.adjacent(backwards);
        let changed = next != self.channel;
        self.channel = next;
        changed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HexSubmit {
    /// Parsed and changed the selected role; the value is canonical lowercase.
    Applied(String),
    /// Parsed as the already stored canonical value; no theme field changed.
    Unchanged(String),
    /// The draft and selection stayed intact and the theme was not changed.
    Invalid(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorReset {
    /// The role differed and now contains the canonical entry color.
    Applied(String),
    /// The role already rendered as the entry color; nothing was written.
    Unchanged(String),
    /// No captured baseline or an unreadable target/entry color; leave intact.
    Invalid,
}

/// Human-readable names for the four special colors and sixteen indexed ANSI
/// entries. Slots stay in `ThemeConfig::palette` order; no colors are renamed
/// or reordered by the editor.
pub const fn color_label(index: usize) -> &'static str {
    match index {
        0 => "前景",
        1 => "背景",
        2 => "光标",
        3 => "选区",
        4 => "ANSI 0",
        5 => "ANSI 1",
        6 => "ANSI 2",
        7 => "ANSI 3",
        8 => "ANSI 4",
        9 => "ANSI 5",
        10 => "ANSI 6",
        11 => "ANSI 7",
        12 => "ANSI 8",
        13 => "ANSI 9",
        14 => "ANSI 10",
        15 => "ANSI 11",
        16 => "ANSI 12",
        17 => "ANSI 13",
        18 => "ANSI 14",
        19 => "ANSI 15",
        _ => "",
    }
}

pub fn theme_color(theme: &ThemeConfig, index: usize) -> Option<&str> {
    match index {
        0 => Some(&theme.foreground),
        1 => Some(&theme.background),
        2 => Some(&theme.cursor),
        3 => Some(&theme.selection),
        4..=19 => theme.palette.get(index - 4).map(String::as_str),
        _ => None,
    }
}

fn theme_color_mut(theme: &mut ThemeConfig, index: usize) -> Option<&mut String> {
    match index {
        0 => Some(&mut theme.foreground),
        1 => Some(&mut theme.background),
        2 => Some(&mut theme.cursor),
        3 => Some(&mut theme.selection),
        4..=19 => theme.palette.get_mut(index - 4),
        _ => None,
    }
}

/// Parse the three- or six-digit hex forms accepted by the settings schema.
/// Editing always writes canonical lowercase `#rrggbb`.
fn parse_rgb(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.is_ascii() || !matches!(digits.len(), 3 | 6) {
        return None;
    }
    let expanded;
    let digits = if digits.len() == 3 {
        expanded = digits
            .chars()
            .map(|digit| format!("{digit}{digit}"))
            .collect::<String>();
        expanded.as_str()
    } else {
        digits
    };
    let mut rgb = [0u8; 3];
    for (slot, output) in rgb.iter_mut().enumerate() {
        *output = u8::from_str_radix(&digits[slot * 2..slot * 2 + 2], 16).ok()?;
    }
    Some(rgb)
}

/// Adjust one RGB component in `theme` and refresh its canonical hex string.
/// Returns false for an unknown color, invalid direction, unreadable color or
/// an adjustment clamped onto the current value. Unrelated roles and the
/// theme's informational name stay intact.
pub fn adjust_theme_color(
    theme: &mut ThemeConfig,
    index: usize,
    channel: ColorChannel,
    direction: i8,
) -> bool {
    if direction == 0 {
        return false;
    }
    let Some(text) = theme_color_mut(theme, index) else {
        return false;
    };
    let Some(mut rgb) = parse_rgb(text) else {
        return false;
    };
    let current = rgb[channel.index()];
    let delta = THEME_COLOR_STEP * i16::from(direction.signum());
    let next = (i16::from(current) + delta).clamp(0, 255) as u8;
    if next == current {
        return false;
    }
    rgb[channel.index()] = next;
    *text = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
    true
}

/// Restore one role in `theme` from the editor's captured `baseline`. RGB
/// equality is compared after parsing, so spelling variants of the same entry
/// color are a no-op. A successful write canonicalizes only that role and
/// preserves the theme name and every other color, including other edits.
pub fn reset_theme_color(
    theme: &mut ThemeConfig,
    index: usize,
    baseline: &ThemeConfig,
) -> ColorReset {
    let Some(entry_rgb) = theme_color(baseline, index).and_then(parse_rgb) else {
        return ColorReset::Invalid;
    };
    let Some(slot) = theme_color_mut(theme, index) else {
        return ColorReset::Invalid;
    };
    let canonical = format!(
        "#{:02x}{:02x}{:02x}",
        entry_rgb[0], entry_rgb[1], entry_rgb[2]
    );
    if parse_rgb(slot) == Some(entry_rgb) {
        return ColorReset::Unchanged(canonical);
    }
    *slot = canonical.clone();
    ColorReset::Applied(canonical)
}

#[cfg(test)]
mod tests {
    use super::{
        adjust_theme_color, color_label, parse_rgb, reset_theme_color, theme_color,
        theme_history_shortcut, ColorChannel, ColorReset, HexSubmit, ThemeColorEditor,
        ThemeHistoryAction, THEME_COLOR_COUNT, THEME_EDITOR_HISTORY_LIMIT,
    };
    use rustshell_settings::{Settings, ThemePreset};

    #[test]
    fn navigation_wraps_all_twenty_roles_and_three_channels() {
        let mut editor = ThemeColorEditor::new();
        assert_eq!(THEME_COLOR_COUNT, 20);
        assert_eq!(editor.selected(), 0);
        assert_eq!(editor.channel(), ColorChannel::Red);
        assert!(!editor.move_selection(0));
        assert!(!editor.move_selection(-(THEME_COLOR_COUNT as i32)));
        assert!(editor.move_selection(-1));
        assert_eq!(editor.selected(), 19);
        assert_eq!(color_label(editor.selected()), "ANSI 15");
        assert!(editor.select_first());
        assert!(!editor.select_first());
        assert!(editor.select_last());
        assert_eq!(editor.selected(), 19);
        assert!(editor.move_selection(1));
        assert_eq!(editor.selected(), 0);
        assert!(editor.cycle_channel(false));
        assert_eq!(editor.channel(), ColorChannel::Green);
        assert!(editor.cycle_channel(false));
        assert_eq!(editor.channel(), ColorChannel::Blue);
        assert!(editor.cycle_channel(false));
        assert_eq!(editor.channel(), ColorChannel::Red);
        assert!(editor.cycle_channel(true));
        assert_eq!(editor.channel(), ColorChannel::Blue);
    }

    #[test]
    fn labels_and_slots_cover_special_colors_and_all_palette_entries() {
        let theme = ThemePreset::Dark.config();
        let labels: Vec<&str> = (0..THEME_COLOR_COUNT).map(color_label).collect();
        assert_eq!(
            &labels[..6],
            ["前景", "背景", "光标", "选区", "ANSI 0", "ANSI 1"]
        );
        assert_eq!(labels[19], "ANSI 15");
        assert!(labels.iter().all(|label| !label.is_empty()));
        for index in 0..THEME_COLOR_COUNT {
            let hex = theme_color(&theme, index).unwrap();
            assert_eq!(hex.len(), 7);
            assert!(parse_rgb(hex).is_some());
        }
        assert_eq!(theme_color(&theme, 0), Some("#f0f0fa"));
        assert_eq!(theme_color(&theme, 4), Some("#17171b"));
        assert_eq!(theme_color(&theme, 19), Some("#ffffff"));
        assert_eq!(theme_color(&theme, THEME_COLOR_COUNT), None);
        assert_eq!(color_label(THEME_COLOR_COUNT), "");
    }

    #[test]
    fn channel_adjustment_is_canonical_bounded_atomic_and_clears_preset_recognition() {
        let mut theme = ThemePreset::Light.config();
        let before = theme.clone();
        assert!(!adjust_theme_color(&mut theme, 0, ColorChannel::Red, 0));
        assert_eq!(theme, before);
        assert!(!adjust_theme_color(&mut theme, 20, ColorChannel::Red, 1));
        assert_eq!(theme, before);
        // Foreground #202631: R goes 0x20 -> 0x30.
        assert!(adjust_theme_color(&mut theme, 0, ColorChannel::Red, 3));
        assert_eq!(theme.foreground, "#302631");
        assert_eq!(theme.background, before.background);
        assert_eq!(theme.cursor, before.cursor);
        assert_eq!(theme.selection, before.selection);
        assert_eq!(theme.palette, before.palette);
        assert_eq!(theme.name, before.name);
        assert_eq!(theme.preset(), None);
        assert!(adjust_theme_color(&mut theme, 0, ColorChannel::Red, -3));
        assert_eq!(
            theme, before,
            "returning exactly to the preset restores recognition"
        );
        assert_eq!(theme.preset(), Some(ThemePreset::Light));

        // Six-digit arithmetic and lower bound: B=0x10 minus step 16 reaches 0.
        theme.background = "#f7f410".to_owned();
        assert!(adjust_theme_color(&mut theme, 1, ColorChannel::Blue, -1));
        assert_eq!(theme.background, "#f7f400");
        assert!(!adjust_theme_color(&mut theme, 1, ColorChannel::Blue, -1));
        // Upper clamp: #ff + 16 -> 255, then no further change.
        theme.cursor = "#f02631".to_owned();
        assert!(adjust_theme_color(&mut theme, 2, ColorChannel::Red, 1));
        assert_eq!(theme.cursor, "#ff2631");
        assert!(!adjust_theme_color(&mut theme, 2, ColorChannel::Red, 1));

        // Palette mutations target only the selected role and pass validation.
        let original = theme.clone();
        assert!(adjust_theme_color(&mut theme, 4, ColorChannel::Green, -1));
        assert_eq!(theme.palette[0], "#342b48");
        assert_ne!(theme.palette[0], original.palette[0]);
        for slot in 1..16 {
            assert_eq!(theme.palette[slot], original.palette[slot]);
        }
        theme.palette[15] = "#100202".to_owned();
        assert!(adjust_theme_color(&mut theme, 19, ColorChannel::Red, -1));
        assert_eq!(theme.palette[15], "#000202");
        let mut settings = Settings::default();
        settings.appearance.theme = theme;
        settings.validate().unwrap();
    }

    #[test]
    fn shorthand_and_prefixed_hex_forms_are_accepted_but_malformed_values_are_inert() {
        assert_eq!(parse_rgb("#abc"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(parse_rgb("00ff7f"), Some([0, 255, 127]));
        assert_eq!(parse_rgb("##112233"), None);
        assert_eq!(parse_rgb("#12"), None);
        let mut theme = ThemePreset::Dark.config();
        theme.foreground = "abc".to_owned();
        assert!(adjust_theme_color(&mut theme, 0, ColorChannel::Blue, -1));
        assert_eq!(theme.foreground, "#aabbbc");
        let before = theme.clone();
        assert!(!adjust_theme_color(&mut theme, 0, ColorChannel::Red, 0));
        theme.foreground = "not-hex".to_owned();
        let invalid = theme.clone();
        assert!(!adjust_theme_color(&mut theme, 0, ColorChannel::Red, 1));
        assert_eq!(theme, invalid);
        assert_eq!(before.foreground, "#aabbbc");
    }

    #[test]
    fn role_reset_uses_the_entry_snapshot_and_preserves_unrelated_edits_and_name() {
        let mut theme = ThemePreset::Dark.config();
        let entry = theme.clone();
        let mut editor = ThemeColorEditor::with_baseline(&theme);
        assert!(editor.select_last());
        theme.palette[15] = "#445566".to_owned();
        theme.foreground = "#010203".to_owned();
        assert_eq!(
            editor.reset_selected(&mut theme),
            ColorReset::Applied("#ffffff".to_owned())
        );
        assert_eq!(theme.palette[15], "#ffffff");
        assert_eq!(theme.foreground, "#010203", "another edited role survives");
        let after_reset = theme.clone();
        assert_eq!(
            editor.reset_selected(&mut theme),
            ColorReset::Unchanged("#ffffff".to_owned())
        );
        assert_eq!(theme, after_reset, "a repeated reset writes nothing");

        editor.select_first();
        assert_eq!(
            editor.reset_selected(&mut theme),
            ColorReset::Applied("#f0f0fa".to_owned())
        );
        assert_eq!(theme, entry, "all roles now match the original preset");
        assert_eq!(theme.preset(), Some(ThemePreset::Dark));

        // A custom entry color is also a valid restore point. The baseline
        // stays at open time even after further edits and does not rename.
        let mut custom = entry;
        custom.name = "Workshop Palette".to_owned();
        custom.foreground = "abc".to_owned();
        let editor = ThemeColorEditor::with_baseline(&custom);
        custom.foreground = "#aabbcc".to_owned();
        assert_eq!(
            editor.reset_selected(&mut custom),
            ColorReset::Unchanged("#aabbcc".to_owned())
        );
        custom.foreground = "#123456".to_owned();
        assert_eq!(
            editor.reset_selected(&mut custom),
            ColorReset::Applied("#aabbcc".to_owned())
        );
        assert_eq!(custom.foreground, "#aabbcc");
        assert_eq!(custom.name, "Workshop Palette");
        assert_eq!(custom.preset(), None);
        let mut settings = Settings::default();
        settings.appearance.theme = custom;
        settings.validate().unwrap();
    }

    #[test]
    fn role_reset_without_capture_or_with_unreadable_colors_is_inert() {
        let mut theme = ThemePreset::Light.config();
        let before = theme.clone();
        let editor = ThemeColorEditor::new();
        theme.foreground = "#010203".to_owned();
        let edited = theme.clone();
        assert_eq!(editor.reset_selected(&mut theme), ColorReset::Invalid);
        assert_eq!(theme, edited, "no baseline means no rollback");
        assert_eq!(
            reset_theme_color(&mut theme, THEME_COLOR_COUNT, &before),
            ColorReset::Invalid
        );
        assert_eq!(theme, edited);
        let mut malformed_baseline = before;
        malformed_baseline.background = "oops".to_owned();
        assert_eq!(
            reset_theme_color(&mut theme, 1, &malformed_baseline),
            ColorReset::Invalid
        );
        assert_eq!(theme.background, edited.background);

        // A valid entry can also repair an unreadable current role. Only that
        // role changes; other fields, including a custom name, stay intact.
        let captured = theme.clone();
        theme.cursor = "broken".to_owned();
        theme.palette[0] = "#010203".to_owned();
        assert_eq!(
            reset_theme_color(&mut theme, 2, &captured),
            ColorReset::Applied(captured.cursor.clone())
        );
        assert_eq!(theme.cursor, captured.cursor);
        assert_eq!(theme.palette[0], "#010203");
        assert_eq!(theme.name, captured.name);
    }

    #[test]
    fn hex_draft_accepts_a_leading_hash_and_six_digits_and_recovers_from_rejected_keys() {
        let mut editor = ThemeColorEditor::new();
        assert!(!editor.push_hex_char('a'));
        assert!(!editor.backspace_hex());
        assert!(!editor.cancel_hex_input());
        assert!(editor.begin_hex_input());
        assert!(!editor.begin_hex_input());
        assert_eq!(editor.hex_draft(), Some(""));
        assert!(!editor.push_hex_char('!'));
        assert_eq!(editor.hex_draft(), Some(""));
        assert!(editor.hex_error().is_some());
        assert!(
            editor.backspace_hex(),
            "backspace can clear an error on an empty draft"
        );
        assert!(editor.hex_error().is_none());

        assert!(editor.push_hex_char('#'));
        assert!(!editor.push_hex_char('#'));
        assert_eq!(editor.hex_error(), Some("井号只能出现在开头"));
        for character in "AbCdEf".chars() {
            assert!(editor.push_hex_char(character));
        }
        assert_eq!(editor.hex_draft(), Some("#abcdef"));
        assert!(!editor.push_hex_char('0'));
        assert_eq!(editor.hex_error(), Some("十六进制色值最多六位"));
        assert_eq!(editor.hex_draft(), Some("#abcdef"));
        assert!(!editor.push_hex_char('g'));
        assert_eq!(editor.hex_error(), Some("仅可输入 0–9、a–f 或开头的 #"));
        assert_eq!(editor.hex_draft(), Some("#abcdef"));
        assert!(editor.backspace_hex());
        assert_eq!(editor.hex_draft(), Some("#abcde"));
        assert!(editor.hex_error().is_none());
        assert!(editor.cancel_hex_input());
        assert_eq!(editor.hex_draft(), None);
        assert!(!editor.cancel_hex_input());
        assert_eq!(editor.selected(), 0);
        assert_eq!(editor.channel(), ColorChannel::Red);
    }

    #[test]
    fn hex_submission_is_atomic_canonical_and_distinguishes_invalid_unchanged_and_applied() {
        let mut editor = ThemeColorEditor::new();
        let mut theme = ThemePreset::Dark.config();
        let before = theme.clone();
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Invalid("当前没有色值输入")
        );
        assert_eq!(theme, before);

        assert!(editor.begin_hex_input());
        for character in "#aB".chars() {
            assert!(editor.push_hex_char(character));
        }
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Invalid("请输入 3 或 6 位十六进制色值")
        );
        assert_eq!(theme, before, "an incomplete draft cannot reach the theme");
        assert_eq!(editor.hex_draft(), Some("#ab"));
        assert!(editor.hex_error().is_some());
        assert!(editor.backspace_hex());
        assert!(editor.hex_error().is_none());
        assert!(editor.push_hex_char('b'));
        assert!(editor.push_hex_char('c'));
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Applied("#aabbcc".to_owned())
        );
        assert_eq!(theme.foreground, "#aabbcc");
        assert_eq!(theme.background, before.background);
        assert_eq!(theme.cursor, before.cursor);
        assert_eq!(theme.selection, before.selection);
        assert_eq!(theme.palette, before.palette);
        assert_eq!(theme.name, before.name);
        assert_eq!(theme.preset(), None);
        assert_eq!(editor.hex_draft(), None);
        assert!(editor.hex_error().is_none());

        let changed = theme.clone();
        assert!(editor.begin_hex_input());
        for character in "AABBCC".chars() {
            assert!(editor.push_hex_char(character));
        }
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Unchanged("#aabbcc".to_owned())
        );
        assert_eq!(theme, changed, "matching canonical input performs no write");
        assert_eq!(editor.hex_draft(), None);

        assert!(editor.begin_hex_input());
        for character in "f0F0Fa".chars() {
            assert!(editor.push_hex_char(character));
        }
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Applied("#f0f0fa".to_owned())
        );
        assert_eq!(
            theme, before,
            "typing the original color restores preset recognition"
        );
        assert_eq!(theme.preset(), Some(ThemePreset::Dark));

        assert!(editor.select_last());
        assert!(editor.begin_hex_input());
        for character in "#010203".chars() {
            assert!(editor.push_hex_char(character));
        }
        assert_eq!(
            editor.submit_hex_input(&mut theme),
            HexSubmit::Applied("#010203".to_owned())
        );
        assert_eq!(theme.palette[15], "#010203");
        for slot in 0..15 {
            assert_eq!(theme.palette[slot], before.palette[slot]);
        }
        assert_eq!(theme.foreground, before.foreground);
        assert_eq!(theme.name, before.name);
        let mut settings = Settings::default();
        settings.appearance.theme = theme;
        settings.validate().unwrap();
    }

    #[test]
    fn history_shortcuts_require_the_editor_chord_and_preserve_altgr_boundaries() {
        use ThemeHistoryAction::{Redo, Undo};
        assert_eq!(
            theme_history_shortcut("z", true, false, false, false),
            Some(Undo)
        );
        assert_eq!(
            theme_history_shortcut("Z", true, true, false, false),
            Some(Redo)
        );
        assert_eq!(
            theme_history_shortcut("y", true, false, false, false),
            Some(Redo)
        );
        assert_eq!(
            theme_history_shortcut("Y", true, true, false, false),
            None,
            "Shift+Y stays outside the documented redo chords"
        );
        for character in ["z", "Z", "y", "Y"] {
            assert_eq!(
                theme_history_shortcut(character, false, false, false, false),
                None
            );
            assert_eq!(
                theme_history_shortcut(character, true, false, true, false),
                None
            );
            assert_eq!(
                theme_history_shortcut(character, true, false, false, true),
                None
            );
            assert_eq!(
                theme_history_shortcut(character, false, true, false, false),
                None
            );
        }
        assert_eq!(theme_history_shortcut("x", true, false, false, false), None);
        assert_eq!(theme_history_shortcut("", true, false, false, false), None);
        assert_eq!(
            theme_history_shortcut("ｚ", true, false, false, false),
            None
        );
    }

    #[test]
    fn whole_theme_history_undoes_redoes_branches_and_restores_every_field() {
        let mut theme = ThemePreset::Dark.config();
        theme.name = "Workshop Palette".to_owned();
        let mut editor = ThemeColorEditor::with_baseline(&theme);
        assert_eq!(editor.undo_depth(), 0);
        assert_eq!(editor.redo_depth(), 0);
        assert!(editor.undo_target().is_none());
        assert!(editor.redo_target().is_none());
        assert!(!editor.confirm_undo(theme.clone()));
        assert!(!editor.confirm_redo(theme.clone()));
        assert_eq!(editor.undo_depth(), 0);
        assert_eq!(editor.redo_depth(), 0);

        let entry = theme.clone();
        assert!(adjust_theme_color(&mut theme, 0, ColorChannel::Red, 1));
        let first = theme.clone();
        assert_eq!(first.foreground, "#fff0fa");
        editor.record_committed_change(entry.clone());
        assert_eq!(editor.undo_depth(), 1);
        assert_eq!(editor.redo_depth(), 0);

        assert!(adjust_theme_color(&mut theme, 19, ColorChannel::Blue, -1));
        let second = theme.clone();
        assert_eq!(second.palette[15], "#ffffef");
        assert_eq!(second.foreground, first.foreground);
        editor.record_committed_change(first.clone());
        assert_eq!(editor.undo_depth(), 2);
        assert_eq!(editor.undo_target(), Some(&first));

        // Undo: B is the newest undo target, then A. Each step leaves the
        // state being departed on the redo stack.
        theme = editor.undo_target().unwrap().clone();
        assert_eq!(theme, first);
        assert!(editor.confirm_undo(second.clone()));
        assert_eq!((editor.undo_depth(), editor.redo_depth()), (1, 1));
        theme = editor.undo_target().unwrap().clone();
        assert_eq!(theme, entry);
        assert!(editor.confirm_undo(first.clone()));
        assert_eq!((editor.undo_depth(), editor.redo_depth()), (0, 2));
        assert!(editor.undo_target().is_none());
        assert_eq!(editor.redo_target(), Some(&first));

        // Redo first returns B, then the second redo returns C. Both
        // directions restore the complete snapshot, not just one color.
        theme = editor.redo_target().unwrap().clone();
        assert_eq!(theme, first);
        assert!(editor.confirm_redo(entry.clone()));
        assert_eq!((editor.undo_depth(), editor.redo_depth()), (1, 1));
        theme = editor.redo_target().unwrap().clone();
        assert_eq!(theme, second);
        assert!(editor.confirm_redo(first.clone()));
        assert_eq!((editor.undo_depth(), editor.redo_depth()), (2, 0));
        assert_eq!(theme, second, "redo restored foreground and the ANSI edit");
        assert_eq!(theme.name, first.name);
        assert_eq!(theme.cursor, entry.cursor);
        assert_eq!(theme.selection, entry.selection);
        assert_eq!(theme.background, entry.background);
        assert_eq!(theme.preset(), None);

        // Undo the ANSI edit, then branch from the first state. A committed
        // edit clears the abandoned redo branch; the old second state is gone.
        theme = editor.undo_target().unwrap().clone();
        assert!(editor.confirm_undo(second.clone()));
        assert_eq!(editor.redo_depth(), 1);
        let before_branch = theme.clone();
        assert!(adjust_theme_color(&mut theme, 1, ColorChannel::Blue, 1));
        let branch = theme.clone();
        assert_eq!(branch.background, "#000010");
        assert_eq!(branch.foreground, first.foreground);
        editor.record_committed_change(before_branch);
        assert_eq!(editor.redo_depth(), 0);
        assert!(editor.redo_target().is_none());
        assert_eq!(editor.undo_depth(), 2);
        assert_eq!(editor.undo_target(), Some(&first));
        theme = editor.undo_target().unwrap().clone();
        assert!(editor.confirm_undo(branch.clone()));
        assert_eq!(theme, first);
        assert_eq!(editor.redo_target(), Some(&branch));

        let mut settings = Settings::default();
        settings.appearance.theme = branch;
        settings.validate().unwrap();
    }

    #[test]
    fn history_keeps_the_newest_entries_at_its_limit_and_does_not_replace_the_baseline() {
        let initial = ThemePreset::Dark.config();
        let mut editor = ThemeColorEditor::with_baseline(&initial);
        for i in 0..THEME_EDITOR_HISTORY_LIMIT + 5 {
            let mut previous = initial.clone();
            previous.name = format!("state {i}");
            previous.foreground = format!("#{i:02x}0000");
            editor.record_committed_change(previous);
        }
        assert_eq!(editor.undo_depth(), THEME_EDITOR_HISTORY_LIMIT);
        assert_eq!(editor.redo_depth(), 0);
        let mut current = initial.clone();
        current.name = "state 37".to_owned();
        current.foreground = "#250000".to_owned();
        for i in (5..THEME_EDITOR_HISTORY_LIMIT + 5).rev() {
            let expected = editor.undo_target().unwrap().clone();
            assert_eq!(expected.name, format!("state {i}"));
            assert_eq!(expected.foreground, format!("#{i:02x}0000"));
            assert!(editor.confirm_undo(current.clone()));
            current = expected;
        }
        assert!(editor.undo_target().is_none());
        assert_eq!(editor.redo_depth(), THEME_EDITOR_HISTORY_LIMIT);
        assert!(!editor.confirm_undo(initial.clone()));
        for i in 6..THEME_EDITOR_HISTORY_LIMIT + 6 {
            let expected = editor.redo_target().unwrap().clone();
            assert_eq!(expected.name, format!("state {i}"));
            assert_eq!(expected.foreground, format!("#{i:02x}0000"));
            assert!(editor.confirm_redo(current.clone()));
            current = expected;
            assert!(current.preset().is_none());
        }
        assert_eq!(current.name, "state 37");
        assert!(editor.redo_target().is_none());
        assert_eq!(editor.undo_depth(), THEME_EDITOR_HISTORY_LIMIT);

        // R compares against the captured entry, never against a history
        // cursor. Returning every color still restores preset recognition.
        let mut theme = initial.clone();
        theme.foreground = "#123456".to_owned();
        assert_eq!(
            editor.reset_selected(&mut theme),
            ColorReset::Applied("#f0f0fa".to_owned())
        );
        assert_eq!(theme, initial);
        assert_eq!(theme.preset(), Some(ThemePreset::Dark));
    }
}
