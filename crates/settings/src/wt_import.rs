//! Import the portable, documented subset of Windows Terminal settings.
//!
//! This is deliberately an importer, not a second settings schema. It parses
//! Windows Terminal's JSON-with-comments dialect into ordinary JSON first,
//! translates the fields RustShell can represent, and reports every field it
//! leaves behind. Importing never reads or writes a file by itself.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use rustshell_term_core::RgbColor;
use serde_json::{Map, Value};

use super::{parse_hex_color, CursorStyle, Settings, SettingsError, ThemeConfig};

const PROFILE_KEYS: &[&str] = &[
    "guid",
    "name",
    "commandline",
    "startingDirectory",
    "hidden",
    "colorScheme",
    "font",
    "cursorShape",
];
const DEFAULT_PROFILE_KEYS: &[&str] = &["font", "cursorShape", "colorScheme", "startingDirectory"];
const FONT_KEYS: &[&str] = &["face", "size"];
const SCHEME_COLOR_KEYS: &[&str] = &[
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "purple",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightPurple",
    "brightCyan",
    "brightWhite",
];

/// One diagnostic emitted while importing another application's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportIssue {
    pub path: String,
    pub detail: String,
}

/// A user-presentable account of what was imported and what was left intact.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Fields and profiles written into the candidate `Settings`.
    pub applied: Vec<String>,
    /// Known Windows Terminal fields that RustShell does not implement yet.
    pub unsupported: Vec<ImportIssue>,
    /// Values that were malformed, ambiguous, or skipped for another reason.
    pub warnings: Vec<ImportIssue>,
}

impl ImportReport {
    fn applied(&mut self, message: impl Into<String>) {
        self.applied.push(message.into());
    }

    fn unsupported(&mut self, path: impl Into<String>, detail: impl Into<String>) {
        self.unsupported.push(ImportIssue {
            path: path.into(),
            detail: detail.into(),
        });
    }

    fn warn(&mut self, path: impl Into<String>, detail: impl Into<String>) {
        self.warnings.push(ImportIssue {
            path: path.into(),
            detail: detail.into(),
        });
    }

    /// Plain text with stable prefixes. The CLI prints this directly; keeping
    /// formatting here also makes reports in tests and future UIs identical.
    pub fn render_text(&self) -> String {
        let mut output = String::new();
        for message in &self.applied {
            let _ = writeln!(output, "[已导入] {message}");
        }
        for issue in &self.unsupported {
            let _ = writeln!(output, "[未支持] {}：{}", issue.path, issue.detail);
        }
        for issue in &self.warnings {
            let _ = writeln!(output, "[注意] {}：{}", issue.path, issue.detail);
        }
        output
    }
}

/// Candidate RustShell settings and the audit trail for a Windows Terminal
/// import. The candidate has been validated but is not persisted.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowsTerminalImport {
    pub settings: Settings,
    pub report: ImportReport,
}

