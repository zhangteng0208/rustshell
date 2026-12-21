//! Keyboard model for the GPUI settings popup.
//!
//! This module deliberately has no window dependency: the same pure edits are
//! used by the native GPUI view and can be tested with isolated temp settings.

use std::path::Path;

use rustshell_settings::{
    CursorStyle, MAX_FONT_SIZE, MAX_SCROLLBACK_LINES, MIN_FONT_SIZE, Settings, ThemePreset,
};

pub const SETTINGS_ROW_COUNT: usize = 10;
pub const SCROLLBACK_STEP_LINES: usize = 1_000;
pub const SETTINGS_DEFAULT_STATUS: &str = "更改即时保存";

#[derive(Debug)]
pub struct SettingsDialog {
    pub open: bool,
    pub selected: usize,
    pub status: String,
    pub failed: bool,
}

impl Default for SettingsDialog {
    fn default() -> Self {
        Self {
            open: false,
            selected: 0,
            status: SETTINGS_DEFAULT_STATUS.to_owned(),
            failed: false,
        }
    }
}

impl SettingsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.selected = self.selected.min(SETTINGS_ROW_COUNT - 1);
        self.status = SETTINGS_DEFAULT_STATUS.to_owned();
        self.failed = false;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn move_selection(&mut self, delta: i32) {
        self.selected =
            (self.selected as i32 + delta).rem_euclid(SETTINGS_ROW_COUNT as i32) as usize;
    }

    pub fn select_first(&mut self) {
        self.selected = 0;
    }

    pub fn select_last(&mut self) {
        self.selected = SETTINGS_ROW_COUNT - 1;
    }

    fn set_saved(&mut self) {
        self.status = "已保存".to_owned();
        self.failed = false;
    }

    fn set_error(&mut self, error: &str) {
        self.status = format!("保存失败，已恢复：{error}");
        self.failed = true;
    }

    /// Apply an arrow-key edit through the same atomic save path. A rejected
    /// save restores the previous complete settings value before returning.
    pub fn adjust(
        &mut self,
        settings: &mut Settings,
        row: usize,
        direction: i8,
        families: &[String],
        path: &Path,
    ) -> Result<bool, String> {
        let changed = match edit_and_save(settings, path, |candidate| {
            adjust_setting(candidate, row, direction, families)
        }) {
            Ok(changed) => changed,
            Err(error) => {
                self.set_error(&error);
                return Err(error);
            }
        };
        if changed {
            self.set_saved();
        }
        Ok(changed)
    }

    /// Enter/Space is meaningful only for discrete rows, matching the old
    /// in-window sheet. Numeric values stay on arrow adjustment.
    pub fn activate(
        &mut self,
        settings: &mut Settings,
        row: usize,
        families: &[String],
        path: &Path,
    ) -> Result<bool, String> {
        let changed = match edit_and_save(settings, path, |candidate| {
            activate_setting(candidate, row, families)
        }) {
            Ok(changed) => changed,
            Err(error) => {
                self.set_error(&error);
                return Err(error);
            }
        };
        if changed {
            self.set_saved();
        }
        Ok(changed)
    }
}

/// Atomically persist a candidate edit. If `Settings::save` fails, the live
/// value is restored even though the in-memory edit was already applied.
pub fn edit_and_save(
    settings: &mut Settings,
    path: &Path,
    edit: impl FnOnce(&mut Settings) -> bool,
) -> Result<bool, String> {
    let previous = settings.clone();
    if !edit(settings) {
        return Ok(false);
    }
    if let Err(error) = settings.save(path) {
        *settings = previous;
        return Err(error.to_string());
    }
    Ok(true)
}

pub fn setting_label(row: usize) -> &'static str {
    match row {
        0 => "字号",
        1 => "行高",
        2 => "内边距",
        3 => "光标样式",
        4 => "选中即复制",
        5 => "光标闪烁",
        6 => "回滚缓冲",
        7 => "字体族",
        8 => "配色",
        9 => "右键粘贴",
        _ => "",
    }
}

pub fn setting_value(settings: &Settings, row: usize, _families: &[String]) -> String {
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
        4 => yes_no(settings.terminal.copy_on_select),
        5 => yes_no(settings.terminal.cursor_blink),
        6 => format!("{} 行", group_thousands(settings.terminal.scrollback)),
        7 => appearance.font_family.clone(),
        8 => match appearance.theme.preset() {
            Some(ThemePreset::Dark) => "暗色",
            Some(ThemePreset::Light) => "亮色",
            Some(ThemePreset::HighContrast) => "高对比",
            None => "自定义",
        }
        .to_owned(),
        9 => yes_no(settings.terminal.right_click_paste),
        _ => String::new(),
    }
}

fn yes_no(value: bool) -> String {
    if value { "开" } else { "关" }.to_owned()
}

