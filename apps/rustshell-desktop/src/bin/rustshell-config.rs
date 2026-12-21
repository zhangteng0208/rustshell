//! Console companion for inspecting or migrating RustShell settings.
//!
//! Kept as a separate binary from the GUI-subsystem desktop host so import
//! diagnostics remain visible when invoking the release build from `cmd`,
//! PowerShell, or a script.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use rustshell_settings::wt_import::import_windows_terminal;
use rustshell_settings::{default_settings_path, Settings};

const HELP: &str = "RustShell 配置工具\n\n\
用法：rustshell-config <命令> [选项]\n\n\
命令：\n  \
  import-wt            读取 Windows Terminal settings.json，预览导入结果\n  \
  list-profiles        列出 RustShell 当前可用的终端配置\n  \
  help                 显示此帮助；也可用 -h 或 --help\n\n\
import-wt 选项：\n  \
  --source <PATH>      Windows Terminal settings.json（只读，不修改）\n  \
  --config <PATH>      要基于的 RustShell settings.json（默认用户配置路径）\n  \
  --write              原子写入 --config 指定的 RustShell 配置；省略时仅预览\n\n\
list-profiles 选项：\n  \
  --config <PATH>      使用指定的 RustShell settings.json\n\n\
示例：\n  \
  rustshell-config import-wt --source \"%LOCALAPPDATA%\\Packages\\Microsoft.WindowsTerminal_8wekyb3d8bbwe\\LocalState\\settings.json\"\n  \
  rustshell-config import-wt --source E:\\fixtures\\wt-settings.json --config E:\\RustShell\\candidate.json --write\n";

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("RustShell 配置：{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<OsString>) -> Result<()> {
    let Some(command) = args.first() else {
        print!("{HELP}");
        return Ok(());
    };
    let command = command
        .to_str()
        .context("命令必须是有效的 Unicode 文本；使用 --help 查看用法")?;
    match command {
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            Ok(())
        }
        "import-wt" => run_import(&args[1..]),
        "list-profiles" => run_list(&args[1..]),
        other => bail!("未知命令 '{other}'；使用 --help 查看用法"),
    }
}

fn next_value(args: &[OsString], index: &mut usize, option: &str) -> Result<OsString> {
    *index += 1;
    args.get(*index)
        .cloned()
        .with_context(|| format!("{option} 需要一个路径"))
}

fn run_import(args: &[OsString]) -> Result<()> {
    let mut source: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut write = false;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index]
            .to_str()
            .context("参数必须是有效的 Unicode 文本")?;
        match arg {
            "--source" => {
                if source.is_some() {
                    bail!("--source 只能指定一次");
                }
                source = Some(PathBuf::from(next_value(args, &mut index, "--source")?));
            }
            "--config" => {
                if config.is_some() {
                    bail!("--config 只能指定一次");
                }
                config = Some(PathBuf::from(next_value(args, &mut index, "--config")?));
            }
            "--write" => write = true,
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(());
            }
            other => bail!("import-wt 的未知参数 '{other}'；使用 --help 查看用法"),
        }
        index += 1;
    }
    let source = source.context("import-wt 需要 --source <PATH>")?;
    let config = config.unwrap_or_else(default_settings_path);
    ensure_distinct_paths(&source, &config)?;

    // Reading the source before touching the destination gives a dry run no
    // side effects. Explicit --write is the only path that calls save().
    let text = fs::read_to_string(&source)
        .with_context(|| format!("读取 Windows Terminal 配置 {} 失败", source.display()))?;
    let base = Settings::load(&config)
        .with_context(|| format!("读取 RustShell 配置 {} 失败", config.display()))?;
    let imported = import_windows_terminal(&text, &base)
        .with_context(|| format!("解析 Windows Terminal 配置 {} 失败", source.display()))?;

    println!("来源（只读）：{}", source.display());
    println!("目标配置：{}", config.display());
    print!("{}", imported.report.render_text());
    println!(
        "结果：{} 个终端配置，默认终端 {}，未支持 {} 项，注意 {} 项。",
        imported.settings.profiles.len(),
        imported
            .settings
            .default_profile
            .as_deref()
            .unwrap_or("（自动选择）"),
        imported.report.unsupported.len(),
        imported.report.warnings.len()
    );

    if write {
        imported
            .settings
            .save(&config)
            .with_context(|| format!("写入 RustShell 配置 {} 失败", config.display()))?;
        println!("已原子写入 RustShell 配置：{}", config.display());
    } else {
        println!("预览完成：未写入任何文件。确认结果后添加 --write 应用到 RustShell 配置。");
    }
    Ok(())
}

fn ensure_distinct_paths(source: &Path, config: &Path) -> Result<()> {
    let source = fs::canonicalize(source)
        .with_context(|| format!("解析来源路径 {} 失败", source.display()))?;
    let config = canonicalize_allow_missing(config)
        .with_context(|| format!("解析目标配置路径 {} 失败", config.display()))?;
    if source == config {
        bail!("--source 与 --config 指向同一文件；导入器只写 RustShell 配置，保持 Windows Terminal 原文件不变");
    }
    Ok(())
}

/// Resolve symlinks and `..` in the part of the destination that already
/// exists, then append any directories/files the first write will create.
fn canonicalize_allow_missing(path: &Path) -> std::io::Result<PathBuf> {
    if path.exists() {
        return fs::canonicalize(path);
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut missing = Vec::new();
    let mut cursor = absolute.as_path();
    loop {
        match fs::canonicalize(cursor) {
            Ok(mut resolved) => {
                for component in missing.iter().rev() {
                    resolved.push(component);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = cursor.file_name() else {
                    return Err(error);
                };
                missing.push(name.to_os_string());
                let Some(parent) = cursor.parent() else {
                    return Err(error);
                };
                cursor = parent;
            }
            Err(error) => return Err(error),
        }
    }
}

fn run_list(args: &[OsString]) -> Result<()> {
    let mut config: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index]
            .to_str()
            .context("参数必须是有效的 Unicode 文本")?;
        match arg {
            "--config" => {
                if config.is_some() {
                    bail!("--config 只能指定一次");
                }
                config = Some(PathBuf::from(next_value(args, &mut index, "--config")?));
            }
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(());
            }
            other => bail!("list-profiles 的未知参数 '{other}'；使用 --help 查看用法"),
        }
        index += 1;
    }
    let config = config.unwrap_or_else(default_settings_path);
    let settings = Settings::load(&config)
        .with_context(|| format!("读取 RustShell 配置 {} 失败", config.display()))?;
    println!("配置：{}", config.display());
    for entry in &settings.profiles {
        let marker = if settings.default_profile.as_deref() == Some(entry.id.as_str()) {
            "*"
        } else {
            " "
        };
        println!(
            "{marker} {:<42} {}  [{}]",
            entry.id, entry.name, entry.program
        );
    }
    Ok(())
}
