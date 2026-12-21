//! State and pure edit operations for the in-window settings sheet.
//!
//! Rendering and persistence stay in `render` and `App`; this module owns the
//! keyboard model so it can be tested without creating a window or touching
//! the user's configuration file.

use rustshell_settings::{
    CursorStyle, Settings, ThemeConfig, ThemePreset, DEFAULT_FONT_SIZE, MAX_FONT_SIZE,
    MAX_SCROLLBACK_LINES, MIN_FONT_SIZE,
};

use crate::theme_editor::ThemeColorEditor;

/// Number of interactive rows in the sheet. The renderer has a matching match
/// on `settings_row_label` / `settings_row_value`.
pub const SETTINGS_ROW_COUNT: usize = 12;
/// One left/right adjustment changes the retained-history cap by this many
/// lines. The cap remains a numeric setting; Enter/Space stays inert on it.
pub const SCROLLBACK_STEP_LINES: usize = 1_000;
pub const SETTINGS_DEFAULT_STATUS: &str = "更改即时保存";

/// Semantic actions for the window-level type-size shortcuts. Increasing or
/// decreasing changes one point; reset returns to the default, not to the
/// value that happened to be loaded at startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontZoom {
    Increase,
    Decrease,
    Reset,
}

#[derive(Debug)]
pub struct SettingsPanel {
    pub open: bool,
    pub selected: usize,
    pub status: String,
    pub failed: bool,
    /// Present only while the custom-color subeditor is on top of this sheet.
    pub theme_editor: Option<ThemeColorEditor>,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self {
            open: false,
            selected: 0,
            status: SETTINGS_DEFAULT_STATUS.to_owned(),
            failed: false,
            theme_editor: None,
        }
    }
}

impl SettingsPanel {
    pub fn open(&mut self) {
        self.open = true;
        self.status = SETTINGS_DEFAULT_STATUS.to_owned();
        self.failed = false;
        self.theme_editor = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.theme_editor = None;
    }

    pub fn open_theme_editor(&mut self, theme: &ThemeConfig) {
        self.theme_editor = Some(ThemeColorEditor::with_baseline(theme));
        self.status = SETTINGS_DEFAULT_STATUS.to_owned();
        self.failed = false;
    }

    pub fn close_theme_editor(&mut self) -> bool {
        self.theme_editor.take().is_some()
    }

    pub fn move_selection(&mut self, delta: i32) {
        let count = SETTINGS_ROW_COUNT as i32;
        self.selected = (self.selected as i32 + delta).rem_euclid(count) as usize;
    }

    pub fn select_first(&mut self) {
        self.selected = 0;
    }

    pub fn select_last(&mut self) {
        self.selected = SETTINGS_ROW_COUNT - 1;
    }

    pub fn set_saved(&mut self) {
        self.status.clear();
        self.status.push_str("已保存");
        self.failed = false;
    }

    pub fn set_error(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.failed = true;
    }
}

pub fn settings_row_label(row: usize) -> &'static str {
    match row {
        0 => "字号",
        1 => "行高",
        2 => "内边距",
        3 => "光标样式",
        4 => "选中即复制",
        5 => "光标闪烁",
        6 => "回滚缓冲",
        7 => "字体",
        8 => "配色",
        9 => "右键粘贴",
        10 => "导入 WT 配置",
        11 => "自定义颜色",
        _ => "",
    }
}

pub fn settings_row_value(settings: &Settings, row: usize) -> String {
    let appearance = &settings.appearance;
    match row {
        0 => format!("{} pt", compact_decimal(appearance.font_size)),
        1 => format!("{:.2} ×", appearance.line_height),
        2 => format!("{} px", compact_decimal(appearance.padding)),
        3 => match settings.terminal.cursor_style {
            CursorStyle::Block => "块",
            CursorStyle::Beam => "细线",
            CursorStyle::Underline => "下划线",
        }
        .to_owned(),
        4 => {
            if settings.terminal.copy_on_select {
                "开"
            } else {
                "关"
            }
        }
        .to_owned(),
        5 => {
            if settings.terminal.cursor_blink {
                "开"
            } else {
                "关"
            }
        }
        .to_owned(),
        6 => format!("{} 行", group_thousands(settings.terminal.scrollback)),
        7 => appearance.font_family.clone(),
        8 => match appearance.theme.preset() {
            Some(ThemePreset::Dark) => "暗色",
            Some(ThemePreset::Light) => "亮色",
            Some(ThemePreset::HighContrast) => "高对比",
            None => "自定义",
        }
        .to_owned(),
        9 => {
            if settings.terminal.right_click_paste {
                "开"
            } else {
                "关"
            }
        }
        .to_owned(),
        10 => "Enter 预览".to_owned(),
        11 => "Enter 编辑".to_owned(),
        _ => String::new(),
    }
}

