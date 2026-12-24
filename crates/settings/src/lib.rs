//! Versioned, human-editable settings for RustShell.
//!
//! Unknown JSON fields are ignored so newer files remain readable by older
//! builds. A file with a future schema version is rejected rather than guessed
//! at. Invalid files are never silently replaced.

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rustshell_term_core::{RgbColor, TerminalTheme};
use serde::{Deserialize, Serialize};

pub mod commands;
pub mod config;
pub mod wt_import;
pub use config::{default_gui_config_path, ConfigPoll, ConfigWatcher, GUI_CONFIG_FILE_NAME};

pub const CURRENT_VERSION: u32 = 1;
/// Default terminal type size, shared by the appearance defaults, the editor
/// and the window-level reset shortcut.
pub const DEFAULT_FONT_SIZE: f32 = 15.0;
pub const MIN_FONT_SIZE: f32 = 6.0;
pub const MAX_FONT_SIZE: f32 = 96.0;
/// Maximum retained scrollback lines accepted by configuration and the
/// in-window editor. This is a line cap, not a promise of a resident-memory
/// limit: each cell also carries attributes and colours.
pub const MAX_SCROLLBACK_LINES: usize = 1_000_000;

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot read or write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("settings version {0} is newer than this build supports ({CURRENT_VERSION})")]
    UnsupportedVersion(u32),
    #[error("invalid setting: {0}")]
    Invalid(String),
}

impl SettingsError {
    fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self + '_ {
        move |source| Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// `%APPDATA%\RustShell\settings.json`, or the current directory fallback when
/// a service account has no roaming profile.
pub fn default_config_dir() -> PathBuf {
    env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("RustShell")
}

pub fn default_settings_path() -> PathBuf {
    default_config_dir().join("settings.json")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub default_profile: Option<String>,
    /// Merge OS-detected shells with the profiles stored in the file. An
    /// explicit profile with the same id takes precedence over detection.
    pub auto_discover_profiles: bool,
    pub appearance: Appearance,
    pub terminal: TerminalSettings,
    pub starship: StarshipSettings,
    pub profiles: Vec<Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            default_profile: None,
            auto_discover_profiles: true,
            appearance: Appearance::default(),
            terminal: TerminalSettings::default(),
            starship: StarshipSettings::default(),
            profiles: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub font_family: String,
    pub font_size: f32,
    /// Line height as a multiple of the font size. The renderer keeps enough
    /// room for glyphs when a very tight multiplier is requested.
    pub line_height: f32,
    /// Logical pixels at 96 DPI, scaled by the window's DPI factor.
    pub padding: f32,
    pub theme: ThemeConfig,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            font_family: "Cascadia Mono".to_owned(),
            font_size: DEFAULT_FONT_SIZE,
            line_height: 1.34,
            padding: 10.0,
            theme: ThemeConfig::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeConfig {
    pub name: String,
    pub foreground: String,
    pub background: String,
    pub cursor: String,
    pub selection: String,
    /// Sixteen ANSI slots in the standard order: black, red, green, yellow,
    /// blue, magenta, cyan, white, then their bright variants.
    pub palette: [String; 16],
}

impl Default for ThemeConfig {
    fn default() -> Self {
        let palette = [
            "#17171b", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#d7dae0",
            "#5c6370", "#ff7b86", "#b4dc8b", "#f5d38f", "#82c4ff", "#dc96f0", "#7dd6e0", "#ffffff",
        ];
        Self {
            name: "rustshell-dark".into(),
            foreground: "#f0f0fa".into(),
            background: "#000000".into(),
            cursor: "#f0f0fa".into(),
            selection: "#34343c".into(),
            palette: palette.map(str::to_owned),
        }
    }
}

/// Built-in terminal color schemes. A preset owns every color in the theme;
/// `appearance.theme.name` is informational and is refreshed with the colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePreset {
    Dark,
    Light,
    HighContrast,
}

impl ThemePreset {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::HighContrast];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "rustshell-dark",
            Self::Light => "rustshell-light",
            Self::HighContrast => "rustshell-contrast",
        }
    }

    /// Complete, self-contained theme colors. ANSI slots stay in standard
    /// 0–7 / bright 8–15 order; light and contrast variants also keep the
    /// palette entries usable as foreground colors on their own background.
    pub fn config(self) -> ThemeConfig {
        let (foreground, background, cursor, selection, palette) = match self {
            Self::Dark => {
                return ThemeConfig::default();
            }
            Self::Light => (
                "#202631",
                "#f7f4ed",
                "#202631",
                "#b8d6f0",
                [
                    "#343b48", "#a32638", "#246b34", "#785200", "#175ca8", "#7d3590", "#006a73",
                    "#5b6473", "#566171", "#c03d4f", "#2e7d41", "#8b6300", "#276fb7", "#934ca6",
                    "#0a7882", "#273142",
                ],
            ),
            Self::HighContrast => (
                "#ffffff",
                "#000000",
                "#ffff55",
                "#004f8a",
                [
                    "#b0b0b0", "#ff6b6b", "#65ff7a", "#ffff55", "#7fb3ff", "#ff7aff", "#55ffff",
                    "#ffffff", "#d0d0d0", "#ff9999", "#99ff99", "#ffff99", "#a6ccff", "#ffa6ff",
                    "#a6ffff", "#ffffff",
                ],
            ),
        };
        ThemeConfig {
            name: self.id().to_owned(),
            foreground: foreground.to_owned(),
            background: background.to_owned(),
            cursor: cursor.to_owned(),
            selection: selection.to_owned(),
            palette: palette.map(str::to_owned),
        }
    }
}

