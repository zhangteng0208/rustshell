//! The GPUI configuration file: one commented TOML document, loaded without
//! rewriting hand edits. The legacy JSON reader/writer remains available for
//! the desktop shell and for explicit `--config something.json` invocations.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{default_config_dir, Settings, SettingsError};

/// Canonical user-facing file. The old JSON file stays a read-only migration
/// source so an upgrade never destroys existing preferences.
pub const GUI_CONFIG_FILE_NAME: &str = "config.toml";

static NEXT_CONFIG_TEMP: AtomicU64 = AtomicU64::new(0);

pub fn default_gui_config_path() -> PathBuf {
    default_config_dir().join(GUI_CONFIG_FILE_NAME)
}

const CONFIG_HEADER: &str = r#"# RustShell 配置文件
# 修改后直接保存，无需重新打开设置窗口。有效的修改会自动生效；
# 格式或取值有误时，继续使用上一次有效的配置。
#
# 外观、终端和 Starship 设置会即时生效；终端配置（profiles）用于
# 新打开的窗格。修改后请新建窗格，或重启 RustShell 以应用新配置。
# 颜色使用 #RRGGBB 或 #RGB；palette 按普通色 0–7、明亮色 8–15 的
# 顺序保存 16 种 ANSI 颜色，每一项都可以单独修改。
# 以 # 开头的内容是注释，不会影响设置。
"#;

fn starter_comment(table: &str, key: &str) -> Option<&'static str> {
    match (table, key) {
        ("root", "version") => Some("配置格式版本，请保留当前值，以便后续版本正确读取。"),
        ("root", "default_profile") => {
            Some("默认终端配置的 `id`；省略或删除时使用第一个可用配置。")
        }
        ("root", "auto_discover_profiles") => Some(
            "自动发现系统中的 PowerShell、CMD 和 WSL，并与下方终端配置合并。\n相同 `id` 的配置以本文件为准。",
        ),
        ("appearance", "font_family") => Some("终端字体族名称，例如 `Maple Mono NF CN`。"),
        ("appearance", "font_size") => Some("终端字号（逻辑像素）。"),
        ("appearance", "line_height") => Some("行高倍数，相对于字号。"),
        ("appearance", "padding") => Some("终端内容四周的内边距（逻辑像素）。"),
        ("appearance.theme", "name") => Some("配色名称，仅用于标识，不会自动切换内置配色。"),
        ("appearance.theme", "foreground") => Some("默认前景色，用于终端文字。"),
        ("appearance.theme", "background") => Some("默认背景色。"),
        ("appearance.theme", "cursor") => Some("光标颜色。"),
        ("appearance.theme", "selection") => Some("选中文本时的背景色。"),
        ("appearance.theme", "palette") => Some(
            "16 色 ANSI 调色板，依次为普通色和明亮色：\n黑、红、绿、黄、蓝、品红、青、白。",
        ),
        ("terminal", "scrollback") => Some("回滚缓冲区最多保留的行数。"),
        ("terminal", "cursor_style") => {
            Some("光标形状：`block`（方块）、`beam`（竖线）或 `underline`（下划线）。")
        }
        ("terminal", "cursor_blink") => Some("是否让光标闪烁。"),
        ("terminal", "copy_on_select") => Some("松开鼠标选中文本后，是否立即复制到剪贴板。"),
        ("terminal", "right_click_paste") => {
            Some("是否允许在终端区域单击右键粘贴；默认关闭。")
        }
        ("starship", "preset") => Some(
            "Starship 提示符预设：`off`（原生）、`night`（品牌橙）、`mono`（冷白）或 `spacex`（黑白斜切）。\n切换后对新打开的 PowerShell 窗格生效。",
        ),
        ("profiles", "id") => Some("终端配置的唯一标识，用于菜单和 `default_profile`。"),
        ("profiles", "name") => Some("显示在终端菜单中的名称。"),
        ("profiles", "program") => Some("要启动的可执行文件路径，支持 `%变量名%` 环境变量引用。"),
        ("profiles", "args") => Some("启动参数列表，每个参数占一项。"),
        ("profiles", "cwd") => Some("启动目录；不需要固定目录时请删除这一项。"),
        ("profiles.env", "") => Some("仅对此终端进程追加的环境变量，例如 `RUST_LOG = \"info\"`。"),
        _ => None,
    }
}

