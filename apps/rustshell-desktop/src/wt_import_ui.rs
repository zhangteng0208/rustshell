//! State for the interactive Windows Terminal import preview.
//!
//! Importing and rendering a report are pure settings operations. This module
//! only holds the unsaved candidate while the user reviews it; the application
//! performs the atomic save and promotes the candidate to its live settings.

use std::fs;
use std::path::{Path, PathBuf};

use rustshell_settings::wt_import::{import_windows_terminal, ImportReport, WindowsTerminalImport};
use rustshell_settings::Settings;

/// Number of report rows in a full-height preview. Scrolling is measured in
/// these rows even if a very short window can display fewer of them.
pub const WT_IMPORT_VISIBLE_LINES: usize = 10;
pub const WT_IMPORT_PAGE_LINES: usize = WT_IMPORT_VISIBLE_LINES;
pub const WT_IMPORT_PANEL_HEIGHT: usize = WT_IMPORT_VISIBLE_LINES + 3;
const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub struct WtImportPreview {
    candidate: Settings,
    lines: Vec<String>,
    scroll: usize,
    applied: usize,
    unsupported: usize,
    warnings: usize,
    saved: bool,
    error: Option<String>,
}

impl WtImportPreview {
    pub fn open(source: PathBuf, import: WindowsTerminalImport) -> Self {
        let WindowsTerminalImport { settings, report } = import;
        let (lines, applied, unsupported, warnings) = preview_lines(&source, &report);
        Self {
            candidate: settings,
            lines,
            scroll: 0,
            applied,
            unsupported,
            warnings,
            saved: false,
            error: None,
        }
    }

    pub fn candidate(&self) -> &Settings {
        &self.candidate
    }

    pub fn applied(&self) -> usize {
        self.applied
    }

    pub fn unsupported(&self) -> usize {
        self.unsupported
    }

    pub fn warnings(&self) -> usize {
        self.warnings
    }

    pub fn saved(&self) -> bool {
        self.saved
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn max_scroll(&self) -> usize {
        self.lines.len().saturating_sub(WT_IMPORT_VISIBLE_LINES)
    }

    pub fn visible_lines(&self) -> &[String] {
        let end = self
            .scroll
            .saturating_add(WT_IMPORT_VISIBLE_LINES)
            .min(self.lines.len());
        self.lines.get(self.scroll..end).unwrap_or(&[])
    }

    pub fn scroll_by(&mut self, delta: i32) -> bool {
        let target = (self.scroll as i64 + delta as i64).clamp(0, self.max_scroll() as i64);
        let target = target as usize;
        let changed = target != self.scroll;
        self.scroll = target;
        changed
    }

    pub fn home(&mut self) -> bool {
        let changed = self.scroll != 0;
        self.scroll = 0;
        changed
    }

    pub fn end(&mut self) -> bool {
        let target = self.max_scroll();
        let changed = target != self.scroll;
        self.scroll = target;
        changed
    }

    pub fn mark_saved(&mut self) {
        self.saved = true;
        self.error = None;
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }
}

fn preview_lines(source: &Path, report: &ImportReport) -> (Vec<String>, usize, usize, usize) {
    let mut lines = vec![format!("来源：{}", source.display())];
    let rendered = report.render_text();
    lines.extend(rendered.lines().map(str::to_owned));
    if rendered.is_empty() {
        lines.push("没有可导入的更改。".to_owned());
    }
    (
        lines,
        report.applied.len(),
        report.unsupported.len(),
        report.warnings.len(),
    )
}

/// Read an installed Windows Terminal settings file without modifying it and
/// produce a validated candidate based on RustShell's current settings.
pub fn load_import_candidate(
    source: &Path,
    base: &Settings,
    config_path: &Path,
) -> Result<WindowsTerminalImport, String> {
    let source_real = fs::canonicalize(source)
        .map_err(|error| format!("读取 Windows Terminal 配置失败：{error}"))?;
    if let Ok(config_real) = fs::canonicalize(config_path) {
        if source_real == config_real {
            return Err("源文件与 RustShell 配置是同一文件，已停止导入。".to_owned());
        }
    }
    let metadata = fs::metadata(&source_real)
        .map_err(|error| format!("读取 Windows Terminal 配置失败：{error}"))?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return Err("Windows Terminal 配置超过 16 MiB，已停止导入。".to_owned());
    }
    let text = fs::read_to_string(&source_real)
        .map_err(|error| format!("读取 Windows Terminal 配置失败：{error}"))?;
    import_windows_terminal(&text, base).map_err(|error| format!("导入失败：{error}"))
}

