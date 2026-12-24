//! Persistent single-line commands used by the GPUI command library.
//!
//! This is deliberately separate from the user-edited `config.toml`: adding or
//! removing a saved command must never rewrite the user's configuration,
//! comments, or formatting. A missing file is an empty library. Malformed
//! files and future versions are rejected and left untouched.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

/// Version 1 stored commands without descriptions. Version 2 adds an optional
/// single-line description; version 1 files remain readable and are upgraded
/// in memory, then written as version 2 on the next successful save.
pub const COMMAND_LIBRARY_VERSION: u32 = 2;
const LEGACY_COMMAND_LIBRARY_VERSION: u32 = 1;
pub const COMMAND_LIBRARY_FILE_NAME: &str = "commands.json";
pub const MAX_COMMANDS: usize = 200;
pub const MAX_COMMAND_CHARS: usize = 4096;
pub const MAX_DESCRIPTION_CHARS: usize = 160;

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum CommandLibraryError {
    #[error("无法读写命令文件 {path}：{source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("命令文件 {path} 格式无效：{source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("命令文件 {path} 的版本 {found} 不受支持（当前支持版本 {supported}）")]
    UnsupportedVersion {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    #[error("{0}")]
    Invalid(String),
}

/// Saved commands live beside the active configuration. Passing an explicit
/// `--config` in an isolated directory therefore isolates the library too.
pub fn command_library_path(config_path: &Path) -> PathBuf {
    let parent = config_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new(""));
    parent.join(COMMAND_LIBRARY_FILE_NAME)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCommand {
    pub id: u64,
    pub command: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandLibrary {
    pub version: u32,
    next_id: u64,
    commands: Vec<SavedCommand>,
}

impl Default for CommandLibrary {
    fn default() -> Self {
        Self {
            version: COMMAND_LIBRARY_VERSION,
            next_id: 1,
            commands: Vec::new(),
        }
    }
}

impl CommandLibrary {
    /// Read a saved library. `Ok(default)` means the file does not exist yet;
    /// no file is created until the first add or delete is committed.
    pub fn load(path: &Path) -> Result<Self, CommandLibraryError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(source) => {
                return Err(CommandLibraryError::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        let mut library: Self =
            serde_json::from_str(&text).map_err(|source| CommandLibraryError::Json {
                path: path.to_path_buf(),
                source,
            })?;
        library.validate_loaded(path)?;
        Ok(library)
    }

    fn validate_loaded(&mut self, path: &Path) -> Result<(), CommandLibraryError> {
        if self.version != COMMAND_LIBRARY_VERSION && self.version != LEGACY_COMMAND_LIBRARY_VERSION
        {
            return Err(CommandLibraryError::UnsupportedVersion {
                path: path.to_path_buf(),
                found: self.version,
                supported: COMMAND_LIBRARY_VERSION,
            });
        }
        if self.commands.len() > MAX_COMMANDS {
            return Err(CommandLibraryError::Invalid(format!(
                "命令文件 {} 超过 {MAX_COMMANDS} 条命令上限",
                path.display()
            )));
        }
        let mut ids = std::collections::HashSet::with_capacity(self.commands.len());
        let mut highest_id = 0_u64;
        for entry in &mut self.commands {
            entry.command = normalize_command(&entry.command).map_err(|error| {
                CommandLibraryError::Invalid(format!(
                    "命令文件 {} 中的 id={} 无效：{error}",
                    path.display(),
                    entry.id
                ))
            })?;
            entry.description = normalize_description(&entry.description).map_err(|error| {
                CommandLibraryError::Invalid(format!(
                    "命令文件 {} 中的 id={} 的说明无效：{error}",
                    path.display(),
                    entry.id
                ))
            })?;
            if entry.id == 0 || !ids.insert(entry.id) {
                return Err(CommandLibraryError::Invalid(format!(
                    "命令文件 {} 含无效或重复的 id={}",
                    path.display(),
                    entry.id
                )));
            }
            highest_id = highest_id.max(entry.id);
        }
        let next_after_highest = highest_id.checked_add(1).ok_or_else(|| {
            CommandLibraryError::Invalid(format!(
                "命令文件 {} 的 id 已耗尽，请备份后删除该文件",
                path.display()
            ))
        })?;
        self.next_id = self.next_id.max(next_after_highest);
        self.version = COMMAND_LIBRARY_VERSION;
        Ok(())
    }

    pub fn commands(&self) -> &[SavedCommand] {
        &self.commands
    }

    pub fn get(&self, id: u64) -> Option<&SavedCommand> {
        self.commands.iter().find(|entry| entry.id == id)
    }

    /// Validate, trim surrounding whitespace, and append one command. IDs are
    /// monotonic within the file and are never reused for this session.
    pub fn add(&mut self, command: &str) -> Result<SavedCommand, CommandLibraryError> {
        self.add_with_description(command, "")
    }

    /// Add a command and its optional, single-line description. Descriptions
    /// are explanatory text only: they never travel to the shell or PTY.
    pub fn add_with_description(
        &mut self,
        command: &str,
        description: &str,
    ) -> Result<SavedCommand, CommandLibraryError> {
        let command = normalize_command(command)?;
        let description = normalize_description(description)?;
        if self.commands.len() >= MAX_COMMANDS {
            return Err(CommandLibraryError::Invalid(format!(
                "命令库最多保存 {MAX_COMMANDS} 条命令"
            )));
        }
        if self.commands.iter().any(|entry| entry.command == command) {
            return Err(CommandLibraryError::Invalid(
                "这条命令已经在命令库中".to_owned(),
            ));
        }
        let id = self.next_id;
        let next_id = id
            .checked_add(1)
            .ok_or_else(|| CommandLibraryError::Invalid("命令编号已耗尽".to_owned()))?;
        let entry = SavedCommand {
            id,
            command,
            description,
        };
        self.next_id = next_id;
        self.commands.push(entry.clone());
        Ok(entry)
    }

    /// Delete by stable ID. A missing ID is a no-op and returns `None`.
    pub fn remove(&mut self, id: u64) -> Option<SavedCommand> {
        let index = self.commands.iter().position(|entry| entry.id == id)?;
        Some(self.commands.remove(index))
    }

    /// Persist atomically. The complete document is written and flushed to a
    /// sibling temporary file, then renamed over the previous snapshot.
    pub fn save(&self, path: &Path) -> Result<(), CommandLibraryError> {
        if self.version != COMMAND_LIBRARY_VERSION {
            return Err(CommandLibraryError::Invalid(format!(
                "命令库版本 {} 无法保存",
                self.version
            )));
        }
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| CommandLibraryError::Invalid(error.to_string()))?;
        text.push('\n');
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|source| CommandLibraryError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(COMMAND_LIBRARY_FILE_NAME);
        let temporary = parent.join(format!(
            ".{file_name}.{}.{}.tmp",
            std::process::id(),
            NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| -> std::io::Result<()> {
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
            return Err(CommandLibraryError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
        Ok(())
    }
}

fn normalize_command(command: &str) -> Result<String, CommandLibraryError> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(CommandLibraryError::Invalid("请输入命令".to_owned()));
    }
    if trimmed.chars().count() > MAX_COMMAND_CHARS {
        return Err(CommandLibraryError::Invalid(format!(
            "单条命令最多 {MAX_COMMAND_CHARS} 个字符"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CommandLibraryError::Invalid(
            "命令仅支持单行可见文本，请移除换行或控制字符".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn normalize_description(description: &str) -> Result<String, CommandLibraryError> {
    let trimmed = description.trim();
    if trimmed.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(CommandLibraryError::Invalid(format!(
            "命令说明最多 {MAX_DESCRIPTION_CHARS} 个字符"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CommandLibraryError::Invalid(
            "说明仅支持单行可见文本，请移除换行或控制字符".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_library_is_empty_and_does_not_create_a_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested").join("commands.json");
        let library = CommandLibrary::load(&path).unwrap();
        assert_eq!(library, CommandLibrary::default());
        assert!(library.commands().is_empty());
        assert!(!path.exists());
        assert_eq!(
            command_library_path(&directory.path().join("config.toml")),
            directory.path().join("commands.json")
        );
        assert_eq!(
            command_library_path(Path::new("config.toml")),
            PathBuf::from("commands.json")
        );
    }

    #[test]
    fn add_trims_preserves_shell_text_and_rejects_duplicates_and_multiline() {
        let mut library = CommandLibrary::default();
        let first = library.add("  git status --short  ").unwrap();
        assert_eq!(first.id, 1);
        assert_eq!(first.command, "git status --short");
        assert_eq!(
            library
                .add("echo '你好 | 世界' && $LASTEXITCODE")
                .unwrap()
                .id,
            2
        );
        assert!(matches!(
            library.add("git status --short"),
            Err(CommandLibraryError::Invalid(message)) if message.contains("已经在")
        ));
        for invalid in ["", "   \t", "one\ntwo", "one\rtwo", "echo\x1b[31m"] {
            assert!(matches!(
                library.add(invalid),
                Err(CommandLibraryError::Invalid(_))
            ));
        }
        let too_long = "x".repeat(MAX_COMMAND_CHARS + 1);
        assert!(matches!(
            library.add(&too_long),
            Err(CommandLibraryError::Invalid(_))
        ));
        assert_eq!(library.commands().len(), 2);
        assert_eq!(
            library.commands()[1].command,
            "echo '你好 | 世界' && $LASTEXITCODE"
        );
    }

    #[test]
    fn atomic_roundtrip_delete_and_reload_keep_order_and_ids() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state").join("commands.json");
        let mut library = CommandLibrary::load(&path).unwrap();
        library
            .add_with_description("Write-Output alpha", "  写入 alpha 标记  ")
            .unwrap();
        library.add("Get-Location").unwrap();
        library.save(&path).unwrap();
        let mut loaded = CommandLibrary::load(&path).unwrap();
        assert_eq!(loaded, library);
        let removed = loaded.remove(1).unwrap();
        assert_eq!(removed.command, "Write-Output alpha");
        assert_eq!(removed.description, "写入 alpha 标记");
        assert!(loaded.remove(1).is_none());
        loaded.save(&path).unwrap();
        let mut loaded_again = CommandLibrary::load(&path).unwrap();
        assert_eq!(loaded_again.commands().len(), 1);
        assert_eq!(loaded_again.add("Write-Output beta").unwrap().id, 3);
        assert!(loaded_again.get(2).is_some());
        assert_eq!(
            fs::read_dir(path.parent().unwrap())
                .unwrap()
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["commands.json"]
        );
    }

    #[test]
    fn malformed_future_and_duplicate_id_files_are_rejected_without_rewriting() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("commands.json");
        for contents in [
            "{ not json",
            r#"{"version":99,"next_id":2,"commands":[]}"#,
            r#"{"version":1,"next_id":3,"commands":[{"id":1,"command":"one"},{"id":1,"command":"two"}]}"#,
            r#"{"version":1,"next_id":2,"commands":[{"id":0,"command":"zero"}]}"#,
            r#"{"version":1,"commands":[{"id":1,"command":"two\nlines"}]}"#,
        ] {
            fs::write(&path, contents).unwrap();
            assert!(CommandLibrary::load(&path).is_err(), "accepted {contents}");
            assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        }
    }

    #[test]
    fn add_enforces_capacity_and_load_repairs_low_next_id() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("commands.json");
        fs::write(
            &path,
            r#"{"version":1,"next_id":1,"commands":[{"id":7,"command":"seven"}]}"#,
        )
        .unwrap();
        let mut library = CommandLibrary::load(&path).unwrap();
        assert_eq!(library.add("eight").unwrap().id, 8);
        let mut full = CommandLibrary::default();
        for index in 0..MAX_COMMANDS {
            full.add(&format!("cmd-{index}")).unwrap();
        }
        assert!(matches!(
            full.add("one-more"),
            Err(CommandLibraryError::Invalid(message)) if message.contains("最多保存")
        ));
    }

    #[test]
    fn legacy_commands_load_without_descriptions_and_upgrade_on_next_save() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("commands.json");
        let legacy = r#"{"version":1,"next_id":2,"commands":[{"id":1,"command":"Get-Location"}]}"#;
        fs::write(&path, legacy).unwrap();
        let mut library = CommandLibrary::load(&path).unwrap();
        assert_eq!(library.version, COMMAND_LIBRARY_VERSION);
        assert_eq!(library.commands()[0].description, "");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            legacy,
            "loading never rewrites the user's file"
        );
        library
            .add_with_description("git status --short", "  查看当前工作树  ")
            .unwrap();
        library.save(&path).unwrap();
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["version"], 2);
        assert_eq!(raw["commands"][0]["description"], "");
        assert_eq!(raw["commands"][1]["description"], "查看当前工作树");
        let reloaded = CommandLibrary::load(&path).unwrap();
        assert_eq!(reloaded.commands(), library.commands());
    }

    #[test]
    fn descriptions_are_optional_bounded_single_line_and_do_not_change_deduplication() {
        let mut library = CommandLibrary::default();
        let entry = library
            .add_with_description("  git status  ", "  查看工作树  ")
            .unwrap();
        assert_eq!(entry.command, "git status");
        assert_eq!(entry.description, "查看工作树");
        assert!(matches!(
            library.add_with_description("git status", "另一段说明"),
            Err(CommandLibraryError::Invalid(message)) if message.contains("已经在")
        ));
        for invalid in ["一行\n两行", "一行\r两行", "带\x1b转义"] {
            assert!(matches!(
                library.add_with_description("cmd", invalid),
                Err(CommandLibraryError::Invalid(_))
            ));
        }
        let too_long = "说".repeat(MAX_DESCRIPTION_CHARS + 1);
        assert!(matches!(
            library.add_with_description("cmd", &too_long),
            Err(CommandLibraryError::Invalid(message)) if message.contains("说明最多")
        ));
        assert_eq!(library.commands().len(), 1);
    }
}