fn starter_entry(key: &str, value: &toml::Value) -> Result<String, SettingsError> {
    let mut table = toml::Table::new();
    table.insert(key.to_owned(), value.clone());
    toml::to_string_pretty(&table)
        .map_err(|source| SettingsError::Invalid(format!("serialize configuration: {source}")))
}

fn push_starter_entry(
    output: &mut String,
    table: &str,
    key: &str,
    value: &toml::Value,
    annotate: bool,
) -> Result<(), SettingsError> {
    if annotate {
        if let Some(comment) = starter_comment(table, key) {
            for line in comment.lines() {
                output.push_str("# ");
                output.push_str(line);
                output.push('\n');
            }
        }
    }
    output.push_str(&starter_entry(key, value)?);
    Ok(())
}

fn push_starter_table(
    output: &mut String,
    name: &str,
    table: &toml::Table,
    keys: &[&str],
) -> Result<(), SettingsError> {
    output.push('[');
    output.push_str(name);
    output.push_str("]\n");
    for key in keys {
        if let Some(value) = table.get(*key) {
            push_starter_entry(output, name, key, value, true)?;
        }
    }
    Ok(())
}

/// Emit a readable starter document with Chinese field notes. Each value is
/// serialized by `toml` itself, so quotes, escapes and multiline strings in
/// user data are never mistaken for document comments or keys.
fn annotated_starter(document: &toml::Value) -> Result<String, SettingsError> {
    let root = as_table(document, "configuration")?;
    let mut output = String::from(CONFIG_HEADER);
    output.push('\n');
    for key in ["version", "default_profile", "auto_discover_profiles"] {
        if let Some(value) = root.get(key) {
            push_starter_entry(&mut output, "root", key, value, true)?;
        }
    }
    if let Some(toml::Value::Array(profiles)) = root.get("profiles") {
        if profiles.is_empty() {
            output.push_str(
                "\n# 终端配置：需要时在文件末尾添加 [[profiles]] 表；目前没有自定义配置。\nprofiles = []\n",
            );
        }
    }

    let appearance = as_table(
        root.get("appearance")
            .ok_or_else(|| SettingsError::Invalid("serialize missing appearance".into()))?,
        "appearance",
    )?;
    output.push_str("\n# 外观：终端字体、字号、行距、内边距与配色。\n");
    push_starter_table(
        &mut output,
        "appearance",
        appearance,
        &["font_family", "font_size", "line_height", "padding"],
    )?;
    if let Some(theme) = appearance.get("theme") {
        output.push_str("\n# 终端配色：以下颜色均可独立修改。\n");
        push_starter_table(
            &mut output,
            "appearance.theme",
            as_table(theme, "appearance.theme")?,
            &[
                "name",
                "foreground",
                "background",
                "cursor",
                "selection",
                "palette",
            ],
        )?;
    }

    let terminal = as_table(
        root.get("terminal")
            .ok_or_else(|| SettingsError::Invalid("serialize missing terminal".into()))?,
        "terminal",
    )?;
    output.push_str("\n# 终端行为。\n");
    push_starter_table(
        &mut output,
        "terminal",
        terminal,
        &[
            "scrollback",
            "cursor_style",
            "cursor_blink",
            "copy_on_select",
            "right_click_paste",
        ],
    )?;

    if let Some(starship) = root.get("starship") {
        output.push_str("\n# Starship 提示符。\n");
        push_starter_table(
            &mut output,
            "starship",
            as_table(starship, "starship")?,
            &["preset"],
        )?;
    }

    if let Some(toml::Value::Array(profiles)) = root.get("profiles") {
        if profiles.is_empty() {
            return Ok(output);
        }
        output.push_str(
            "\n# 终端配置：每组 [[profiles]] 描述一个可用终端，`id` 必须唯一。\n# 可复制一组并按需要修改；下方为自动发现的终端及自定义配置。\n",
        );
        for (index, profile) in profiles.iter().enumerate() {
            let profile = as_table(profile, &format!("profiles[{index}]"))?;
            if index > 0 {
                output.push('\n');
            }
            output.push_str("[[profiles]]\n");
            for key in ["id", "name", "program", "args", "cwd"] {
                if let Some(value) = profile.get(key) {
                    push_starter_entry(&mut output, "profiles", key, value, index == 0)?;
                }
            }
            if let Some(env) = profile.get("env") {
                output.push('\n');
                if index == 0 {
                    if let Some(comment) = starter_comment("profiles.env", "") {
                        output.push_str("# ");
                        output.push_str(comment);
                        output.push('\n');
                    }
                }
                output.push_str("[profiles.env]\n");
                for (key, value) in as_table(env, &format!("profiles[{index}].env"))? {
                    push_starter_entry(&mut output, "profiles.env", key, value, false)?;
                }
            }
        }
    }
    Ok(output)
}