impl ThemeConfig {
    /// Match the complete document, not just its name, so hand-edited custom
    /// colors are never mislabeled as a built-in preset.
    pub fn preset(&self) -> Option<ThemePreset> {
        ThemePreset::ALL
            .into_iter()
            .find(|preset| *self == preset.config())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TerminalSettings {
    pub scrollback: usize,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    /// Copy selection to the clipboard as soon as the mouse is released.
    pub copy_on_select: bool,
    /// Opt-in right-button paste in the local terminal area. Default off so
    /// existing right-button behavior is preserved for upgraded configs.
    pub right_click_paste: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            scrollback: 10_000,
            cursor_style: CursorStyle::Block,
            cursor_blink: false,
            copy_on_select: false,
            right_click_paste: false,
        }
    }
}

/// A prompt preset owned by RustShell. `Off` leaves the Profile completely
/// untouched; the themed presets write only our managed Starship config and
/// enter it for newly spawned supported PowerShell panes.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StarshipPreset {
    #[default]
    Off,
    Night,
    Mono,
    /// Monochrome slanted bars drawn from the SpaceX design tokens.
    /// `orbit` was only a short-lived local preview id; it is read for
    /// compatibility, while the canonical stored name is always `spacex`.
    #[serde(rename = "spacex", alias = "orbit")]
    SpaceX,
}

impl StarshipPreset {
    pub const ALL: [Self; 4] = [Self::Off, Self::Night, Self::Mono, Self::SpaceX];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Night => "night",
            Self::Mono => "mono",
            Self::SpaceX => "spacex",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "原生 · 原配置",
            Self::Night => "Night · 品牌橙",
            Self::Mono => "Mono · 冷白",
            Self::SpaceX => "SpaceX · 黑白斜切",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StarshipSettings {
    pub preset: StarshipPreset,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CursorStyle {
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Executable path. `%ENV%` references are expanded on load.
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    /// Extra environment variables for the child process.
    pub env: BTreeMap<String, String>,
}

impl Settings {
    /// Load settings. A missing file produces defaults plus discovered shells
    /// but does not write anything; call `ensure_file` when persistence of the
    /// first-run file is wanted.
    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        if !path.exists() {
            return Ok(Self::default().with_discovered_profiles(discover_profiles()));
        }
        let text = fs::read_to_string(path).map_err(SettingsError::io(path))?;
        let mut settings: Self =
            serde_json::from_str(&text).map_err(|source| SettingsError::Json {
                path: path.to_path_buf(),
                source,
            })?;
        if settings.version == 0 || settings.version > CURRENT_VERSION {
            return Err(SettingsError::UnsupportedVersion(settings.version));
        }
        settings.prepare_loaded()?;
        Ok(settings)
    }

    fn prepare_loaded(&mut self) -> Result<(), SettingsError> {
        if self.auto_discover_profiles {
            let discovered = discover_profiles();
            self.add_missing_profiles(discovered);
        }
        for profile in &mut self.profiles {
            profile.program = expand_windows_env(&profile.program);
            if let Some(cwd) = &mut profile.cwd {
                *cwd = expand_windows_env(cwd);
            }
            if profile.cwd.as_deref() == Some("") {
                profile.cwd = None;
            }
        }
        self.validate()?;
        self.choose_default_profile();
        Ok(())
    }

    /// Load a missing file as defaults and persist it once. Existing files are
    /// left byte-for-byte untouched so comments-in-spirit formatting, unknown
    /// fields, and hand edits survive upgrades.
    pub fn ensure_file(path: &Path) -> Result<Self, SettingsError> {
        if path.exists() {
            return Self::load(path);
        }
        let settings = Self::load(path)?;
        settings.save(path)?;
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        self.validate()?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(SettingsError::io(parent))?;
        }
        let mut json = serde_json::to_string_pretty(self)
            .map_err(|source| SettingsError::Invalid(format!("serialize settings: {source}")))?;
        json.push('\n');
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("settings.json");
        let temporary = parent.join(format!(
            ".{file_name}.{}.{}.tmp",
            std::process::id(),
            NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        // Write the complete document beside the target, flush it to disk, and
        // replace the destination in one rename. A crash can leave a hidden
        // temporary file behind, but never a truncated settings.json.
        let result = (|| -> io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, path)
        })();
        if let Err(source) = result {
            let _ = fs::remove_file(&temporary);
            return Err(SettingsError::io(path)(source));
        }
        Ok(())
    }