/// Convert Windows Terminal settings text and merge the result into `base`.
///
/// Imported profiles use ids of the form `wt-<normalised GUID>` (or
/// `wt-profile-<index>` for legacy entries without a GUID). Re-importing
/// replaces profiles with those ids; all other existing profiles, including
/// the automatically discovered shells, are preserved.
pub fn import_windows_terminal(
    text: &str,
    base: &Settings,
) -> Result<WindowsTerminalImport, SettingsError> {
    let json = strip_jsonc(text);
    let root: Value = serde_json::from_str(&json).map_err(|source| {
        SettingsError::Invalid(format!(
            "Windows Terminal settings JSON is invalid: {source}"
        ))
    })?;
    let object = root.as_object().ok_or_else(|| {
        SettingsError::Invalid("Windows Terminal settings must be a JSON object".into())
    })?;

    let mut candidate = base.clone();
    let mut report = ImportReport::default();
    let default_guid = default_guid(object, &mut report);

    let mut schemes = BTreeMap::new();
    match object.get("schemes") {
        None | Some(Value::Null) => {}
        Some(Value::Array(entries)) => {
            for (index, entry) in entries.iter().enumerate() {
                let path = format!("schemes[{index}]");
                if let Some((name, theme)) = parse_scheme(entry, &path, &mut report) {
                    match schemes.entry(name) {
                        Entry::Occupied(existing) => {
                            report.warn(
                                format!("{path}.name"),
                                format!("配色方案“{}”重复，保留先出现的定义。", existing.key()),
                            );
                        }
                        Entry::Vacant(slot) => {
                            slot.insert(theme);
                        }
                    }
                }
            }
        }
        Some(_) => report.warn("schemes", "应为数组，已忽略。"),
    }

    let mut defaults = ProfileDefaults::default();
    let mut list: Option<&Vec<Value>> = None;
    let mut list_prefix = "profiles";
    match object.get("profiles") {
        None | Some(Value::Null) => {}
        Some(Value::Array(entries)) => {
            list = Some(entries);
            list_prefix = "profiles";
        }
        Some(Value::Object(profiles)) => {
            for key in profiles.keys() {
                if key != "defaults" && key != "list" {
                    report.unsupported(
                        format!("profiles.{key}"),
                        "当前导入器只读取 profiles.defaults 与 profiles.list。",
                    );
                }
            }
            match profiles.get("defaults") {
                None | Some(Value::Null) => {}
                Some(Value::Object(raw)) => {
                    defaults = parse_defaults(raw, "profiles.defaults", &mut report);
                }
                Some(_) => report.warn("profiles.defaults", "应为对象，已忽略。"),
            }
            match profiles.get("list") {
                None | Some(Value::Null) => {
                    report.warn("profiles.list", "没有终端配置列表。");
                }
                Some(Value::Array(entries)) => {
                    list = Some(entries);
                    list_prefix = "profiles.list";
                }
                Some(_) => report.warn("profiles.list", "应为数组，已忽略。"),
            }
        }
        Some(_) => report.warn("profiles", "应为数组或包含 defaults/list 的对象，已忽略。"),
    }

    let mut chosen_font = defaults.font.clone();
    let mut chosen_cursor = defaults.cursor_style;
    let mut chosen_scheme = defaults.color_scheme.clone();
    let mut default_profile_id = None;
    let mut default_matched = false;
    let mut seen_ids = BTreeSet::new();

    for (index, raw) in list.into_iter().flatten().enumerate() {
        let path = format!("{list_prefix}[{index}]");
        let Some(profile) = raw.as_object() else {
            report.warn(path, "终端配置应为对象，已跳过。");
            continue;
        };
        for key in profile.keys() {
            if !PROFILE_KEYS.contains(&key.as_str()) {
                report.unsupported(
                    format!("{path}.{key}"),
                    "此终端配置属性在 RustShell 中没有对应项。",
                );
            }
        }

        let guid = parse_guid(profile.get("guid"), &format!("{path}.guid"), &mut report);
        let is_default =
            matches!((&guid, &default_guid), (Some(guid), Some(default)) if guid == default);
        if is_default {
            default_matched = true;
        }

        if profile.get("hidden").and_then(Value::as_bool) == Some(true) {
            report.warn(path, "Windows Terminal 将此项标记为隐藏，已跳过。");
            continue;
        }
        if let Some(hidden) = profile.get("hidden") {
            if !hidden.is_boolean() && !hidden.is_null() {
                report.warn(format!("{path}.hidden"), "应为布尔值，按非隐藏处理。");
            }
        }

        let Some(commandline) = profile
            .get("commandline")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|line| !line.is_empty())
        else {
            report.warn(
                format!("{path}.commandline"),
                "缺少可直接启动的命令行；动态 source 配置需要由对应的 shell 实现展开，已跳过。",
            );
            continue;
        };
        let args = match split_windows_command_line(commandline) {
            Ok(args) if !args.is_empty() && !args[0].is_empty() => args,
            Ok(_) => {
                report.warn(format!("{path}.commandline"), "命令行为空，已跳过。");
                continue;
            }
            Err(detail) => {
                report.warn(format!("{path}.commandline"), format!("{detail}，已跳过。"));
                continue;
            }
        };
        if args.iter().any(|arg| arg.contains('\0')) {
            report.warn(
                format!("{path}.commandline"),
                "命令行包含 NUL 字符，已跳过。",
            );
            continue;
        }
        let program = args[0].clone();
        let args = args[1..].to_vec();

        let font = parse_font(profile.get("font"), &format!("{path}.font"), &mut report);
        let cursor = parse_cursor(
            profile.get("cursorShape"),
            &format!("{path}.cursorShape"),
            &mut report,
        );
        let scheme = parse_scheme_name(
            profile.get("colorScheme"),
            &format!("{path}.colorScheme"),
            &mut report,
        );

        if is_default {
            if font.face.is_some() {
                chosen_font.face = font.face.clone();
            }
            if font.size.is_some() {
                chosen_font.size = font.size;
            }
            if cursor.is_some() {
                chosen_cursor = cursor;
            }
            if scheme.is_some() {
                chosen_scheme = scheme;
            }
        } else {
            let has_font_override = profile
                .get("font")
                .and_then(Value::as_object)
                .is_some_and(|font| font.keys().any(|key| FONT_KEYS.contains(&key.as_str())));
            if has_font_override {
                report.warn(
                    format!("{path}.font"),
                    "RustShell 当前只有全局字体；此配置的字体覆盖未导入。",
                );
            }
            if profile
                .get("cursorShape")
                .is_some_and(|value| !value.is_null())
            {
                report.warn(
                    format!("{path}.cursorShape"),
                    "RustShell 当前只有全局光标样式；此配置的覆盖值未导入。",
                );
            }
            if scheme.is_some() {
                report.warn(
                    format!("{path}.colorScheme"),
                    "RustShell 当前只有全局配色；此配置的配色覆盖未导入。",
                );
            }
        }

        let cwd = if profile.contains_key("startingDirectory") {
            parse_directory(profile.get("startingDirectory"), &path, &mut report)
        } else {
            defaults.cwd.clone()
        };
        let id = match &guid {
            Some(guid) => format!("wt-{guid}"),
            None => format!("wt-profile-{}", index + 1),
        };
        if !seen_ids.insert(id.clone()) {
            report.warn(
                format!("{path}.guid"),
                format!("终端配置 id“{id}”重复，保留先出现的配置。"),
            );
            continue;
        }
        let name = match profile.get("name").and_then(Value::as_str) {
            Some(name) if !name.trim().is_empty() && !name.contains('\0') => name.trim().to_owned(),
            _ => {
                report.warn(format!("{path}.name"), "缺少有效名称，已按程序名生成。");
                fallback_profile_name(&program)
            }
        };
        let imported = super::Profile {
            id: id.clone(),
            name: name.clone(),
            program,
            args,
            cwd,
            env: BTreeMap::new(),
        };
        if candidate.profile(&id).is_some() {
            report.applied(format!("覆盖同 id 的终端配置 {id}（{name}）"));
        }
        candidate.profiles.retain(|existing| existing.id != id);
        candidate.profiles.push(imported);
        report.applied(format!("终端配置 {id} ← “{name}”"));
        if is_default {
            default_profile_id = Some(id);
        }
    }

    if let Some(guid) = default_guid {
        if !default_matched {
            report.warn(
                "defaultProfile",
                format!("未找到 GUID 为“{guid}”的可用终端配置；保留原有默认项。"),
            );
        }
    }

    if !seen_ids.is_empty() {
        if let Some(face) = chosen_font.face {
            candidate.appearance.font_family = face.clone();
            report.applied(format!("appearance.font_family = {face}"));
        }
        if let Some(size) = chosen_font.size {
            candidate.appearance.font_size = size;
            report.applied(format!(
                "appearance.font_size = {size}（由 Windows Terminal 点值换算为 DIP）"
            ));
        }
        if let Some(cursor) = chosen_cursor {
            candidate.terminal.cursor_style = cursor;
            report.applied(format!(
                "terminal.cursor_style = {}",
                match cursor {
                    CursorStyle::Block => "block",
                    CursorStyle::Beam => "beam",
                    CursorStyle::Underline => "underline",
                }
            ));
        }
        if let Some(name) = chosen_scheme {
            if let Some(theme) = schemes.get(&name) {
                candidate.appearance.theme = theme.clone();
                report.applied(format!("appearance.theme ← 配色方案“{name}”"));
            } else {
                report.warn(
                    "colorScheme",
                    format!("找不到默认配置引用的配色方案“{name}”；保留原有主题。"),
                );
            }
        }
    }

    match object.get("copyOnSelect") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(value)) => {
            candidate.terminal.copy_on_select = *value;
            report.applied(format!("terminal.copy_on_select = {value}"));
        }
        Some(_) => report.warn("copyOnSelect", "应为布尔值，已忽略。"),
    }

    if let Some(id) = default_profile_id {
        candidate.default_profile = Some(id.clone());
        report.applied(format!("default_profile = {id}"));
    } else {
        // Preserve a valid existing default. A brand-new import falls back to
        // the same deterministic preference order as normal discovery.
        candidate.choose_default_profile();
    }

    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "$schema" | "defaultProfile" | "profiles" | "schemes" | "copyOnSelect"
        ) {
            report.unsupported(
                key,
                "该顶层设置没有对应的 RustShell 行为；原配置文件不会被改写。",
            );
        }
    }

    candidate.validate()?;
    Ok(WindowsTerminalImport {
        settings: candidate,
        report,
    })
}