const ROOT_KEYS: &[&str] = &[
    "version",
    "default_profile",
    "auto_discover_profiles",
    "appearance",
    "terminal",
    "starship",
    "profiles",
];
const APPEARANCE_KEYS: &[&str] = &[
    "font_family",
    "font_size",
    "line_height",
    "padding",
    "theme",
];
const THEME_KEYS: &[&str] = &[
    "name",
    "foreground",
    "background",
    "cursor",
    "selection",
    "palette",
];
const TERMINAL_KEYS: &[&str] = &[
    "scrollback",
    "cursor_style",
    "cursor_blink",
    "copy_on_select",
    "right_click_paste",
];
const STARSHIP_KEYS: &[&str] = &["preset"];
const PROFILE_KEYS: &[&str] = &["id", "name", "program", "args", "cwd", "env"];

fn reject_unknown(
    table: &toml::Table,
    allowed: &[&str],
    prefix: &str,
) -> Result<(), SettingsError> {
    if let Some(key) = table.keys().find(|key| !allowed.contains(&key.as_str())) {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        return Err(SettingsError::Invalid(format!(
            "unknown configuration key `{path}`"
        )));
    }
    Ok(())
}

fn as_table<'a>(value: &'a toml::Value, name: &str) -> Result<&'a toml::Table, SettingsError> {
    value
        .as_table()
        .ok_or_else(|| SettingsError::Invalid(format!("`{name}` must be a table")))
}

fn check_schema(document: &toml::Table) -> Result<(), SettingsError> {
    reject_unknown(document, ROOT_KEYS, "")?;
    for (key, allowed) in [
        ("appearance", APPEARANCE_KEYS),
        ("terminal", TERMINAL_KEYS),
        ("starship", STARSHIP_KEYS),
    ] {
        if let Some(value) = document.get(key) {
            reject_unknown(as_table(value, key)?, allowed, key)?;
        }
    }
    if let Some(appearance) = document.get("appearance") {
        if let Some(theme) = appearance.as_table().and_then(|table| table.get("theme")) {
            reject_unknown(
                as_table(theme, "appearance.theme")?,
                THEME_KEYS,
                "appearance.theme",
            )?;
        }
    }
    if let Some(profiles) = document.get("profiles") {
        let profiles = profiles.as_array().ok_or_else(|| {
            SettingsError::Invalid("`profiles` must be an array of tables".into())
        })?;
        for (index, profile) in profiles.iter().enumerate() {
            let profile = as_table(profile, &format!("profiles[{index}]"))?;
            let prefix = format!("profiles[{index}]");
            reject_unknown(profile, PROFILE_KEYS, &prefix)?;
            if let Some(env) = profile.get("env") {
                // Environment variable names are user-defined; values are strings.
                let env = as_table(env, &format!("{prefix}.env"))?;
                if let Some((key, _)) = env.iter().find(|(_, value)| value.as_str().is_none()) {
                    return Err(SettingsError::Invalid(format!(
                        "`{prefix}.env.{key}` must be a string"
                    )));
                }
            }
        }
    }
    Ok(())
}