pub fn adjust_setting(
    settings: &mut Settings,
    row: usize,
    direction: i8,
    families: &[String],
) -> bool {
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
            let next =
                styles[(current + i32::from(direction)).rem_euclid(styles.len() as i32) as usize];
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
        7 => adjust_font_family(settings, families, direction),
        8 => adjust_theme_preset(settings, direction),
        9 => {
            settings.terminal.right_click_paste = !settings.terminal.right_click_paste;
            true
        }
        _ => false,
    }
}

pub fn activate_setting(settings: &mut Settings, row: usize, families: &[String]) -> bool {
    match row {
        3..=5 | 9 => adjust_setting(settings, row, 1, families),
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
    if rounded.fract().abs() < 0.000_1 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn group_thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut output = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            output.push(',');
        }
        output.push(ch);
    }
    output
}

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

/// Pick a deterministic menu of installed families whose names advertise a
/// fixed-width or code face. The current family is always retained even when
/// its name does not fit that heuristic.
pub fn monospace_candidates(all: &[String], current: &str) -> Vec<String> {
    let mut candidates: Vec<String> = all
        .iter()
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            ["mono", "consolas", "courier", "fixed", "terminal", "code"]
                .iter()
                .any(|token| lower.contains(token))
        })
        .cloned()
        .collect();
    candidates.sort_by(|left, right| {
        left.to_ascii_lowercase()
            .cmp(&right.to_ascii_lowercase())
            .then_with(|| left.cmp(right))
    });
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|name| seen.insert(name.to_ascii_lowercase()));
    if !current.is_empty() && !candidates.iter().any(|name| name == current) {
        candidates.insert(0, current.to_owned());
    }
    if candidates.is_empty() {
        candidates.push("Consolas".to_owned());
    }
    candidates
}

pub fn monospace_candidates_shape(all: &[String], current: &str) -> Vec<String> {
    monospace_candidates(all, current)
}

