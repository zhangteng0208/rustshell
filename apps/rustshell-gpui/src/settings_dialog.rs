//! Keyboard model for the GPUI settings popup.
//!
//! This module deliberately has no window dependency: the same pure edits are
//! used by the native GPUI view and can be tested with isolated temp settings.

use std::path::Path;

use rustshell_settings::{
    CursorStyle, MAX_FONT_SIZE, MAX_SCROLLBACK_LINES, MIN_FONT_SIZE, Settings, StarshipPreset,
    ThemePreset,
};

pub const SETTINGS_ROW_COUNT: usize = 11;
pub const SCROLLBACK_STEP_LINES: usize = 1_000;
pub const SETTINGS_DEFAULT_STATUS: &str = "更改即时保存";
pub const STARSHIP_SETTING_ROW: usize = 10;

/// Physical setting row indices in their top-to-bottom visual order. The two
/// columns are read left first; keyboard navigation follows the same order.
pub const SETTINGS_VISUAL_ORDER: [usize; SETTINGS_ROW_COUNT] = [0, 1, 2, 7, 8, 3, 4, 5, 9, 6, 10];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsMenu {
    pub row: usize,
    pub highlight: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingOption {
    Cursor(CursorStyle),
    FontFamily(String),
    Theme(ThemePreset),
    Starship(StarshipPreset),
}

impl SettingOption {
    pub fn label(&self) -> &str {
        match self {
            Self::Cursor(CursorStyle::Block) => "块",
            Self::Cursor(CursorStyle::Beam) => "细线",
            Self::Cursor(CursorStyle::Underline) => "下划线",
            Self::FontFamily(family) => family,
            Self::Theme(ThemePreset::Dark) => "暗色",
            Self::Theme(ThemePreset::Light) => "亮色",
            Self::Theme(ThemePreset::HighContrast) => "高对比",
            Self::Starship(preset) => preset.label(),
        }
    }

    pub fn is_current(&self, settings: &Settings) -> bool {
        match self {
            Self::Cursor(style) => settings.terminal.cursor_style == *style,
            Self::FontFamily(family) => settings.appearance.font_family == *family,
            Self::Theme(preset) => settings.appearance.theme.preset() == Some(*preset),
            Self::Starship(preset) => settings.starship.preset == *preset,
        }
    }
}

pub fn is_toggle_row(row: usize) -> bool {
    matches!(row, 4 | 5 | 9)
}

pub fn is_select_row(row: usize) -> bool {
    matches!(row, 3 | 7 | 8 | STARSHIP_SETTING_ROW)
}

pub fn is_stepper_row(row: usize) -> bool {
    matches!(row, 0 | 1 | 2 | 6)
}

pub fn setting_description(row: usize) -> &'static str {
    match row {
        0 => "终端文字的基础尺寸",
        1 => "调整行与行之间的留白",
        2 => "内容与窗口边缘的距离",
        3 => "选择终端光标的外观",
        4 => "高亮文本后立即写入剪贴板",
        5 => "让活动光标以稳定节奏闪烁",
        6 => "保留可向上翻阅的历史输出",
        7 => "选择适合编程的等宽字体",
        8 => "切换终端的完整配色方案",
        9 => "在终端空白处单击右键粘贴",
        10 => "切换提示符配色，新开的 PowerShell 窗格生效",
        _ => "",
    }
}

/// Concrete choices for the three dropdowns. Font rows receive the already
/// filtered installed-face list; no free-form value can be written to disk.
pub fn setting_options(settings: &Settings, row: usize, families: &[String]) -> Vec<SettingOption> {
    match row {
        3 => vec![
            SettingOption::Cursor(CursorStyle::Block),
            SettingOption::Cursor(CursorStyle::Beam),
            SettingOption::Cursor(CursorStyle::Underline),
        ],
        7 => {
            let mut options: Vec<SettingOption> = families
                .iter()
                .cloned()
                .map(SettingOption::FontFamily)
                .collect();
            let current = &settings.appearance.font_family;
            if !current.is_empty() && !options.iter().any(|item| item.label() == current) {
                options.insert(0, SettingOption::FontFamily(current.clone()));
            }
            options
        }
        8 => ThemePreset::ALL
            .into_iter()
            .map(SettingOption::Theme)
            .collect(),
        STARSHIP_SETTING_ROW => StarshipPreset::ALL
            .into_iter()
            .map(SettingOption::Starship)
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Debug)]
pub struct SettingsDialog {
    pub open: bool,
    pub selected: usize,
    pub status: String,
    pub failed: bool,
    pub menu: Option<SettingsMenu>,
}