impl Settings {
    /// Parse TOML in memory. `path` is used only in diagnostics; this never
    /// touches the filesystem. Unknown keys and future versions are rejected.
    pub fn parse_toml(text: &str, path: &Path) -> Result<Self, SettingsError> {
        let raw: toml::Table = toml::from_str(text).map_err(|source| {
            SettingsError::Invalid(format!("invalid TOML in {}: {source}", path.display()))
        })?;
        let mut settings: Self = toml::Value::Table(raw.clone())
            .try_into()
            .map_err(|source| {
                SettingsError::Invalid(format!(
                    "invalid configuration in {}: {source}",
                    path.display()
                ))
            })?;
        if settings.version == 0 || settings.version > super::CURRENT_VERSION {
            return Err(SettingsError::UnsupportedVersion(settings.version));
        }
        check_schema(&raw)?;
        settings.prepare_loaded()?;
        Ok(settings)
    }

    /// Read hand-authored TOML. Missing files yield defaults plus discovered
    /// profiles, but this read-only path never creates or rewrites a file.
    pub fn load_toml(path: &Path) -> Result<Self, SettingsError> {
        if !path.exists() {
            return Ok(Self::default().with_discovered_profiles(super::discover_profiles()));
        }
        let bytes = fs::read(path).map_err(SettingsError::io(path))?;
        let text = std::str::from_utf8(&bytes).map_err(|error| {
            SettingsError::Invalid(format!(
                "configuration {} is not UTF-8: {error}",
                path.display()
            ))
        })?;
        Self::parse_toml(text.trim_start_matches('\u{feff}'), path)
    }

    /// Serialize the complete effective configuration as a starter document.
    pub fn to_config_toml(&self) -> Result<String, SettingsError> {
        self.validate()?;
        // `toml` widens `f32` to `f64` while serializing. Re-enter each UI
        // float through its shortest `f32` spelling so a starter document says
        // `1.34` rather than `1.340000033378601`, without changing the value.
        let mut document = toml::Value::try_from(self).map_err(|source| {
            SettingsError::Invalid(format!("serialize configuration: {source}"))
        })?;
        if let Some(appearance) = document
            .get_mut("appearance")
            .and_then(|v| v.as_table_mut())
        {
            for key in ["font_size", "line_height", "padding"] {
                if let Some(value) = appearance.get(key).and_then(|v| v.as_float()) {
                    let shortest = (value as f32)
                        .to_string()
                        .parse::<f64>()
                        .map_err(|source| {
                            SettingsError::Invalid(format!("serialize {key}: {source}"))
                        })?;
                    appearance.insert(key.into(), toml::Value::Float(shortest));
                }
            }
        }
        annotated_starter(&document)
    }