/// Apply a left/right adjustment to one row. Returns `true` only when the
/// value actually changed, so hitting a numeric bound does not rewrite disk.
pub fn adjust_setting(settings: &mut Settings, row: usize, direction: i8) -> bool {
    if direction == 0 {
        return false;
    }
    let appearance = &mut settings.appearance;
    match row {
        0 => adjust_decimal(
            &mut appearance.font_size,
            f32::from(direction),
            MIN_FONT_SIZE,
            MAX_FONT_SIZE,
        ),
        1 => adjust_decimal(
            &mut appearance.line_height,
            f32::from(direction) * 0.05,
            1.0,
            3.0,
        ),
        2 => adjust_decimal(&mut appearance.padding, f32::from(direction), 0.0, 64.0),
        3 => {
            let styles = [
                CursorStyle::Block,
                CursorStyle::Beam,
                CursorStyle::Underline,
            ];
            let current = styles
                .iter()
                .position(|style| *style == settings.terminal.cursor_style)
                .unwrap_or(0) as i32;
            let next = (current + i32::from(direction)).rem_euclid(styles.len() as i32);
            let next = styles[next as usize];
            let changed = settings.terminal.cursor_style != next;
            settings.terminal.cursor_style = next;
            changed
        }
        4 => {
            settings.terminal.copy_on_select = !settings.terminal.copy_on_select;
            true
        }
        5 => {
            settings.terminal.cursor_blink = !settings.terminal.cursor_blink;
            true
        }
        6 => {
            let current = settings.terminal.scrollback;
            let next = if direction > 0 {
                current
                    .saturating_add(SCROLLBACK_STEP_LINES)
                    .min(MAX_SCROLLBACK_LINES)
            } else {
                current.saturating_sub(SCROLLBACK_STEP_LINES)
            };
            let changed = next != current;
            settings.terminal.scrollback = next;
            changed
        }
        9 => {
            settings.terminal.right_click_paste = !settings.terminal.right_click_paste;
            true
        }
        _ => false,
    }
}

/// Change only the type size. Callers persist and rebuild through the same
/// transaction as the settings sheet when the window is available.
pub fn zoom_font(settings: &mut Settings, action: FontZoom) -> bool {
    match action {
        FontZoom::Increase => adjust_setting(settings, 0, 1),
        FontZoom::Decrease => adjust_setting(settings, 0, -1),
        FontZoom::Reset => {
            if (settings.appearance.font_size - DEFAULT_FONT_SIZE).abs() < 0.000_1 {
                false
            } else {
                settings.appearance.font_size = DEFAULT_FONT_SIZE;
                true
            }
        }
    }
}

/// Cycle through installed monospaced families without changing other
/// appearance settings. A configured family absent from the current font
/// database enters the installed list at its corresponding end instead of
/// silently selecting nothing. There is no disk write when the choice repeats.
pub fn adjust_font_family(settings: &mut Settings, installed: &[String], direction: i8) -> bool {
    if direction == 0 || installed.is_empty() {
        return false;
    }
    let current = settings.appearance.font_family.as_str();
    let next = match installed.iter().position(|family| family == current) {
        Some(index) => {
            let step = i32::from(direction.signum());
            let next = (index as i32 + step).rem_euclid(installed.len() as i32) as usize;
            installed[next].as_str()
        }
        None if direction > 0 => installed[0].as_str(),
        None => installed[installed.len() - 1].as_str(),
    };
    if next == current {
        return false;
    }
    settings.appearance.font_family = next.to_owned();
    true
}