    fn with_discovered_profiles(mut self, discovered: Vec<Profile>) -> Self {
        self.add_missing_profiles(discovered);
        self.choose_default_profile();
        self
    }

    fn add_missing_profiles(&mut self, discovered: Vec<Profile>) {
        for profile in discovered {
            if !self
                .profiles
                .iter()
                .any(|existing| existing.id == profile.id)
            {
                self.profiles.push(profile);
            }
        }
    }

    fn choose_default_profile(&mut self) {
        let explicitly_valid = self
            .default_profile
            .as_ref()
            .is_some_and(|id| self.profiles.iter().any(|p| &p.id == id));
        if explicitly_valid {
            return;
        }
        let preferred = ["pwsh", "powershell", "cmd", "wsl", "git-bash"];
        self.default_profile = preferred
            .iter()
            .find_map(|id| {
                self.profiles
                    .iter()
                    .find(|p| p.id == *id)
                    .map(|p| p.id.clone())
            })
            .or_else(|| self.profiles.first().map(|p| p.id.clone()));
    }

    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.version == 0 || self.version > CURRENT_VERSION {
            return Err(SettingsError::UnsupportedVersion(self.version));
        }
        let a = &self.appearance;
        if a.font_family.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "appearance.font_family is empty".into(),
            ));
        }
        if !a.font_size.is_finite() || !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&a.font_size) {
            return Err(SettingsError::Invalid(
                "appearance.font_size must be between 6 and 96".into(),
            ));
        }
        if !a.line_height.is_finite() || !(1.0..=3.0).contains(&a.line_height) {
            return Err(SettingsError::Invalid(
                "appearance.line_height must be between 1.0 and 3.0".into(),
            ));
        }
        if !a.padding.is_finite() || !(0.0..=64.0).contains(&a.padding) {
            return Err(SettingsError::Invalid(
                "appearance.padding must be between 0 and 64".into(),
            ));
        }
        if self.terminal.scrollback > MAX_SCROLLBACK_LINES {
            return Err(SettingsError::Invalid(
                "terminal.scrollback must be at most 1000000".into(),
            ));
        }
        // Validate theme colors eagerly so the window can always render.
        a.theme.to_terminal_theme()?;
        let mut ids = std::collections::BTreeSet::new();
        for (index, profile) in self.profiles.iter().enumerate() {
            if profile.id.trim().is_empty() {
                return Err(SettingsError::Invalid(format!(
                    "profiles[{index}].id is empty"
                )));
            }
            if !ids.insert(profile.id.as_str()) {
                return Err(SettingsError::Invalid(format!(
                    "duplicate profile id '{}'",
                    profile.id
                )));
            }
            if profile.name.trim().is_empty() {
                return Err(SettingsError::Invalid(format!(
                    "profiles[{index}].name is empty"
                )));
            }
            if profile.program.trim().is_empty() {
                return Err(SettingsError::Invalid(format!(
                    "profiles[{index}].program is empty"
                )));
            }
            for (key, value) in &profile.env {
                if key.is_empty() || key.contains('=') || key.contains('\0') {
                    return Err(SettingsError::Invalid(format!(
                        "profile '{}' has invalid environment key '{}'",
                        profile.id,
                        key.escape_default()
                    )));
                }
                if value.contains('\0') {
                    return Err(SettingsError::Invalid(format!(
                        "profile '{}' environment value for '{}' contains NUL",
                        profile.id,
                        key.escape_default()
                    )));
                }
            }
        }
        if let Some(default) = &self.default_profile {
            if !self.profiles.iter().any(|p| &p.id == default) {
                return Err(SettingsError::Invalid(format!(
                    "default_profile '{default}' does not exist in profiles"
                )));
            }
        }
        Ok(())
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active_profile(&self) -> Option<&Profile> {
        self.default_profile
            .as_deref()
            .and_then(|id| self.profile(id))
            .or_else(|| self.profiles.first())
    }
}