    /// Atomically create or replace a TOML file. Runtime reloads never call
    /// this; it is for first-run creation and the one-time legacy migration.
    pub fn save_toml(&self, path: &Path) -> Result<(), SettingsError> {
        let text = self.to_config_toml()?;
        // Do not let a serializer omission turn into a config that fails on
        // the next launch.
        Self::parse_toml(&text, path)?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(SettingsError::io(parent))?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(GUI_CONFIG_FILE_NAME);
        let temporary = parent.join(format!(
            ".{file_name}.{}.{}.tmp",
            std::process::id(),
            NEXT_CONFIG_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| -> io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(text.as_bytes())?;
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

    /// Load the GPUI file. Existing JSON supplied explicitly through `--config`
    /// stays readable; new and default files use TOML. A missing TOML file is
    /// created once with all defaults, and is never overwritten again.
    pub fn load_gui(path: &Path) -> Result<Self, SettingsError> {
        if path.exists() {
            let bytes = fs::read(path).map_err(SettingsError::io(path))?;
            return Self::parse_gui_bytes(path, &bytes);
        }
        let settings = Self::default().with_discovered_profiles(super::discover_profiles());
        settings.save_toml(path)?;
        Ok(settings)
    }

    /// Parse bytes observed by a live reload. The first non-whitespace byte
    /// selects the legacy JSON reader or the TOML reader.
    pub fn parse_gui_bytes(path: &Path, bytes: &[u8]) -> Result<Self, SettingsError> {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            SettingsError::Invalid(format!(
                "configuration {} is not UTF-8: {error}",
                path.display()
            ))
        })?;
        let text = text.trim_start_matches('\u{feff}');
        if text.trim_start().starts_with('{') {
            // Legacy JSON is supported for compatibility with existing
            // `--config` scripts; new files always use TOML.
            let mut settings: Self =
                serde_json::from_str(text).map_err(|source| SettingsError::Json {
                    path: path.to_path_buf(),
                    source,
                })?;
            if settings.version == 0 || settings.version > super::CURRENT_VERSION {
                return Err(SettingsError::UnsupportedVersion(settings.version));
            }
            settings.prepare_loaded()?;
            return Ok(settings);
        }
        Self::parse_toml(text, path)
    }

    /// First GPUI launch after an upgrade: import `settings.json` once into a
    /// new `config.toml`. Existing TOML always wins and is never rewritten;
    /// the legacy JSON source stays in place as a backup.
    pub fn ensure_gui_config(path: &Path, legacy_path: &Path) -> Result<Self, SettingsError> {
        if path.exists() {
            return Self::load_gui(path);
        }
        if legacy_path.exists() {
            let settings = Self::load(legacy_path)?;
            settings.save_toml(path)?;
            return Ok(settings);
        }
        Self::load_gui(path)
    }
}

/// Result of comparing the on-disk bytes with the last observation.
#[derive(Debug, PartialEq)]
pub enum ConfigPoll {
    Unchanged,
    Reloaded(Box<Settings>),
    Invalid(String),
}

/// Poll-friendly byte watcher. It deliberately has no filesystem event thread:
/// callers decide cadence, and unchanged content costs one small read.
#[derive(Debug)]
pub struct ConfigWatcher {
    path: PathBuf,
    last_bytes: Vec<u8>,
    last_error: Option<String>,
}

impl ConfigWatcher {
    pub fn new(path: PathBuf, initial_bytes: Vec<u8>) -> Self {
        Self {
            path,
            last_bytes: initial_bytes,
            last_error: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read and validate once. A repeated invalid snapshot is reported once;
    /// a valid save recovers (or advances) the active configuration.
    pub fn poll(&mut self) -> ConfigPoll {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = format!("cannot read configuration {}: {error}", self.path.display());
                return self.failed(message);
            }
        };
        if bytes == self.last_bytes && self.last_error.is_none() {
            self.last_error = None;
            return ConfigPoll::Unchanged;
        }
        match Settings::parse_gui_bytes(&self.path, &bytes) {
            Ok(settings) => {
                self.last_bytes = bytes;
                self.last_error = None;
                ConfigPoll::Reloaded(Box::new(settings))
            }
            Err(error) => self.failed(error.to_string()),
        }
    }

    fn failed(&mut self, message: String) -> ConfigPoll {
        if self.last_error.as_deref() == Some(message.as_str()) {
            ConfigPoll::Unchanged
        } else {
            self.last_error = Some(message.clone());
            ConfigPoll::Invalid(message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CursorStyle, StarshipPreset};

    #[test]
    fn starter_toml_round_trips_every_setting_and_keeps_comments_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut original = Settings::default();
        original.appearance.font_family = "Maple Mono NF CN".into();
        original.appearance.font_size = 17.5;
        original.appearance.line_height = 1.25;
        original.appearance.padding = 14.0;
        original.appearance.theme.foreground = "#abcdef".into();
        original.terminal.scrollback = 42_000;
        original.terminal.cursor_style = CursorStyle::Beam;
        original.terminal.cursor_blink = true;
        original.terminal.copy_on_select = true;
        original.terminal.right_click_paste = true;
        original.starship.preset = StarshipPreset::SpaceX;
        original.auto_discover_profiles = false;
        original.profiles.push(crate::Profile {
            id: "work".into(),
            name: "Engineering & ops".into(),
            program: r"C:\Program Files\Git\bin\bash.exe".into(),
            args: vec!["-l".into(), "-i".into()],
            cwd: Some(r"D:\dev\shell".into()),
            env: [("RUST_LOG".into(), "info".into())].into_iter().collect(),
        });
        original.default_profile = Some("work".into());
        original.validate().unwrap();
        original.save_toml(&path).unwrap();
        let on_disk = fs::read_to_string(&path).unwrap();
        assert!(on_disk.starts_with("# RustShell 配置文件\n"));
        assert!(!on_disk.contains("# RustShell configuration"));
        for line in on_disk
            .lines()
            .filter(|line| line.starts_with('#') && line.trim() != "#")
        {
            assert!(
                line.chars()
                    .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character)),
                "starter comments must be written in Chinese: {line}"
            );
        }
        assert!(on_disk.contains("# 终端字号（逻辑像素）。\nfont_size = 17.5\n"));
        assert!(on_disk.contains("# 16 色 ANSI 调色板"));
        assert!(on_disk
            .contains("# 光标形状：`block`（方块）、`beam`（竖线）或 `underline`（下划线）。\n"));
        assert!(on_disk.contains("# Starship 提示符预设"));
        assert!(on_disk.contains("# 终端配置的唯一标识"));
        assert!(on_disk.contains("# 仅对此终端进程追加的环境变量"));
        assert!(on_disk.contains("[[profiles]]"));
        assert!(on_disk.contains("[appearance]"));
        assert!(on_disk.contains("[[profiles]]"));
        assert!(on_disk.contains("font_size = 17.5\n"));
        assert!(on_disk.contains("line_height = 1.25\n"));
        assert_eq!(Settings::load_toml(&path).unwrap(), original);