/// Cycle the complete built-in color scheme. Custom colors are recognized by
/// their full content rather than by name and enter at the corresponding end
/// of the built-in ring; no disk write occurs when the choice repeats.
pub fn adjust_theme_preset(settings: &mut Settings, direction: i8) -> bool {
    if direction == 0 {
        return false;
    }
    let count = ThemePreset::ALL.len() as i32;
    let current = settings
        .appearance
        .theme
        .preset()
        .and_then(|selected| ThemePreset::ALL.iter().position(|item| *item == selected));
    let next = match current {
        Some(index) => (index as i32 + i32::from(direction.signum()) + count) % count,
        None if direction > 0 => 0,
        None => count - 1,
    };
    let next = ThemePreset::ALL[next as usize];
    if settings.appearance.theme.preset() == Some(next) {
        return false;
    }
    settings.appearance.theme = next.config();
    true
}

/// Enter/Space activates discrete choices. Numeric rows keep filtering-style
/// semantics and are adjusted only with the arrow keys.
pub fn activate_setting(settings: &mut Settings, row: usize) -> bool {
    match row {
        3..=5 | 9 => adjust_setting(settings, row, 1),
        8 => adjust_theme_preset(settings, 1),
        _ => false,
    }
}

fn adjust_decimal(value: &mut f32, delta: f32, min: f32, max: f32) -> bool {
    let next = ((*value + delta).clamp(min, max) * 100.0).round() / 100.0;
    if (next - *value).abs() < 0.000_1 {
        return false;
    }
    *value = next;
    true
}