#[derive(Clone, Debug, Default)]
struct FontValues {
    face: Option<String>,
    /// Converted to device-independent pixels (Windows Terminal uses points).
    size: Option<f32>,
}

#[derive(Clone, Debug, Default)]
struct ProfileDefaults {
    font: FontValues,
    cursor_style: Option<CursorStyle>,
    cwd: Option<String>,
    color_scheme: Option<String>,
}

fn parse_defaults(
    raw: &Map<String, Value>,
    path: &str,
    report: &mut ImportReport,
) -> ProfileDefaults {
    for key in raw.keys() {
        if !DEFAULT_PROFILE_KEYS.contains(&key.as_str()) {
            report.unsupported(
                format!("{path}.{key}"),
                "profiles.defaults 中的此属性没有对应的全局设置。",
            );
        }
    }
    ProfileDefaults {
        font: parse_font(raw.get("font"), &format!("{path}.font"), report),
        cursor_style: parse_cursor(
            raw.get("cursorShape"),
            &format!("{path}.cursorShape"),
            report,
        ),
        cwd: parse_directory(raw.get("startingDirectory"), path, report),
        color_scheme: parse_scheme_name(
            raw.get("colorScheme"),
            &format!("{path}.colorScheme"),
            report,
        ),
    }
}

fn parse_font(raw: Option<&Value>, path: &str, report: &mut ImportReport) -> FontValues {
    let mut values = FontValues::default();
    let Some(raw) = raw.filter(|value| !value.is_null()) else {
        return values;
    };
    let Some(font) = raw.as_object() else {
        report.warn(path, "应为包含 face/size 的对象，已忽略。");
        return values;
    };
    for key in font.keys() {
        if !FONT_KEYS.contains(&key.as_str()) {
            report.unsupported(
                format!("{path}.{key}"),
                "RustShell 当前只读取字体 face 与 size。",
            );
        }
    }
    match font.get("face") {
        None | Some(Value::Null) => {}
        Some(Value::String(face)) if !face.trim().is_empty() && !face.contains('\0') => {
            values.face = Some(face.trim().to_owned());
        }
        Some(_) => report.warn(format!("{path}.face"), "字体名应为非空字符串，已忽略。"),
    }
    match font.get("size") {
        None | Some(Value::Null) => {}
        Some(Value::Number(points)) => {
            let converted = points
                .as_f64()
                .map(|points| (points * 96.0 / 72.0 * 100.0).round() / 100.0)
                .filter(|dip| dip.is_finite());
            match converted {
                Some(dip) if (6.0..=96.0).contains(&dip) => values.size = Some(dip as f32),
                _ => report.warn(
                    format!("{path}.size"),
                    "换算后的字号超出 RustShell 支持的 6–96 DIP，已忽略。",
                ),
            }
        }
        Some(_) => report.warn(format!("{path}.size"), "字号应为数值，已忽略。"),
    }
    values
}