impl ThemeConfig {
    pub fn to_terminal_theme(&self) -> Result<TerminalTheme, SettingsError> {
        let mut palette = [RgbColor::default(); 16];
        for (slot, text) in self.palette.iter().enumerate() {
            palette[slot] = parse_hex_color(text).map_err(|why| {
                SettingsError::Invalid(format!("appearance.theme.palette[{slot}]: {why}"))
            })?;
        }
        Ok(TerminalTheme {
            foreground: parse_hex_color(&self.foreground).map_err(|why| {
                SettingsError::Invalid(format!("appearance.theme.foreground: {why}"))
            })?,
            background: parse_hex_color(&self.background).map_err(|why| {
                SettingsError::Invalid(format!("appearance.theme.background: {why}"))
            })?,
            cursor: parse_hex_color(&self.cursor)
                .map_err(|why| SettingsError::Invalid(format!("appearance.theme.cursor: {why}")))?,
            selection: parse_hex_color(&self.selection).map_err(|why| {
                SettingsError::Invalid(format!("appearance.theme.selection: {why}"))
            })?,
            palette,
        })
    }
}

fn parse_hex_color(text: &str) -> Result<RgbColor, String> {
    let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
    let parse =
        |s: &str| u8::from_str_radix(s, 16).map_err(|_| format!("'{text}' is not a hex color"));
    match hex.len() {
        6 => {
            let r = parse(&hex[0..2])?;
            let g = parse(&hex[2..4])?;
            let b = parse(&hex[4..6])?;
            Ok(RgbColor::new(r, g, b))
        }
        3 => {
            let r = parse(&hex[0..1])?;
            let g = parse(&hex[1..2])?;
            let b = parse(&hex[2..3])?;
            Ok(RgbColor::new(r * 17, g * 17, b * 17))
        }
        _ => Err(format!("'{text}' must be #RGB or #RRGGBB")),
    }
}

/// Expand `%NAME%` references. Unknown variables are preserved verbatim.
pub fn expand_windows_env(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty() && !name.contains('%') {
                match env::var(name) {
                    Ok(value) => output.push_str(&value),
                    Err(_) => {
                        output.push('%');
                        output.push_str(name);
                        output.push('%');
                    }
                }
                rest = &after[end + 1..];
                continue;
            }
        }
        output.push('%');
        rest = after;
    }
    output.push_str(rest);
    output
}

fn find_in_path(executable: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(executable))
        .find(|candidate| candidate.is_file())
}

/// Detect installed shells without launching them. Detection is deliberately
/// filesystem-only so startup stays fast and never flashes console windows.
pub fn discover_profiles() -> Vec<Profile> {
    let windows_dir = env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let env_lookup = |key: &str| env::var(key).ok().filter(|value| !value.is_empty());
    discover_profiles_in(&windows_dir, env_lookup, find_in_path)
}