        // A hand edit keeps its comments and controls the next read.
        let edited = on_disk.replace("font_size = 17.5", "font_size = 21.0\n# keep me");
        fs::write(&path, &edited).unwrap();
        let loaded = Settings::load_toml(&path).unwrap();
        assert_eq!(loaded.appearance.font_size, 21.0);
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    }

    #[test]
    fn partial_toml_uses_defaults_and_reports_unknown_keys_with_a_path() {
        let path = Path::new("memory.toml");
        let parsed = Settings::parse_toml(
            "version = 1\n[appearance]\nfont_size = 19.0\n[starship]\npreset = \"night\"\n",
            path,
        )
        .unwrap();
        assert_eq!(parsed.appearance.font_size, 19.0);
        assert_eq!(
            parsed.appearance.font_family,
            Settings::default().appearance.font_family
        );
        assert_eq!(parsed.starship.preset, StarshipPreset::Night);

        let typo = Settings::parse_toml("[appearnce]\nfont_size = 20\n", path).unwrap_err();
        assert!(typo
            .to_string()
            .contains("unknown configuration key `appearnce`"));
        let nested = Settings::parse_toml("[appearance]\nfnot_size = 20\n", path).unwrap_err();
        assert!(nested.to_string().contains("appearance.fnot_size"));
        let profile = Settings::parse_toml("[[profiles]]\nid = \"x\"\nprogram = \"pwsh\"\nname = \"X\"\n[profiles.env]\nPATH = 33\n", path).unwrap_err();
        assert!(profile.to_string().contains("invalid configuration"));
        let bad_enum =
            Settings::parse_toml("[starship]\npreset = \"orbital\"\n", path).unwrap_err();
        assert!(bad_enum.to_string().contains("invalid configuration"));
    }

    #[test]
    fn invalid_values_and_future_versions_are_not_accepted() {
        let path = Path::new("memory.toml");
        for text in [
            "[appearance]\nfont_size = 4.0\n",
            "[appearance]\nfont_size = nan\n",
            "[terminal]\nscrollback = 1000001\n",
            "[appearance.theme]\nbackground = \"red\"\n",
            "version = 2\n",
        ] {
            assert!(Settings::parse_toml(text, path).is_err(), "{text}");
        }
        let syntax = Settings::parse_toml("[appearance\nfont_size=12", path).unwrap_err();
        assert!(syntax.to_string().contains("invalid TOML"));
    }