fn compact_decimal(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 0.000_1 {
        format!("{rounded:.0}")
    } else {
        let text = format!("{rounded:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn group_thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::{
        activate_setting, adjust_font_family, adjust_setting, adjust_theme_preset,
        settings_row_label, settings_row_value, zoom_font, FontZoom, SettingsPanel,
        SCROLLBACK_STEP_LINES, SETTINGS_DEFAULT_STATUS, SETTINGS_ROW_COUNT,
    };
    use rustshell_settings::{CursorStyle, Settings, ThemePreset, MAX_SCROLLBACK_LINES};

    #[test]
    fn rows_have_labels_and_readable_values() {
        let mut settings = Settings::default();
        assert_eq!(settings_row_label(0), "字号");
        assert_eq!(settings_row_value(&settings, 0), "15 pt");
        assert_eq!(settings_row_value(&settings, 1), "1.34 ×");
        assert_eq!(settings_row_value(&settings, 2), "10 px");
        assert_eq!(settings_row_value(&settings, 3), "块");
        assert_eq!(settings_row_value(&settings, 4), "关");
        assert_eq!(settings_row_label(5), "光标闪烁");
        assert_eq!(settings_row_value(&settings, 5), "关");
        assert_eq!(settings_row_label(6), "回滚缓冲");
        assert_eq!(settings_row_value(&settings, 6), "10,000 行");
        assert_eq!(settings_row_label(7), "字体");
        assert_eq!(
            settings_row_value(&settings, 7),
            settings.appearance.font_family
        );
        assert_eq!(settings_row_label(8), "配色");
        assert_eq!(settings_row_value(&settings, 8), "暗色");
        assert_eq!(settings_row_label(9), "右键粘贴");
        assert_eq!(settings_row_value(&settings, 9), "关");
        assert_eq!(settings_row_label(10), "导入 WT 配置");
        assert_eq!(settings_row_value(&settings, 10), "Enter 预览");
        assert_eq!(settings_row_label(11), "自定义颜色");
        assert_eq!(settings_row_value(&settings, 11), "Enter 编辑");
        assert!(!activate_setting(&mut settings, 10));
        assert!(!activate_setting(&mut settings, 11));
        settings.appearance.font_size = 15.5;
        settings.appearance.line_height = 1.5;
        assert_eq!(settings_row_value(&settings, 0), "15.5 pt");
        assert_eq!(settings_row_value(&settings, 1), "1.50 ×");
        for row in SETTINGS_ROW_COUNT..SETTINGS_ROW_COUNT + 3 {
            assert_eq!(settings_row_label(row), "");
            assert_eq!(settings_row_value(&settings, row), "");
        }
    }

    #[test]
    fn numeric_adjustments_are_bounded_and_quantized() {
        let mut settings = Settings::default();
        assert!(adjust_setting(&mut settings, 0, 1));
        assert_eq!(settings.appearance.font_size, 16.0);
        settings.appearance.font_size = 96.0;
        assert!(!adjust_setting(&mut settings, 0, 1));
        assert_eq!(settings.appearance.font_size, 96.0);
        assert!(adjust_setting(&mut settings, 0, -1));
        assert_eq!(settings.appearance.font_size, 95.0);

        settings.appearance.line_height = 1.0;
        assert!(!adjust_setting(&mut settings, 1, -1));
        assert!(adjust_setting(&mut settings, 1, 1));
        assert_eq!(settings.appearance.line_height, 1.05);
        settings.appearance.line_height = 2.98;
        assert!(adjust_setting(&mut settings, 1, 1));
        assert_eq!(settings.appearance.line_height, 3.0);
        assert!(!adjust_setting(&mut settings, 1, 1));

        settings.appearance.padding = 64.0;
        assert!(!adjust_setting(&mut settings, 2, 1));
        assert!(adjust_setting(&mut settings, 2, -1));
        assert_eq!(settings.appearance.padding, 63.0);
        assert!(!adjust_setting(&mut settings, 0, 0));
        assert!(!adjust_setting(&mut settings, 99, 1));

        assert_eq!(settings.terminal.scrollback, 10_000);
        assert!(adjust_setting(&mut settings, 6, 1));
        assert_eq!(settings.terminal.scrollback, 10_000 + SCROLLBACK_STEP_LINES);
        assert!(adjust_setting(&mut settings, 6, -1));
        assert_eq!(settings.terminal.scrollback, 10_000);
        settings.terminal.scrollback = 250;
        assert!(adjust_setting(&mut settings, 6, -1));
        assert_eq!(settings.terminal.scrollback, 0);
        assert!(!adjust_setting(&mut settings, 6, -1));
        settings.terminal.scrollback = 999_500;
        assert!(adjust_setting(&mut settings, 6, 1));
        assert_eq!(settings.terminal.scrollback, MAX_SCROLLBACK_LINES);
        assert!(!adjust_setting(&mut settings, 6, 1));
        assert!(adjust_setting(&mut settings, 6, -1));
        assert_eq!(settings.terminal.scrollback, 999_000);
        assert_eq!(settings_row_value(&settings, 6), "999,000 行");
    }

    #[test]
    fn font_zoom_is_one_point_bounded_and_resets_only_the_type_size() {
        let defaults = Settings::default();
        let mut settings = defaults.clone();
        assert!(!zoom_font(&mut settings, FontZoom::Reset));
        assert_eq!(settings, defaults);
        assert!(zoom_font(&mut settings, FontZoom::Increase));
        let mut expected = defaults.clone();
        expected.appearance.font_size = 16.0;
        assert_eq!(settings, expected);
        assert!(zoom_font(&mut settings, FontZoom::Decrease));
        assert_eq!(settings, defaults);
        assert!(zoom_font(&mut settings, FontZoom::Decrease));
        expected.appearance.font_size = 14.0;
        assert_eq!(settings, expected);
        assert!(zoom_font(&mut settings, FontZoom::Reset));
        assert_eq!(settings, defaults);

        // Preserve fractional sizes while stepping, and never drift into an
        // unrelated setting when crossing a bound or resetting.
        settings.appearance.font_size = 15.5;
        settings.appearance.line_height = 1.47;
        settings.terminal.copy_on_select = true;
        let before = settings.clone();
        assert!(zoom_font(&mut settings, FontZoom::Increase));
        let mut expected = before.clone();
        expected.appearance.font_size = 16.5;
        assert_eq!(settings, expected);
        assert!(zoom_font(&mut settings, FontZoom::Reset));
        expected.appearance.font_size = 15.0;
        assert_eq!(settings, expected);
        assert!(!zoom_font(&mut settings, FontZoom::Reset));

        settings.appearance.font_size = 6.0;
        assert!(!zoom_font(&mut settings, FontZoom::Decrease));
        assert_eq!(settings.appearance.font_size, 6.0);
        assert!(zoom_font(&mut settings, FontZoom::Increase));
        assert_eq!(settings.appearance.font_size, 7.0);
        settings.appearance.font_size = 96.0;
        assert!(!zoom_font(&mut settings, FontZoom::Increase));
        assert_eq!(settings.appearance.font_size, 96.0);
        assert!(zoom_font(&mut settings, FontZoom::Reset));
        settings.validate().unwrap();
    }

    #[test]
    fn discrete_rows_wrap_cycle_and_toggle_but_numeric_enter_is_inert() {
        let mut settings = Settings::default();
        assert!(!activate_setting(&mut settings, 0));
        assert_eq!(settings.appearance.font_size, 15.0);
        assert!(adjust_setting(&mut settings, 3, 1));
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Beam);
        assert!(adjust_setting(&mut settings, 3, 1));
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Underline);
        assert!(adjust_setting(&mut settings, 3, 1));
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Block);
        assert!(adjust_setting(&mut settings, 3, -1));
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Underline);
        assert!(activate_setting(&mut settings, 4));
        assert!(settings.terminal.copy_on_select);
        assert!(adjust_setting(&mut settings, 4, -1));
        assert!(!settings.terminal.copy_on_select);
        assert!(activate_setting(&mut settings, 5));
        assert!(settings.terminal.cursor_blink);
        assert_eq!(settings_row_value(&settings, 5), "开");
        assert!(adjust_setting(&mut settings, 5, -1));
        assert!(!settings.terminal.cursor_blink);
        settings.terminal.scrollback = 10_000;
        assert!(!activate_setting(&mut settings, 6));
        assert_eq!(settings.terminal.scrollback, 10_000);
        assert!(!activate_setting(&mut settings, 99));

        // Clipboard paste remains opt-in: arrows and Enter share one toggle,
        // and the setting never alters clipboard-copy or theme state.
        assert!(!settings.terminal.right_click_paste);
        assert!(adjust_setting(&mut settings, 4, 1));
        assert!(settings.terminal.copy_on_select);
        assert!(!activate_setting(&mut settings, 7));
        assert_eq!(settings_row_value(&settings, 9), "关");
        assert!(adjust_setting(&mut settings, 9, 1));
        assert!(settings.terminal.right_click_paste);
        assert_eq!(settings_row_value(&settings, 9), "开");
        assert!(
            adjust_setting(&mut settings, 9, -2),
            "any nonzero direction toggles once"
        );
        assert!(!settings.terminal.right_click_paste);
        assert!(activate_setting(&mut settings, 9));
        assert!(settings.terminal.right_click_paste);
        assert_eq!(settings_row_value(&settings, 9), "开");
        assert!(settings.terminal.copy_on_select);
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Dark));
    }

    #[test]
    fn font_family_cycles_installed_monospace_names_and_handles_missing_default() {
        let mut settings = Settings::default();
        let installed = vec![
            "Cascadia Code".to_owned(),
            "Consolas".to_owned(),
            "Maple Mono NF CN".to_owned(),
        ];
        settings.appearance.font_family = "Configured Fallback".to_owned();
        assert!(!adjust_font_family(&mut settings, &installed, 0));
        assert_eq!(settings.appearance.font_family, "Configured Fallback");
        assert!(adjust_font_family(&mut settings, &installed, 1));
        assert_eq!(settings.appearance.font_family, "Cascadia Code");
        assert!(adjust_font_family(&mut settings, &installed, -1));
        assert_eq!(settings.appearance.font_family, "Maple Mono NF CN");
        assert!(adjust_font_family(&mut settings, &installed, -1));
        assert_eq!(settings.appearance.font_family, "Consolas");
        assert!(adjust_font_family(&mut settings, &installed, 1));
        assert_eq!(settings.appearance.font_family, "Maple Mono NF CN");
        assert_eq!(settings_row_value(&settings, 7), "Maple Mono NF CN");
        assert!(!activate_setting(&mut settings, 7));
        assert_eq!(settings.appearance.font_family, "Maple Mono NF CN");

        settings.appearance.font_family = "Consolas".to_owned();
        assert!(!adjust_font_family(&mut settings, &[], 1));
        assert!(!adjust_font_family(&mut settings, &[], -1));
        assert_eq!(settings.appearance.font_family, "Consolas");
        let only = vec!["Consolas".to_owned()];
        assert!(!adjust_font_family(&mut settings, &only, 1));
        assert!(!adjust_font_family(&mut settings, &only, -1));
        assert_eq!(settings.appearance.font_family, "Consolas");
        settings.appearance.font_family = "Missing".to_owned();
        assert!(adjust_font_family(&mut settings, &only, -1));
        assert_eq!(settings.appearance.font_family, "Consolas");
        let unrelated = vec!["Courier New".to_owned(), "Lucida Console".to_owned()];
        settings.appearance.font_family = "Missing".to_owned();
        assert!(adjust_font_family(&mut settings, &unrelated, -1));
        assert_eq!(settings.appearance.font_family, "Lucida Console");
    }

    #[test]
    fn theme_preset_cycles_all_builtin_colors_and_recovers_from_custom_at_each_end() {
        let mut settings = Settings::default();
        let original_font = settings.appearance.font_family.clone();
        assert!(!adjust_theme_preset(&mut settings, 0));
        assert!(adjust_theme_preset(&mut settings, 1));
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Light));
        assert_eq!(settings_row_value(&settings, 8), "亮色");
        assert!(adjust_theme_preset(&mut settings, -1));
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Dark));
        assert!(adjust_theme_preset(&mut settings, 2));
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Light));
        assert_eq!(settings_row_value(&settings, 8), "亮色");
        assert!(activate_setting(&mut settings, 8));
        assert_eq!(
            settings.appearance.theme.preset(),
            Some(ThemePreset::HighContrast)
        );
        assert_eq!(settings_row_value(&settings, 8), "高对比");
        assert!(adjust_theme_preset(&mut settings, 1));
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Dark));
        settings.validate().unwrap();
        assert_eq!(settings.appearance.font_family, original_font);

        // Same name with altered custom colors is not a built-in preset.
        let mut custom = ThemePreset::Dark.config();
        custom.name = "my-custom-name".into();
        custom.background = "#102030".into();
        settings.appearance.theme = custom.clone();
        assert_eq!(settings_row_value(&settings, 8), "自定义");
        assert!(!activate_setting(&mut settings, 7));
        assert_eq!(settings.appearance.theme, custom);
        assert!(adjust_theme_preset(&mut settings, 1));
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Dark));
        settings.appearance.theme = custom.clone();
        assert!(adjust_theme_preset(&mut settings, -1));
        assert_eq!(
            settings.appearance.theme.preset(),
            Some(ThemePreset::HighContrast)
        );
    }

    #[test]
    fn panel_selection_wraps_and_status_tracks_failure_and_save() {
        let mut panel = SettingsPanel::default();
        assert!(!panel.open);
        panel.open();
        assert!(panel.open);
        panel.move_selection(-1);
        assert_eq!(panel.selected, SETTINGS_ROW_COUNT - 1);
        panel.move_selection(1);
        assert_eq!(panel.selected, 0);
        panel.select_last();
        assert_eq!(panel.selected, SETTINGS_ROW_COUNT - 1);
        panel.select_first();
        assert_eq!(panel.selected, 0);
        panel.set_error("disk full");
        assert!(panel.failed);
        assert_eq!(panel.status, "disk full");
        panel.set_saved();
        assert!(!panel.failed);
        assert_eq!(panel.status, "已保存");
        let theme = Settings::default().appearance.theme;
        panel.open_theme_editor(&theme);
        assert_eq!(panel.status, SETTINGS_DEFAULT_STATUS);
        assert!(panel.theme_editor.is_some());
        panel.close();
        assert!(!panel.open);
        assert!(panel.theme_editor.is_none());
        panel.open();
        panel.open_theme_editor(&theme);
        assert!(panel.close_theme_editor());
        assert!(!panel.close_theme_editor());
        assert!(panel.open);
        assert!(panel.theme_editor.is_none());
    }
}