/// Locate settings shipped by an installed packaged Windows Terminal. The
/// caller only reads this file. `LOCALAPPDATA` is resolved for this process,
/// which also permits an isolated fixture in smoke tests.
pub fn default_windows_terminal_settings_path() -> Option<PathBuf> {
    let packages = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Packages");
    [
        "Microsoft.WindowsTerminal_8wekyb3d8bbwe",
        "Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe",
        "Microsoft.WindowsTerminalCanary_8wekyb3d8bbwe",
    ]
    .into_iter()
    .map(|package| {
        packages
            .join(package)
            .join("LocalState")
            .join("settings.json")
    })
    .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustshell_settings::wt_import::ImportIssue;

    fn fixture_import() -> WindowsTerminalImport {
        let mut candidate = Settings::default();
        candidate.terminal.scrollback = 12345;
        let applied = (1..=14).map(|index| format!("字段 {index}")).collect();
        WindowsTerminalImport {
            settings: candidate,
            report: ImportReport {
                applied,
                unsupported: vec![ImportIssue {
                    path: "actions".to_owned(),
                    detail: "快捷键动作未导入".to_owned(),
                }],
                warnings: vec![ImportIssue {
                    path: "schemes".to_owned(),
                    detail: "保留内置配色".to_owned(),
                }],
            },
        }
    }

    #[test]
    fn preview_retains_candidate_counts_and_report_without_changing_it() {
        let source = PathBuf::from("fixture/settings.json");
        let mut preview = WtImportPreview::open(source.clone(), fixture_import());
        assert_eq!(preview.candidate().terminal.scrollback, 12345);
        assert_eq!(preview.applied(), 14);
        assert_eq!(preview.unsupported(), 1);
        assert_eq!(preview.warnings(), 1);
        assert_eq!(preview.visible_lines().len(), 10);
        assert!(preview.visible_lines()[0].starts_with("来源："));
        assert!(preview
            .lines
            .iter()
            .any(|line| line.starts_with("[未支持]")));
        assert!(preview.lines.iter().any(|line| line.starts_with("[注意]")));
        assert!(!preview.saved());
        preview.set_error("保存失败：fixture");
        assert_eq!(preview.error(), Some("保存失败：fixture"));
        preview.mark_saved();
        assert!(preview.saved());
        assert_eq!(preview.error(), None);
        assert_eq!(preview.candidate().terminal.scrollback, 12345);
    }

    #[test]
    fn preview_scroll_is_clamped_and_always_shows_only_ten_rows() {
        let mut preview = WtImportPreview::open(PathBuf::from("fixture"), fixture_import());
        let total = preview.lines.len();
        assert!(total > WT_IMPORT_VISIBLE_LINES);
        assert_eq!(preview.max_scroll(), total - WT_IMPORT_VISIBLE_LINES);
        assert!(!preview.scroll_by(-1));
        assert!(preview.scroll_by(WT_IMPORT_PAGE_LINES as i32));
        assert_eq!(preview.scroll(), preview.max_scroll());
        assert_eq!(preview.visible_lines().len(), WT_IMPORT_VISIBLE_LINES);
        assert!(preview.home());
        assert!(!preview.home());
        assert!(preview.end());
        assert_eq!(preview.scroll(), total - WT_IMPORT_VISIBLE_LINES);
        assert_eq!(preview.visible_lines().last(), preview.lines.last());
        assert!(!preview.scroll_by(50));
        assert!(preview.scroll_by(i32::MIN));
        assert_eq!(preview.scroll(), 0);
    }

    #[test]
    fn empty_report_still_has_source_and_explanatory_row() {
        let import = WindowsTerminalImport {
            settings: Settings::default(),
            report: ImportReport::default(),
        };
        let preview = WtImportPreview::open(PathBuf::from("source.json"), import);
        assert_eq!(preview.visible_lines().len(), 2);
        assert_eq!(preview.visible_lines()[1], "没有可导入的更改。");
        assert_eq!(preview.max_scroll(), 0);
    }

    #[test]
    fn loader_reads_jsonc_into_candidate_and_rejects_same_missing_and_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("rustshell.json");
        let source = dir.path().join("settings.json");
        let base = Settings::default();
        fs::write(
            &source,
            "{\n// comment\n\"copyOnSelect\": true, \"profiles\": {\"list\": [{\"name\": \"Import Fixture\", \"commandline\": \"pwsh.exe\", \"guid\": \"{12345678-1234-1234-1234-123456789abc}\"}]}\n}",
        )
        .unwrap();
        let import = load_import_candidate(&source, &base, &config).unwrap();
        assert!(import.settings.terminal.copy_on_select);
        assert!(import
            .settings
            .profiles
            .iter()
            .any(|profile| profile.name == "Import Fixture"));
        assert!(!config.exists());
        assert!(load_import_candidate(&source, &base, &source)
            .unwrap_err()
            .contains("同一文件"));
        assert!(
            load_import_candidate(&dir.path().join("missing.json"), &base, &config)
                .unwrap_err()
                .contains("读取 Windows Terminal 配置失败")
        );
        fs::write(&source, "{ not json").unwrap();
        assert!(load_import_candidate(&source, &base, &config)
            .unwrap_err()
            .contains("导入失败"));
    }
}