fn parse_cursor(raw: Option<&Value>, path: &str, report: &mut ImportReport) -> Option<CursorStyle> {
    let raw = raw.filter(|value| !value.is_null())?;
    let Some(name) = raw.as_str() else {
        report.warn(path, "光标样式应为字符串，已忽略。");
        return None;
    };
    match name.to_ascii_lowercase().as_str() {
        "filledbox" => Some(CursorStyle::Block),
        "bar" => Some(CursorStyle::Beam),
        "underscore" => Some(CursorStyle::Underline),
        "vintage" | "emptybox" | "doubleunderscore" => {
            report.unsupported(path, format!("光标样式“{name}”尚未映射，保留原设置。"));
            None
        }
        _ => {
            report.warn(path, format!("未知光标样式“{name}”，已忽略。"));
            None
        }
    }
}

fn parse_scheme_name(raw: Option<&Value>, path: &str, report: &mut ImportReport) -> Option<String> {
    let raw = raw.filter(|value| !value.is_null())?;
    match raw.as_str() {
        Some(name) if !name.trim().is_empty() => Some(name.trim().to_owned()),
        _ => {
            report.warn(path, "配色方案名应为非空字符串，已忽略。");
            None
        }
    }
}

fn parse_directory(raw: Option<&Value>, path: &str, report: &mut ImportReport) -> Option<String> {
    let raw = raw.filter(|value| !value.is_null())?;
    let Some(directory) = raw.as_str() else {
        report.warn(
            format!("{path}.startingDirectory"),
            "起始目录应为字符串，已忽略。",
        );
        return None;
    };
    let directory = directory.trim();
    if directory.is_empty() {
        return None;
    }
    if directory.contains('\0') {
        report.warn(
            format!("{path}.startingDirectory"),
            "起始目录含 NUL 字符，已忽略。",
        );
        return None;
    }
    if directory == "~" {
        Some("%USERPROFILE%".to_owned())
    } else if let Some(rest) = directory
        .strip_prefix("~\\")
        .or_else(|| directory.strip_prefix("~/"))
    {
        Some(format!("%USERPROFILE%\\{rest}"))
    } else {
        Some(directory.to_owned())
    }
}

fn parse_guid(raw: Option<&Value>, path: &str, report: &mut ImportReport) -> Option<String> {
    let raw = raw.filter(|value| !value.is_null())?;
    let Some(text) = raw.as_str() else {
        report.warn(path, "guid 应为字符串，已按序号生成 id。");
        return None;
    };
    let guid = normalise_guid(text);
    if guid.is_none() {
        report.warn(path, "guid 为空或包含不支持的字符，已按序号生成 id。");
    }
    guid
}

fn default_guid(object: &Map<String, Value>, report: &mut ImportReport) -> Option<String> {
    let raw = object.get("defaultProfile")?.as_str()?;
    let guid = normalise_guid(raw);
    if guid.is_none() {
        report.warn("defaultProfile", "默认配置 GUID 无效，保留原有默认项。");
    }
    guid
}

fn normalise_guid(text: &str) -> Option<String> {
    let trimmed = text.trim().trim_start_matches('{').trim_end_matches('}');
    let mut result = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            result.push(ch.to_ascii_lowercase());
        } else {
            return None;
        }
    }
    (!result.is_empty()).then_some(result)
}

fn fallback_profile_name(program: &str) -> String {
    let leaf = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let stem = leaf
        .strip_suffix(".exe")
        .or_else(|| leaf.strip_suffix(".EXE"))
        .unwrap_or(leaf);
    if stem.is_empty() {
        "Windows Terminal 配置".to_owned()
    } else {
        format!("Windows Terminal {stem}")
    }
}