impl Default for SettingsDialog {
    fn default() -> Self {
        Self {
            open: false,
            selected: 0,
            status: SETTINGS_DEFAULT_STATUS.to_owned(),
            failed: false,
            menu: None,
        }
    }
}

impl SettingsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.menu = None;
        self.selected = self.selected.min(SETTINGS_ROW_COUNT - 1);
        self.status = SETTINGS_DEFAULT_STATUS.to_owned();
        self.failed = false;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.menu = None;
    }

    pub fn move_selection(&mut self, delta: i32) {
        if self.menu.is_some() {
            return;
        }
        let position = SETTINGS_VISUAL_ORDER
            .iter()
            .position(|row| *row == self.selected)
            .unwrap_or(0);
        self.selected = SETTINGS_VISUAL_ORDER
            [(position as i32 + delta).rem_euclid(SETTINGS_ROW_COUNT as i32) as usize];
    }

    pub fn select_first(&mut self) {
        if self.menu.is_none() {
            self.selected = SETTINGS_VISUAL_ORDER[0];
        }
    }

    pub fn select_last(&mut self) {
        if self.menu.is_none() {
            self.selected = SETTINGS_VISUAL_ORDER[SETTINGS_ROW_COUNT - 1];
        }
    }

    /// Open a dropdown on its current value. Clicking the already-open
    /// trigger closes it; numeric and toggle rows never acquire a menu.
    pub fn open_menu(&mut self, settings: &Settings, row: usize, families: &[String]) -> bool {
        if !is_select_row(row) {
            return false;
        }
        if self.menu.is_some_and(|menu| menu.row == row) {
            self.menu = None;
            return false;
        }
        let options = setting_options(settings, row, families);
        if options.is_empty() {
            self.menu = None;
            return false;
        }
        let highlight = options
            .iter()
            .position(|option| option.is_current(settings))
            .unwrap_or(0);
        self.selected = row;
        self.menu = Some(SettingsMenu { row, highlight });
        true
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
    }

    /// Move the dropdown's keyboard highlight without changing the saved
    /// value. Enter/Space commits through `choose`; Escape only closes the
    /// menu and leaves the sheet open.
    pub fn move_menu_highlight(
        &mut self,
        settings: &Settings,
        families: &[String],
        delta: i32,
    ) -> bool {
        let Some(mut menu) = self.menu else {
            return false;
        };
        let count = setting_options(settings, menu.row, families).len();
        if count == 0 {
            self.menu = None;
            return false;
        }
        menu.highlight = (menu.highlight as i32 + delta).rem_euclid(count as i32) as usize;
        self.menu = Some(menu);
        true
    }

    pub fn select_menu_option(
        &mut self,
        settings: &Settings,
        families: &[String],
        index: usize,
    ) -> bool {
        let Some(mut menu) = self.menu else {
            return false;
        };
        let count = setting_options(settings, menu.row, families).len();
        if index >= count {
            return false;
        }
        menu.highlight = index;
        self.menu = Some(menu);
        true
    }

    /// Commit one concrete dropdown choice. Like every other settings edit,
    /// this writes the whole validated document atomically and restores the
    /// complete previous value if persistence fails.
    pub fn choose(
        &mut self,
        settings: &mut Settings,
        row: usize,
        index: usize,
        families: &[String],
        path: &Path,
    ) -> Result<bool, String> {
        let Some(option) = setting_options(settings, row, families)
            .into_iter()
            .nth(index)
        else {
            self.menu = None;
            return Ok(false);
        };
        let changed =
            match edit_and_save(settings, path, |candidate| apply_option(candidate, &option)) {
                Ok(changed) => changed,
                Err(error) => {
                    self.menu = None;
                    self.set_error(&error);
                    return Err(error);
                }
            };
        self.menu = None;
        if changed {
            self.set_saved();
        }
        Ok(changed)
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
        10 => "Starship 提示符",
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
        10 => settings.starship.preset.label().to_owned(),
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
        STARSHIP_SETTING_ROW => adjust_starship_preset(settings, direction),
        _ => false,
    }
}