/// Cycle the full built-in theme by content, not by name: a customized theme
/// enters the ring at its directional end and is never mistaken for a preset.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn families() -> Vec<String> {
        vec![
            "Cascadia Mono".to_owned(),
            "Consolas".to_owned(),
            "Courier New".to_owned(),
        ]
    }

    #[test]
    fn popup_has_ten_rows_with_expected_values() {
        let settings = Settings::default();
        let labels: Vec<&str> = (0..SETTINGS_ROW_COUNT).map(setting_label).collect();
        assert_eq!(
            labels,
            [
                "字号",
                "行高",
                "内边距",
                "光标样式",
                "选中即复制",
                "光标闪烁",
                "回滚缓冲",
                "字体族",
                "配色",
                "右键粘贴"
            ]
        );
        assert_eq!(setting_label(SETTINGS_ROW_COUNT), "");
        assert_eq!(setting_value(&settings, 0, &families()), "15 pt");
        assert_eq!(setting_value(&settings, 1, &families()), "1.34 ×");
        assert_eq!(setting_value(&settings, 2, &families()), "10 px");
        assert_eq!(setting_value(&settings, 3, &families()), "块");
        assert_eq!(setting_value(&settings, 4, &families()), "关");
        assert_eq!(setting_value(&settings, 5, &families()), "关");
        assert_eq!(setting_value(&settings, 6, &families()), "10,000 行");
        assert_eq!(
            setting_value(&settings, 7, &families()),
            settings.appearance.font_family
        );
        assert_eq!(setting_value(&settings, 8, &families()), "暗色");
        assert_eq!(setting_value(&settings, 9, &families()), "关");
        assert_eq!(setting_value(&settings, 10, &families()), "");
    }

    #[test]
    fn selection_wraps_and_open_keeps_last_row_but_resets_status() {
        let mut dialog = SettingsDialog::default();
        assert!(!dialog.open);
        dialog.open();
        assert!(dialog.open);
        dialog.move_selection(-1);
        assert_eq!(dialog.selected, 9);
        dialog.move_selection(1);
        assert_eq!(dialog.selected, 0);
        dialog.select_last();
        assert_eq!(dialog.selected, 9);
        dialog.select_first();
        assert_eq!(dialog.selected, 0);
        dialog.select_last();
        dialog.status = "旧错误".to_owned();
        dialog.failed = true;
        dialog.open();
        assert_eq!(dialog.selected, 9);
        assert_eq!(dialog.status, SETTINGS_DEFAULT_STATUS);
        assert!(!dialog.failed);
        dialog.close();
        assert!(!dialog.open);
    }

    #[test]
    fn adjustments_are_bounded_typed_and_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = Settings::default();
        let fonts = families();
        let mut dialog = SettingsDialog::default();
        dialog.open();
        assert!(dialog.adjust(&mut settings, 0, 1, &fonts, &path).unwrap());
        assert_eq!(settings.appearance.font_size, 16.0);
        assert_eq!(dialog.status, "已保存");
        assert!(dialog.adjust(&mut settings, 1, -1, &fonts, &path).unwrap());
        assert_eq!(setting_value(&settings, 1, &fonts), "1.29 ×");
        assert!(dialog.adjust(&mut settings, 2, 1, &fonts, &path).unwrap());
        assert_eq!(settings.appearance.padding, 11.0);
        assert!(dialog.adjust(&mut settings, 3, 1, &fonts, &path).unwrap());
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Beam);
        assert!(dialog.adjust(&mut settings, 4, -1, &fonts, &path).unwrap());
        assert!(settings.terminal.copy_on_select);
        assert!(dialog.activate(&mut settings, 5, &fonts, &path).unwrap());
        assert!(settings.terminal.cursor_blink);
        assert!(dialog.adjust(&mut settings, 6, -1, &fonts, &path).unwrap());
        assert_eq!(settings.terminal.scrollback, 9_000);
        let before_font = settings.appearance.font_family.clone();
        assert!(dialog.adjust(&mut settings, 7, 1, &fonts, &path).unwrap());
        assert_ne!(settings.appearance.font_family, before_font);
        assert!(dialog.activate(&mut settings, 8, &fonts, &path).unwrap());
        assert_ne!(setting_value(&settings, 8, &fonts), "暗色");
        assert!(dialog.adjust(&mut settings, 9, 1, &fonts, &path).unwrap());
        assert!(settings.terminal.right_click_paste);
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.appearance.font_size, 16.0);
        assert_eq!(loaded.appearance.line_height, 1.29);
        assert_eq!(
            loaded.appearance.font_family,
            settings.appearance.font_family
        );
        assert_eq!(loaded.appearance.theme, settings.appearance.theme);
        assert_eq!(loaded.terminal.cursor_style, CursorStyle::Beam);
        assert!(loaded.terminal.copy_on_select);
        assert!(loaded.terminal.cursor_blink);
        assert_eq!(loaded.terminal.scrollback, 9_000);
        assert!(loaded.terminal.right_click_paste);
        // Numeric rows stay inert on Enter; direction zero is always a no-op.
        assert!(!dialog.activate(&mut settings, 0, &fonts, &path).unwrap());
        assert!(!dialog.adjust(&mut settings, 4, 0, &fonts, &path).unwrap());
        assert!(!dialog.activate(&mut settings, 7, &fonts, &path).unwrap());
    }

    #[test]
    fn numeric_limits_do_not_rewrite_and_failed_save_restores_the_entire_value() {
        let dir = tempfile::tempdir().unwrap();
        let fonts = families();
        let mut settings = Settings::default();
        settings.appearance.font_size = MAX_FONT_SIZE;
        assert!(!adjust_setting(&mut settings, 0, 1, &fonts));
        settings.appearance.font_size = MIN_FONT_SIZE;
        assert!(!adjust_setting(&mut settings, 0, -1, &fonts));
        settings.terminal.scrollback = MAX_SCROLLBACK_LINES;
        assert!(!adjust_setting(&mut settings, 6, 1, &fonts));
        let mut dialog = SettingsDialog::default();
        dialog.open();
        // A regular file used as a parent makes directory creation fail even
        // in an elevated process; no write can reach the intended settings.
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"occupied").unwrap();
        let bad_path = blocker.join("settings.json");
        let before = settings.clone();
        let error = dialog
            .adjust(&mut settings, 9, 1, &fonts, &bad_path)
            .unwrap_err();
        assert!(!error.is_empty());
        assert!(dialog.failed);
        assert!(dialog.status.starts_with("保存失败，已恢复："));
        assert_eq!(
            settings.terminal.right_click_paste,
            before.terminal.right_click_paste
        );
        assert_eq!(settings.appearance.font_size, before.appearance.font_size);
        assert_eq!(std::fs::read(&blocker).unwrap(), b"occupied");
    }

    #[test]
    fn font_menu_filters_names_deterministically_and_keeps_current() {
        let all = vec![
            "Segoe UI".to_owned(),
            "Courier New".to_owned(),
            "Cascadia Mono".to_owned(),
            "consolas".to_owned(),
            "Consolas".to_owned(),
            "My Custom Face".to_owned(),
        ];
        let picked = monospace_candidates(&all, "My Custom Face");
        assert_eq!(
            picked,
            ["My Custom Face", "Cascadia Mono", "Consolas", "Courier New"]
        );
        assert_eq!(
            monospace_candidates(&all, "Consolas"),
            ["Cascadia Mono", "Consolas", "Courier New"]
        );
        assert_eq!(monospace_candidates(&[], ""), ["Consolas"]);
    }
}