fn parse_scheme(
    raw: &Value,
    path: &str,
    report: &mut ImportReport,
) -> Option<(String, ThemeConfig)> {
    let Some(object) = raw.as_object() else {
        report.warn(path, "配色方案应为对象，已跳过。");
        return None;
    };
    for key in object.keys() {
        if key != "name"
            && key != "foreground"
            && key != "background"
            && key != "cursorColor"
            && key != "selectionBackground"
            && !SCHEME_COLOR_KEYS.contains(&key.as_str())
        {
            report.unsupported(
                format!("{path}.{key}"),
                "配色方案中的此属性没有对应的 RustShell 主题字段。",
            );
        }
    }
    let Some(name) = object
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
    else {
        report.warn(format!("{path}.name"), "配色方案缺少有效名称，已跳过。");
        return None;
    };
    let defaults = ThemeConfig::default();
    let foreground = scheme_color(object, "foreground", path, &defaults.foreground, report);
    let background = scheme_color(object, "background", path, &defaults.background, report);
    let cursor = scheme_color(object, "cursorColor", path, &foreground, report);
    let selection = scheme_color(
        object,
        "selectionBackground",
        path,
        &defaults.selection,
        report,
    );
    let mut palette = defaults.palette;
    for (slot, key) in SCHEME_COLOR_KEYS.iter().enumerate() {
        palette[slot] = scheme_color(object, key, path, &palette[slot], report);
    }
    Some((
        name.clone(),
        ThemeConfig {
            name,
            foreground,
            background,
            cursor,
            selection,
            palette,
        },
    ))
}

fn scheme_color(
    object: &Map<String, Value>,
    key: &str,
    path: &str,
    fallback: &str,
    report: &mut ImportReport,
) -> String {
    let Some(raw) = object.get(key).filter(|value| !value.is_null()) else {
        return fallback.to_owned();
    };
    let Some(text) = raw.as_str() else {
        report.warn(
            format!("{path}.{key}"),
            format!("颜色应为十六进制字符串，使用回退色 {fallback}。"),
        );
        return fallback.to_owned();
    };
    match parse_hex_color(text) {
        Ok(RgbColor { r, g, b }) => format!("#{r:02x}{g:02x}{b:02x}"),
        Err(error) => {
            report.warn(
                format!("{path}.{key}"),
                format!("{error}，使用回退色 {fallback}。"),
            );
            fallback.to_owned()
        }
    }
}