    #[test]
    fn create_once_then_never_overwrite_hand_edited_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        let first = Settings::load_gui(&path).unwrap();
        assert!(first.auto_discover_profiles);
        let original = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            original.replace("font_size = 15.0", "font_size = 22.0"),
        )
        .unwrap();
        let edited = fs::read(&path).unwrap();
        let second = Settings::load_gui(&path).unwrap();
        assert_eq!(second.appearance.font_size, 22.0);
        assert_eq!(fs::read(&path).unwrap(), edited);
        // No temporary file is left beside the final document.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn legacy_json_is_migrated_once_and_explicit_json_stays_readable() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("settings.json");
        let config = dir.path().join("config.toml");
        let mut old = Settings::default();
        old.appearance.font_size = 18.0;
        old.starship.preset = StarshipPreset::Mono;
        old.profiles.push(crate::Profile {
            id: "legacy".into(),
            name: "Legacy".into(),
            program: "pwsh.exe".into(),
            ..crate::Profile::default()
        });
        old.default_profile = Some("legacy".into());
        old.save(&legacy).unwrap();
        let before = fs::read(&legacy).unwrap();
        let migrated = Settings::ensure_gui_config(&config, &legacy).unwrap();
        assert_eq!(migrated.appearance.font_size, 18.0);
        assert_eq!(migrated.starship.preset, StarshipPreset::Mono);
        assert_eq!(migrated.profiles[0].id, "legacy");
        assert!(fs::read_to_string(&config)
            .unwrap()
            .contains("font_size = 18.0"));
        assert_eq!(
            fs::read(&legacy).unwrap(),
            before,
            "legacy backup is untouched"
        );
        // A later edit to the legacy file cannot undo changes in config.toml.
        fs::write(
            &config,
            fs::read_to_string(&config)
                .unwrap()
                .replace("font_size = 18.0", "font_size = 20.0"),
        )
        .unwrap();
        let after = Settings::ensure_gui_config(&config, &legacy).unwrap();
        assert_eq!(after.appearance.font_size, 20.0);

        let explicit_json = dir.path().join("explicit.json");
        old.save(&explicit_json).unwrap();
        let loaded = Settings::load_gui(&explicit_json).unwrap();
        assert_eq!(loaded.appearance.font_size, 18.0);
    }

    #[test]
    fn watcher_reloads_valid_edits_rejects_bad_saves_and_recovers_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let initial = Settings::default();
        initial.save_toml(&path).unwrap();
        let initial_bytes = fs::read(&path).unwrap();
        let mut watcher = ConfigWatcher::new(path.clone(), initial_bytes.clone());
        assert_eq!(watcher.poll(), ConfigPoll::Unchanged);
        let valid = String::from_utf8(initial_bytes)
            .unwrap()
            .replace("font_size = 15.0", "font_size = 20.0");
        fs::write(&path, &valid).unwrap();
        assert_eq!(
            watcher.poll(),
            ConfigPoll::Reloaded(Box::new(Settings::load_toml(&path).unwrap()))
        );
        assert_eq!(watcher.poll(), ConfigPoll::Unchanged);

        let broken = valid.replace("font_size = 20.0", "font_size = \"huge\"");
        fs::write(&path, &broken).unwrap();
        let first = watcher.poll();
        assert!(
            matches!(first, ConfigPoll::Invalid(ref message) if message.contains("invalid configuration"))
        );
        assert_eq!(
            watcher.poll(),
            ConfigPoll::Unchanged,
            "one diagnostic per bad snapshot"
        );

        fs::write(&path, valid.replace("font_size = 20.0", "font_size = 23.0")).unwrap();
        let reloaded = watcher.poll();
        assert!(matches!(reloaded, ConfigPoll::Reloaded(ref s) if s.appearance.font_size == 23.0));
        // Even restoring the exact previously active bytes is a recovery.
        let active_bytes = fs::read(&path).unwrap();
        fs::write(&path, "{ broken").unwrap();
        assert!(matches!(watcher.poll(), ConfigPoll::Invalid(_)));
        fs::write(&path, &active_bytes).unwrap();
        assert!(matches!(watcher.poll(), ConfigPoll::Reloaded(_)));
        fs::write(&path, &active_bytes).unwrap();
        assert_eq!(watcher.poll(), ConfigPoll::Unchanged);
        fs::remove_file(&path).unwrap();
        assert!(
            matches!(watcher.poll(), ConfigPoll::Invalid(ref message) if message.contains("cannot read configuration"))
        );
    }

    #[test]
    fn starter_document_writes_short_floats_and_reloads_to_the_same_values() {
        let mut settings = Settings {
            auto_discover_profiles: false,
            ..Settings::default()
        };
        settings.appearance.font_size = 17.3;
        let text = settings.to_config_toml().unwrap();
        assert!(text.contains("font_size = 17.3\n"), "{text}");
        assert!(text.contains("line_height = 1.34\n"), "{text}");
        assert!(text.contains("padding = 10.0\n"), "{text}");
        assert_eq!(
            Settings::parse_toml(&text, Path::new("memory.toml")).unwrap(),
            settings
        );
    }
}