fn discover_profiles_in(
    windows_dir: &Path,
    env_lookup: impl Fn(&str) -> Option<String>,
    find_in_path: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Profile> {
    let mut profiles = Vec::new();
    let mut add = |id: &str, name: &str, program: PathBuf, args: &[&str]| {
        if program.is_file() {
            profiles.push(Profile {
                id: id.to_owned(),
                name: name.to_owned(),
                program: program.to_string_lossy().into_owned(),
                args: args.iter().map(|arg| (*arg).to_owned()).collect(),
                ..Profile::default()
            });
        }
    };

    if let Some(pwsh) = find_in_path("pwsh.exe") {
        add("pwsh", "PowerShell 7", pwsh, &["-NoLogo"]);
    }
    add(
        "powershell",
        "Windows PowerShell",
        windows_dir.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        &["-NoLogo"],
    );
    let comspec = env_lookup("COMSPEC")
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    add(
        "cmd",
        "Command Prompt",
        comspec.unwrap_or_else(|| windows_dir.join(r"System32\cmd.exe")),
        &["/D"],
    );
    add("wsl", "WSL", windows_dir.join(r"System32\wsl.exe"), &[]);
    if let Some(local) = env_lookup("LOCALAPPDATA") {
        add(
            "git-bash",
            "Git Bash",
            Path::new(&local).join(r"Programs\Git\bin\bash.exe"),
            &["--login", "-i"],
        );
    }
    if let Some(program_files) = env_lookup("ProgramFiles") {
        add(
            "git-bash",
            "Git Bash",
            Path::new(&program_files).join(r"Git\bin\bash.exe"),
            &["--login", "-i"],
        );
    }
    profiles.sort_by_key(|profile| match profile.id.as_str() {
        "pwsh" => 0,
        "powershell" => 1,
        "cmd" => 2,
        "wsl" => 3,
        "git-bash" => 4,
        _ => 10,
    });
    profiles.dedup_by(|later, earlier| later.id == earlier.id);
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_round_trip() {
        let settings = Settings::default();
        settings.validate().unwrap();
        let text = serde_json::to_string(&settings).unwrap();
        let decoded: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(settings, decoded);
        let theme = settings.appearance.theme.to_terminal_theme().unwrap();
        assert_eq!(theme, TerminalTheme::default());
    }

    #[test]
    fn theme_presets_are_valid_distinct_and_round_trip() {
        let mut themes = Vec::new();
        for preset in ThemePreset::ALL {
            let theme = preset.config();
            assert_eq!(theme.name, preset.id());
            assert_eq!(theme.preset(), Some(preset));
            let mut settings = Settings::default();
            settings.appearance.theme = theme.clone();
            settings.validate().unwrap();
            themes.push(settings.appearance.theme.to_terminal_theme().unwrap());
        }
        assert_eq!(themes[0], TerminalTheme::default());
        assert_ne!(themes[0], themes[1]);
        assert_ne!(themes[1], themes[2]);
        assert_ne!(themes[0], themes[2]);
        assert_eq!(themes[1].background, RgbColor::from_hex(0xf7f4ed));
        assert_eq!(themes[2].cursor, RgbColor::from_hex(0xffff55));

        // Color edits or a renamed theme remain user-owned custom colors.
        let mut custom = ThemePreset::Light.config();
        custom.palette[4] = "#123456".into();
        assert_eq!(custom.preset(), None);
        let mut renamed = ThemePreset::HighContrast.config();
        renamed.name = "my-theme".into();
        assert_eq!(renamed.preset(), None);
    }

    #[test]
    fn legacy_appearance_defaults_line_height_and_saves_new_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r##"{"version":1,"appearance":{"font_size":17.0,"padding":12.0},"terminal":{"copy_on_select":true}}"##,
        )
        .unwrap();
        let mut loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.appearance.font_size, 17.0);
        assert_eq!(loaded.appearance.padding, 12.0);
        assert_eq!(loaded.appearance.line_height, 1.34);
        assert!(loaded.terminal.copy_on_select);
        assert!(!loaded.terminal.right_click_paste);
        loaded.appearance.line_height = 1.62;
        loaded.save(&path).unwrap();
        let document: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(document["appearance"]["line_height"], 1.62);
        let reloaded = Settings::load(&path).unwrap();
        assert_eq!(reloaded.appearance.line_height, 1.62);
        assert_eq!(reloaded.appearance.font_size, 17.0);
        assert!(reloaded.terminal.copy_on_select);
        assert!(!reloaded.terminal.right_click_paste);
    }

    #[test]
    fn legacy_settings_default_starship_off_and_presets_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r##"{"version":1,"terminal":{"cursor_style":"block"}}"##,
        )
        .unwrap();
        let mut loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.starship.preset, StarshipPreset::Off);
        for (preset, id, label) in [
            (StarshipPreset::Off, "off", "原生 · 原配置"),
            (StarshipPreset::Night, "night", "Night · 品牌橙"),
            (StarshipPreset::Mono, "mono", "Mono · 冷白"),
            (StarshipPreset::SpaceX, "spacex", "SpaceX · 黑白斜切"),
        ] {
            assert_eq!(preset.id(), id);
            assert_eq!(preset.label(), label);
            loaded.starship.preset = preset;
            loaded.save(&path).unwrap();
            assert_eq!(Settings::load(&path).unwrap().starship.preset, preset);
        }

        // The earlier monochrome local draft already used `spacex`. An
        // interim rounded-colour preview wrote `orbit`; both now load the
        // monochrome SpaceX capsules, and both save under `spacex`.
        for legacy_id in ["spacex", "orbit"] {
            fs::write(
                &path,
                format!(r#"{{"version":1,"starship":{{"preset":"{legacy_id}"}}}}"#),
            )
            .unwrap();
            let migrated = Settings::load(&path).unwrap();
            assert_eq!(migrated.starship.preset, StarshipPreset::SpaceX);
            migrated.save(&path).unwrap();
            let saved: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(saved["starship"]["preset"], "spacex");
        }
    }

    #[test]
    fn optional_right_click_paste_round_trips_without_altering_legacy_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let legacy = r#"{"version":1,"terminal":{"copy_on_select":true}}"#;
        fs::write(&path, legacy).unwrap();
        let mut loaded = Settings::load(&path).unwrap();
        assert!(!loaded.terminal.right_click_paste);
        assert!(loaded.terminal.copy_on_select);
        assert!(!loaded.terminal.cursor_blink);
        assert_eq!(loaded.terminal.cursor_style, CursorStyle::Block);
        loaded.terminal.right_click_paste = true;
        loaded.save(&path).unwrap();
        let document: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(document["terminal"]["right_click_paste"], true);
        assert_eq!(document["terminal"]["copy_on_select"], true);
        let reloaded = Settings::load(&path).unwrap();
        assert!(reloaded.terminal.right_click_paste);
        assert!(reloaded.terminal.copy_on_select);
        assert!(!reloaded.terminal.cursor_blink);
    }

    #[test]
    fn missing_file_creates_valid_first_run_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        let settings = Settings::ensure_file(&path).unwrap();
        assert!(path.is_file());
        assert!(
            settings.default_profile.is_some(),
            "at least cmd should be discovered"
        );
        let reloaded = Settings::load(&path).unwrap();
        assert_eq!(settings, reloaded);
        // Second call must not rewrite a valid user file.
        let before = fs::read_to_string(&path).unwrap();
        let _ = Settings::ensure_file(&path).unwrap();
        assert_eq!(before, fs::read_to_string(&path).unwrap());
    }

    #[test]
    fn invalid_or_future_file_is_rejected_without_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let future = r#"{"version": 999, "appearance": {}}"#;
        fs::write(&path, future).unwrap();
        assert!(matches!(
            Settings::ensure_file(&path),
            Err(SettingsError::UnsupportedVersion(999))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), future);

        let malformed = r#"{"version": 1, "#;
        fs::write(&path, malformed).unwrap();
        assert!(matches!(
            Settings::load(&path),
            Err(SettingsError::Json { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), malformed);
    }

    #[test]
    fn save_replaces_the_document_and_leaves_no_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut first = Settings::default();
        first.appearance.font_size = 16.0;
        first.save(&path).unwrap();
        let original = fs::read_to_string(&path).unwrap();

        first.appearance.font_size = 21.0;
        first
            .appearance
            .font_family
            .push_str(" 字体 and a very long family list");
        first.terminal.scrollback = 42;
        for _ in 0..4 {
            first.save(&path).unwrap();
            let loaded = Settings::load(&path).unwrap();
            assert_eq!(loaded.appearance.font_size, 21.0);
            assert_eq!(loaded.terminal.scrollback, 42);
        }
        let latest = fs::read_to_string(&path).unwrap();
        assert_ne!(latest, original);
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name != "settings.json")
            .collect();
        assert!(
            leftovers.is_empty(),
            "atomic save left temporary files: {leftovers:?}"
        );
    }

    #[test]
    fn unknown_fields_are_ignored_for_forward_tolerance() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r##"{
                "version": 1,
                "future_key": {"nested": true},
                "auto_discover_profiles": false,
                "appearance": {"font_size": 18.0, "theme": {"background": "#102030"}},
                "profiles": [],
                "default_profile": null
            }"##,
        )
        .unwrap();
        let settings = Settings::load(&path).unwrap();
        assert_eq!(settings.appearance.font_size, 18.0);
        assert_eq!(
            settings
                .appearance
                .theme
                .to_terminal_theme()
                .unwrap()
                .background,
            RgbColor::new(0x10, 0x20, 0x30)
        );
    }

    #[test]
    fn validation_catches_bad_values() {
        let mut s = Settings::default();
        s.appearance.font_size = f32::NAN;
        assert!(s.validate().is_err());
        let mut s = Settings::default();
        s.appearance.line_height = 0.99;
        assert!(s.validate().is_err());
        let mut s = Settings::default();
        s.appearance.line_height = f32::INFINITY;
        assert!(s.validate().is_err());
        let mut s = Settings::default();
        s.appearance.padding = -1.0;
        assert!(s.validate().is_err());
        let mut s = Settings::default();
        s.appearance.theme.palette[3] = "#zzzzzz".into();
        assert!(s.validate().is_err());
        let mut s = Settings {
            profiles: vec![Profile {
                id: "a".into(),
                name: "A".into(),
                program: "x".into(),
                ..Profile::default()
            }],
            ..Default::default()
        };
        s.profiles.push(s.profiles[0].clone());
        assert!(s.validate().is_err());
        let s = Settings {
            default_profile: Some("missing".into()),
            ..Default::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn discovery_is_filesystem_based_and_deterministic() {
        let dir = tempfile::tempdir().unwrap();
        let windows = dir.path().join("Windows");
        let ps = windows.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let cmd = windows.join(r"System32\cmd.exe");
        let wsl = windows.join(r"System32\wsl.exe");
        let pwsh = windows.join(r"Tools\pwsh.exe");
        let bash = dir.path().join(r"Local\Programs\Git\bin\bash.exe");
        for file in [&ps, &cmd, &wsl, &pwsh, &bash] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"").unwrap();
        }
        let local = dir.path().join("Local");
        let env = |key: &str| match key {
            "LOCALAPPDATA" => Some(local.to_string_lossy().into_owned()),
            "COMSPEC" => Some(cmd.to_string_lossy().into_owned()),
            _ => None,
        };
        let profiles = discover_profiles_in(&windows, env, |exe| {
            (exe == "pwsh.exe").then(|| pwsh.clone())
        });
        let ids: Vec<_> = profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["pwsh", "powershell", "cmd", "wsl", "git-bash"]);
        assert_eq!(profiles[0].args, ["-NoLogo"]);
        assert_eq!(profiles[2].program, cmd.to_string_lossy());

        // A user profile wins over detection with the same id.
        let custom = Profile {
            id: "cmd".into(),
            name: "My cmd".into(),
            program: "custom.exe".into(),
            ..Profile::default()
        };
        let mut settings = Settings::default();
        settings.profiles.push(custom.clone());
        let settings = settings.with_discovered_profiles(profiles);
        assert_eq!(
            settings.profiles.iter().filter(|p| p.id == "cmd").count(),
            1
        );
        assert_eq!(settings.profile("cmd"), Some(&custom));
        assert_eq!(settings.default_profile.as_deref(), Some("pwsh"));
    }

    #[test]
    fn color_parser_accepts_short_long_and_bare_hex() {
        assert_eq!(
            parse_hex_color("#abc").unwrap(),
            RgbColor::new(0xaa, 0xbb, 0xcc)
        );
        assert_eq!(
            parse_hex_color("00ff7f").unwrap(),
            RgbColor::new(0, 255, 127)
        );
        assert!(parse_hex_color("#12").is_err());
        assert!(parse_hex_color("#-11111").is_err());
    }
}