/// Strip JavaScript comments and trailing commas outside strings. Windows
/// Terminal's settings files are JSONC; byte offsets and line breaks are kept
/// so serde's parse errors still point to the right line and column.
fn strip_jsonc(text: &str) -> String {
    let source = text.strip_prefix('\u{feff}').unwrap_or(text).as_bytes();
    let mut without_comments = Vec::with_capacity(source.len());
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < source.len() {
        let byte = source[index];
        if in_string {
            without_comments.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            without_comments.push(byte);
            index += 1;
        } else if byte == b'/' && source.get(index + 1) == Some(&b'/') {
            without_comments.extend_from_slice(b"  ");
            index += 2;
            while index < source.len() && source[index] != b'\n' {
                if source[index] != b'\r' {
                    without_comments.push(b' ');
                } else {
                    without_comments.push(b'\r');
                }
                index += 1;
            }
        } else if byte == b'/' && source.get(index + 1) == Some(&b'*') {
            without_comments.extend_from_slice(b"  ");
            index += 2;
            while index < source.len() {
                if source[index] == b'*' && source.get(index + 1) == Some(&b'/') {
                    without_comments.extend_from_slice(b"  ");
                    index += 2;
                    break;
                }
                if source[index] == b'\r' || source[index] == b'\n' {
                    without_comments.push(source[index]);
                } else {
                    without_comments.push(b' ');
                }
                index += 1;
            }
        } else {
            without_comments.push(byte);
            index += 1;
        }
    }

    let mut result = without_comments.clone();
    in_string = false;
    escaped = false;
    for index in 0..without_comments.len() {
        let byte = without_comments[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        if byte == b'"' {
            in_string = true;
        } else if byte == b',' {
            let next = without_comments[index + 1..]
                .iter()
                .copied()
                .find(|candidate| !candidate.is_ascii_whitespace());
            if matches!(next, Some(b'}' | b']')) {
                result[index] = b' ';
            }
        }
    }
    String::from_utf8(result).expect("replacing ASCII bytes in UTF-8 preserves validity")
}

/// Split a Windows command line with the usual backslash/quote rules.
fn split_windows_command_line(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut backslashes = 0usize;
    for ch in text.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        if ch == '"' {
            for _ in 0..backslashes / 2 {
                current.push('\\');
            }
            if backslashes % 2 == 1 {
                current.push('"');
            } else {
                in_quotes = !in_quotes;
            }
            backslashes = 0;
            started = true;
            continue;
        }
        if !in_quotes && matches!(ch, ' ' | '\t') {
            for _ in 0..backslashes {
                current.push('\\');
            }
            backslashes = 0;
            if started {
                args.push(std::mem::take(&mut current));
                started = false;
            }
            continue;
        }
        for _ in 0..backslashes {
            current.push('\\');
        }
        backslashes = 0;
        current.push(ch);
        started = true;
    }
    if in_quotes {
        return Err("命令行的引号未闭合".to_owned());
    }
    for _ in 0..backslashes {
        current.push('\\');
    }
    if started {
        args.push(current);
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_settings() -> Settings {
        let mut settings = Settings::default();
        settings.profiles.push(super::super::Profile {
            id: "pwsh".to_owned(),
            name: "已发现的 PowerShell 7".to_owned(),
            program: r"C:\Program Files\PowerShell\7\pwsh.exe".to_owned(),
            args: vec!["-NoLogo".to_owned()],
            ..super::super::Profile::default()
        });
        settings.default_profile = Some("pwsh".to_owned());
        settings
    }

    const FIXTURE: &str = "\u{feff}{\n\
        // 注释里的引号 \" 与逗号, 不应影响字符串。\n\
        \"$schema\": \"https://aka.ms/terminal-profiles-schema\",\n\
        \"defaultProfile\": \"{61C54BBD-C2C6-5271-96E7-009A87FF44BF}\",\n\
        \"copyOnSelect\": true,\n\
        \"initialCols\": 120,\n\
        \"themes\": [],\n\
        \"profiles\": {\n\
          \"defaults\": {\n\
            \"font\": { \"face\": \"Cascadia Mono\", \"size\": 10.5, \"weight\": \"normal\", },\n\
            \"startingDirectory\": \"~/default\",\n\
            \"colorScheme\": \"Aurora Test\",\n\
          },\n\
          \"list\": [\n\
            /* 默认配置：它的字体、光标与配色覆盖成为全局设置。 */\n\
            {\n\
              \"guid\": \"{61C54BBD-C2C6-5271-96E7-009A87FF44BF}\",\n\
              \"name\": \"PowerShell 导入\",\n\
              \"commandline\": \"\\\"C:\\\\Program Files\\\\PowerShell\\\\7\\\\pwsh.exe\\\" -NoLogo -NoProfile -Command Write-Output hello\",\n\
              \"startingDirectory\": \"~/work\",\n\
              \"font\": { \"face\": \"Cascadia Code\", \"size\": 12 },\n\
              \"cursorShape\": \"bar\",\n\
              \"colorScheme\": \"Aurora Test\",\n\
            },\n\
            {\n\
              \"guid\": \"{0CAA0DAD-35BE-5F56-A8FF-AFCEEEAA6101}\",\n\
              \"name\": \"CMD Import\",\n\
              \"commandline\": \"%SystemRoot%\\\\System32\\\\cmd.exe /D /Q /K \\\"echo hello world\\\"\",\n\
              \"font\": { \"face\": \"Consolas\", \"size\": 14 },\n\
              \"cursorShape\": \"underscore\",\n\
              \"colorScheme\": \"Aurora Test\",\n\
              \"icon\": \"ms-appx:///ProfileIcons/cmd.png\",\n\
            },\n\
            { \"guid\": \"{DEADBEEF-0000-0000-0000-000000000001}\", \"name\": \"Hidden One\", \"commandline\": \"cmd.exe\", \"hidden\": true },\n\
            { \"guid\": \"{DEADBEEF-0000-0000-0000-000000000002}\", \"name\": \"Dynamic\", \"source\": \"Windows.Terminal.Wsl\" },\n\
          ],\n\
        },\n\
        \"schemes\": [\n\
          {\n\
            \"name\": \"Aurora Test\",\n\
            \"background\": \"#010203\",\n\
            \"foreground\": \"#fafafa\",\n\
            \"cursorColor\": \"#AA00FF\",\n\
            \"selectionBackground\": \"#223344\",\n\
            \"red\": \"#ff0000\",\n\
            \"brightRed\": \"#ff5555\",\n\
            \"green\": \"#00ff00\",\n\
            \"camp\": \"#ffffff\",\n\
          },\n\
          { \"red\": \"#ff0000\" },\n\
        ],\n\
        // 文件末尾的注释与尾逗号也属于 Windows Terminal 的实际格式。\n\
    }\n";

    #[test]
    fn imports_documented_fields_and_preserves_existing_profiles() {
        let base = base_settings();
        let imported = import_windows_terminal(FIXTURE, &base).expect("fixture imports");
        let settings = &imported.settings;
        let report = &imported.report;

        assert_eq!(
            settings.profiles.len(),
            3,
            "discovered pwsh + two usable imports"
        );
        assert_eq!(settings.profiles[0], base.profiles[0]);
        assert!(settings.profile("pwsh").is_some());
        assert_eq!(
            settings.default_profile.as_deref(),
            Some("wt-61c54bbd-c2c6-5271-96e7-009a87ff44bf")
        );
        let profile = settings
            .profile("wt-61c54bbd-c2c6-5271-96e7-009a87ff44bf")
            .unwrap();
        assert_eq!(profile.name, "PowerShell 导入");
        assert_eq!(profile.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(
            profile.args,
            ["-NoLogo", "-NoProfile", "-Command", "Write-Output", "hello"]
        );
        assert_eq!(profile.cwd.as_deref(), Some(r"%USERPROFILE%\work"));
        assert!(profile.env.is_empty());

        let cmd = settings
            .profile("wt-0caa0dad-35be-5f56-a8ff-afceeeaa6101")
            .unwrap();
        assert_eq!(cmd.name, "CMD Import");
        assert_eq!(cmd.program, r"%SystemRoot%\System32\cmd.exe");
        assert_eq!(cmd.args, ["/D", "/Q", "/K", "echo hello world"]);
        assert_eq!(cmd.cwd.as_deref(), Some(r"%USERPROFILE%\default"));

        assert_eq!(settings.appearance.font_family, "Cascadia Code");
        assert_eq!(settings.appearance.font_size, 16.0);
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Beam);
        assert!(settings.terminal.copy_on_select);
        let theme = &settings.appearance.theme;
        assert_eq!(theme.name, "Aurora Test");
        assert_eq!(theme.background, "#010203");
        assert_eq!(theme.foreground, "#fafafa");
        assert_eq!(theme.cursor, "#aa00ff");
        assert_eq!(theme.selection, "#223344");
        assert_eq!(theme.palette[1], "#ff0000");
        assert_eq!(theme.palette[9], "#ff5555");
        assert_eq!(theme.palette[2], "#00ff00");
        // A scheme that omits colors uses RustShell's readable defaults for
        // those slots instead of inventing values from the imported palette.
        assert_eq!(theme.palette[0], ThemeConfig::default().palette[0]);

        assert!(report
            .warnings
            .iter()
            .any(|issue| issue.path == "profiles.list[2]" && issue.detail.contains("隐藏")));
        assert!(report
            .warnings
            .iter()
            .any(|issue| issue.path == "profiles.list[3].commandline"
                && issue.detail.contains("命令行")));
        assert!(report.warnings.iter().any(
            |issue| issue.path == "profiles.list[1].font" && issue.detail.contains("全局字体")
        ));
        assert!(report
            .warnings
            .iter()
            .any(|issue| issue.path == "profiles.list[1].cursorShape"));
        assert!(report
            .warnings
            .iter()
            .any(|issue| issue.path == "profiles.list[1].colorScheme"));
        assert!(report
            .warnings
            .iter()
            .any(|issue| issue.path == "schemes[1].name"));
        for path in [
            "initialCols",
            "themes",
            "profiles.defaults.font.weight",
            "profiles.list[1].icon",
            "schemes[0].camp",
        ] {
            assert!(
                report.unsupported.iter().any(|issue| issue.path == path),
                "missing unsupported diagnostic for {path}"
            );
        }
        let rendered = report.render_text();
        assert!(rendered.contains("[已导入] terminal.copy_on_select = true"));
        assert!(rendered.contains("[未支持] initialCols："));
        assert!(rendered.contains("[注意] profiles.list[2]："));

        // Re-importing the same source replaces imported ids in place rather
        // than growing the settings file with duplicate terminal profiles.
        let again = import_windows_terminal(FIXTURE, settings).unwrap().settings;
        assert_eq!(again.profiles, settings.profiles);
        assert_eq!(again.default_profile, settings.default_profile);
    }

    #[test]
    fn imported_candidate_round_trips_through_versioned_settings() {
        let mut candidate = import_windows_terminal(FIXTURE, &base_settings())
            .unwrap()
            .settings;
        candidate.auto_discover_profiles = false;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        candidate.save(&path).unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.version, super::super::CURRENT_VERSION);
        assert_eq!(loaded.default_profile, candidate.default_profile);
        assert_eq!(loaded.appearance, candidate.appearance);
        assert_eq!(loaded.terminal, candidate.terminal);
        assert_eq!(loaded.profiles[0].id, "pwsh");
        assert_eq!(loaded.profiles[1].id, candidate.profiles[1].id);
        assert_eq!(loaded.profiles[1].args, candidate.profiles[1].args);
        assert_eq!(loaded.profiles[1].name, candidate.profiles[1].name);
        assert!(loaded.profiles[1].program.ends_with("pwsh.exe"));
    }

    #[test]
    fn jsonc_comment_stripping_keeps_urls_escaped_quotes_and_line_numbers() {
        let source = "{\r\n  // a comment with \"quotes\"\r\n  \"url\": \"http://example.test/a//b /* literal */\",\r\n  /* multi\r\n     line */ \"items\": [1, 2,],\r\n}\r\n";
        let stripped = strip_jsonc(source);
        assert_eq!(source.lines().count(), stripped.lines().count());
        let parsed: Value = serde_json::from_str(&stripped).unwrap();
        assert_eq!(parsed["url"], "http://example.test/a//b /* literal */");
        assert_eq!(parsed["items"], serde_json::json!([1, 2]));
        let trailing = r#"{"escaped": "a\\\" , ]", "x": true,}"#;
        let parsed: Value = serde_json::from_str(&strip_jsonc(trailing)).unwrap();
        assert_eq!(parsed["escaped"], "a\\\" , ]");
    }

    #[test]
    fn command_line_split_follows_windows_quoting_rules() {
        let args = split_windows_command_line(
            r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo -Command "Write-Output \"hello world\"""#,
        )
        .unwrap();
        assert_eq!(
            args,
            [
                r"C:\Program Files\PowerShell\7\pwsh.exe",
                "-NoLogo",
                "-Command",
                r#"Write-Output "hello world""#,
            ]
        );
        assert_eq!(
            split_windows_command_line(r#"tool.exe a\\b "c:\\d e""#).unwrap(),
            ["tool.exe", r"a\\b", r"c:\\d e"]
        );
        assert_eq!(
            split_windows_command_line(r#""C:\trailing space\\" next"#).unwrap(),
            [r"C:\trailing space\", "next"]
        );
        assert_eq!(
            split_windows_command_line(r#"cmd.exe /C "quoted arg""#).unwrap(),
            ["cmd.exe", "/C", "quoted arg"]
        );
        assert!(split_windows_command_line(r#"cmd.exe "unterminated"#)
            .unwrap_err()
            .contains("引号未闭合"));
        assert!(split_windows_command_line(" \t ").unwrap().is_empty());
    }

    #[test]
    fn malformed_values_are_reported_and_fall_back_to_the_existing_settings() {
        let base = base_settings();
        let source = r##"{
            "defaultProfile": "{missing}",
            "copyOnSelect": "yes",
            "profiles": [
                { "guid": "Alpha", "name": "Bad Colors", "commandline": "tool.exe --flag", "startingDirectory": "~", "colorScheme": "Broken", "font": { "face": "Ok Font", "size": 200 } },
                { "guid": "alpha", "name": "Duplicate Guid", "commandline": "other.exe" },
                { "guid": "Beta", "name": "Not Object" },
                { "guid": "Gamma", "name": 5, "commandline": "  " },
                { "guid": "Delta", "name": "Unclosed", "commandline": "\"unterminated" }
            ],
            "schemes": [
                { "name": "Broken", "background": "not-a-color", "foreground": 5, "red": "#12345" },
                { "name": "Broken", "background": "#ffffff" },
                "not an object"
            ]
        }"##;
        let imported = import_windows_terminal(source, &base).unwrap();
        let report = &imported.report;
        assert!(imported.settings.profile("wt-alpha").is_some());
        assert!(imported.settings.profile("wt-beta").is_none());
        assert!(imported.settings.profile("wt-gamma").is_none());
        assert!(imported.settings.profile("wt-delta").is_none());
        // The only usable profile retains the base defaults except for its
        // explicit directory; malformed overrides never partially apply.
        let alpha = imported.settings.profile("wt-alpha").unwrap();
        assert_eq!(alpha.cwd.as_deref(), Some("%USERPROFILE%"));
        assert_eq!(
            imported.settings.appearance.font_family,
            base.appearance.font_family
        );
        assert_eq!(
            imported.settings.appearance.font_size,
            base.appearance.font_size
        );
        assert_eq!(imported.settings.appearance.theme, base.appearance.theme);
        assert_eq!(imported.settings.terminal, base.terminal);
        assert_eq!(imported.settings.default_profile, base.default_profile);
        for path in [
            "defaultProfile",
            "copyOnSelect",
            "profiles[0].font.size",
            "profiles[0].colorScheme",
            "profiles[1].guid",
            "profiles[2].commandline",
            "profiles[3].commandline",
            "profiles[4].commandline",
            "schemes[0].background",
            "schemes[0].foreground",
            "schemes[0].red",
            "schemes[1].name",
            "schemes[2]",
        ] {
            assert!(
                report.warnings.iter().any(|issue| issue.path == path),
                "missing warning for {path}; got {:#?}",
                report.warnings
            );
        }
    }

    #[test]
    fn invalid_documents_are_rejected_before_any_result_is_returned() {
        let base = base_settings();
        for source in ["{ broken", "[]", ""] {
            let error = import_windows_terminal(source, &base).unwrap_err();
            assert!(matches!(error, SettingsError::Invalid(_)), "{error}");
            assert!(error.to_string().contains("Windows Terminal settings"));
        }
    }

    #[test]
    fn directory_and_colour_conversions_are_bounded() {
        assert_eq!(
            parse_directory(
                Some(&Value::from("~\\子目录")),
                "p",
                &mut ImportReport::default()
            )
            .as_deref(),
            Some("%USERPROFILE%\\子目录")
        );
        assert_eq!(
            parse_directory(
                Some(&Value::from("~/子目录")),
                "p",
                &mut ImportReport::default()
            )
            .as_deref(),
            Some("%USERPROFILE%\\子目录")
        );
        assert_eq!(
            parse_directory(
                Some(&Value::from("C:\\work")),
                "p",
                &mut ImportReport::default()
            )
            .as_deref(),
            Some("C:\\work")
        );
        assert_eq!(
            parse_directory(Some(&Value::Null), "p", &mut ImportReport::default()),
            None
        );
        let mut report = ImportReport::default();
        assert_eq!(
            parse_directory(Some(&Value::from("bad\u{0}path")), "p", &mut report),
            None
        );
        assert_eq!(report.warnings.len(), 1);

        let mut report = ImportReport::default();
        let font = parse_font(
            Some(&serde_json::json!({"face": "  JetBrains Mono  ", "size": 9})),
            "font",
            &mut report,
        );
        assert_eq!(font.face.as_deref(), Some("JetBrains Mono"));
        assert_eq!(font.size, Some(12.0));
        assert!(report.warnings.is_empty() && report.unsupported.is_empty());
    }

    #[test]
    fn a_new_install_without_default_profile_still_gets_a_valid_default() {
        let imported = import_windows_terminal(
            r#"{"profiles":{"list":[{"guid":"only","name":"Only","commandline":"tool.exe","startingDirectory":"C:\\work"}]}}"#,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(imported.settings.profiles.len(), 1);
        assert_eq!(
            imported.settings.default_profile.as_deref(),
            Some("wt-only")
        );
        assert_eq!(
            imported.settings.profiles[0].cwd.as_deref(),
            Some(r"C:\work")
        );
    }
}