fn apply_option(settings: &mut Settings, option: &SettingOption) -> bool {
    match option {
        SettingOption::Cursor(style) => {
            if settings.terminal.cursor_style == *style {
                return false;
            }
            settings.terminal.cursor_style = *style;
            true
        }
        SettingOption::FontFamily(family) => {
            if family.is_empty() || settings.appearance.font_family == *family {
                return false;
            }
            settings.appearance.font_family.clone_from(family);
            true
        }
        SettingOption::Theme(preset) => {
            if settings.appearance.theme.preset() == Some(*preset) {
                return false;
            }
            settings.appearance.theme = preset.config();
            true
        }
        SettingOption::Starship(preset) => {
            if settings.starship.preset == *preset {
                return false;
            }
            settings.starship.preset = *preset;
            true
        }
    }
}

pub fn activate_setting(settings: &mut Settings, row: usize, families: &[String]) -> bool {
    match row {
        3..=5 | 9 => adjust_setting(settings, row, 1, families),
        8 => adjust_theme_preset(settings, 1),
        STARSHIP_SETTING_ROW => adjust_starship_preset(settings, 1),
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
            // Font collections also expose private dot-prefixed aliases and
            // vertical-layout '@' faces. They are not useful terminal families;
            // an explicitly configured current face is still kept below.
            if name.starts_with('.') || name.starts_with('@') {
                return name.as_str() == current;
            }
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

pub fn adjust_starship_preset(settings: &mut Settings, direction: i8) -> bool {
    if direction == 0 {
        return false;
    }
    let count = StarshipPreset::ALL.len() as i32;
    let current = StarshipPreset::ALL
        .iter()
        .position(|preset| *preset == settings.starship.preset)
        .unwrap_or(0) as i32;
    let next =
        StarshipPreset::ALL[(current + i32::from(direction.signum())).rem_euclid(count) as usize];
    let changed = settings.starship.preset != next;
    settings.starship.preset = next;
    changed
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
    fn popup_has_eleven_rows_with_expected_values() {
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
                "右键粘贴",
                "Starship 提示符"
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
        assert_eq!(setting_value(&settings, 10, &families()), "原生 · 原配置");
    }

    #[test]
    fn selection_wraps_and_open_keeps_last_row_but_resets_status() {
        let mut dialog = SettingsDialog::default();
        assert!(!dialog.open);
        dialog.open();
        assert!(dialog.open);
        dialog.move_selection(-1);
        assert_eq!(dialog.selected, 10);
        dialog.move_selection(1);
        assert_eq!(dialog.selected, 0);
        dialog.select_last();
        assert_eq!(dialog.selected, 10);
        dialog.select_first();
        assert_eq!(dialog.selected, 0);
        dialog.select_last();
        dialog.status = "旧错误".to_owned();
        dialog.failed = true;
        dialog.open();
        assert_eq!(dialog.selected, 10);
        assert_eq!(dialog.status, SETTINGS_DEFAULT_STATUS);
        assert!(!dialog.failed);
        dialog.close();
        assert!(!dialog.open);
    }

    #[test]
    fn dropdowns_list_concrete_choices_commit_and_rollback_as_one_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let fonts = families();
        let mut settings = Settings::default();
        let mut dialog = SettingsDialog::default();
        dialog.open();

        assert!(!dialog.open_menu(&settings, 0, &fonts));
        assert!(dialog.menu.is_none());
        assert!(dialog.open_menu(&settings, 3, &fonts));
        assert_eq!(
            dialog.menu,
            Some(SettingsMenu {
                row: 3,
                highlight: 0
            })
        );
        assert!(dialog.move_menu_highlight(&settings, &fonts, -1));
        assert_eq!(dialog.menu.unwrap().highlight, 2);
        let along = dialog.selected;
        dialog.move_selection(1);
        assert_eq!(dialog.selected, along);
        assert!(dialog.choose(&mut settings, 3, 2, &fonts, &path).unwrap());
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Underline);
        assert!(dialog.menu.is_none());
        assert_eq!(dialog.status, "已保存");

        assert!(dialog.open_menu(&settings, 3, &fonts));
        let current = setting_options(&settings, 3, &fonts)
            .iter()
            .position(|option| option.is_current(&settings))
            .unwrap();
        assert_eq!(dialog.menu.unwrap().highlight, current);
        assert!(!dialog.open_menu(&settings, 3, &fonts));
        assert!(Settings::load(&path).unwrap().terminal.cursor_style == CursorStyle::Underline);

        assert!(dialog.open_menu(&settings, 8, &fonts));
        assert_eq!(
            setting_options(&settings, 8, &fonts)
                .iter()
                .map(SettingOption::label)
                .collect::<Vec<_>>(),
            ["暗色", "亮色", "高对比"]
        );
        assert!(dialog.choose(&mut settings, 8, 1, &fonts, &path).unwrap());
        assert_eq!(settings.appearance.theme.preset(), Some(ThemePreset::Light));

        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"occupied").unwrap();
        let bad_path = blocker.join("settings.json");
        let before = settings.clone();
        assert!(dialog.open_menu(&before.clone(), 8, &fonts));
        dialog.close_menu();
        dialog.menu = Some(SettingsMenu {
            row: 8,
            highlight: 2,
        });
        let error = dialog
            .choose(&mut settings, 8, 2, &fonts, &bad_path)
            .unwrap_err();
        assert!(!error.is_empty());
        assert!(dialog.failed);
        assert!(dialog.menu.is_none());
        assert_eq!(settings, before);
        assert_eq!(std::fs::read(&blocker).unwrap(), b"occupied");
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
            ".ZedMono".to_owned(),
            "@Cascadia Mono".to_owned(),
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

    #[test]
    fn starship_menu_offers_spacex_last_and_persists_the_selection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let fonts = families();
        let mut settings = Settings::default();
        settings.starship.preset = StarshipPreset::Night;
        settings.save(&path).unwrap();
        let mut dialog = SettingsDialog::default();
        dialog.open();

        assert_eq!(
            setting_options(&settings, STARSHIP_SETTING_ROW, &fonts)
                .iter()
                .map(SettingOption::label)
                .collect::<Vec<_>>(),
            [
                "原生 · 原配置",
                "Night · 品牌橙",
                "Mono · 冷白",
                "SpaceX · 黑白斜切",
            ]
        );
        assert!(dialog.open_menu(&settings, STARSHIP_SETTING_ROW, &fonts));
        assert_eq!(
            dialog.menu,
            Some(SettingsMenu {
                row: STARSHIP_SETTING_ROW,
                highlight: 1,
            })
        );
        assert_eq!(
            setting_value(&settings, STARSHIP_SETTING_ROW, &fonts),
            "Night · 品牌橙"
        );
        assert!(
            dialog
                .choose(&mut settings, STARSHIP_SETTING_ROW, 3, &fonts, &path)
                .unwrap()
        );
        assert_eq!(settings.starship.preset, StarshipPreset::SpaceX);
        assert_eq!(dialog.status, "已保存");
        assert!(dialog.menu.is_none());
        assert_eq!(
            setting_value(&settings, STARSHIP_SETTING_ROW, &fonts),
            "SpaceX · 黑白斜切"
        );
        let reloaded = Settings::load(&path).unwrap();
        assert_eq!(reloaded.starship.preset, StarshipPreset::SpaceX);
        assert!(dialog.open_menu(&reloaded, STARSHIP_SETTING_ROW, &fonts));
        assert_eq!(dialog.menu.unwrap().highlight, 3);
        dialog.close_menu();

        assert!(
            dialog
                .adjust(
                    &mut reloaded.clone(),
                    STARSHIP_SETTING_ROW,
                    1,
                    &fonts,
                    &path
                )
                .unwrap()
        );
        assert_eq!(
            Settings::load(&path).unwrap().starship.preset,
            StarshipPreset::Off
        );
        // From the last entry, one step backwards lands on the new preset;
        // all earlier preset positions keep their original order.
        assert!(
            dialog
                .adjust(
                    &mut Settings {
                        starship: rustshell_settings::StarshipSettings {
                            preset: StarshipPreset::Off,
                        },
                        ..Settings::default()
                    },
                    STARSHIP_SETTING_ROW,
                    -1,
                    &fonts,
                    &path
                )
                .unwrap()
        );
        assert_eq!(
            Settings::load(&path).unwrap().starship.preset,
            StarshipPreset::SpaceX
        );
    }
}
