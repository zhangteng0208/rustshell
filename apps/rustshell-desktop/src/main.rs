#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cursor_blink;
mod latency;
mod profile_picker;
mod render;
mod settings_ui;
mod tab_window;
mod theme_editor;
mod wt_import_ui;

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use rustshell_settings::{default_settings_path, Settings};
use winit::event_loop::{ControlFlow, EventLoop};

use crate::app::{App, UserEvent};

const HELP: &str = "RustShell — Windows 原生终端\n\n\
用法：rustshell-desktop [选项]\n\n\
选项：\n  \
  --config <PATH>     使用指定的 JSON 配置文件\n  \
  --profile <ID>      使用指定终端配置（默认读取 default_profile）\n  \
  --list-profiles     列出可用终端配置后退出\n  \
  --version           输出版本\n  \
  -h, --help          显示此帮助\n";

fn main() -> Result<()> {
    match run() {
        Ok(()) => Ok(()),
        Err(error) => {
            eprintln!("RustShell: {error:#}");
            Err(error)
        }
    }
}

fn run() -> Result<()> {
    let mut config_path: Option<PathBuf> = None;
    let mut profile: Option<String> = None;
    let mut list_profiles = false;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let value = args.next().context("--config 需要一个路径")?;
                config_path = Some(PathBuf::from(value));
            }
            "--profile" => {
                let value = args.next().context("--profile 需要一个配置 id")?;
                profile = Some(value);
            }
            "--list-profiles" => list_profiles = true,
            "--version" | "-V" => {
                println!("RustShell {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(());
            }
            other => bail!("未知参数 '{other}'；使用 --help 查看可用选项"),
        }
    }

    let path = config_path.unwrap_or_else(default_settings_path);
    let settings = Settings::ensure_file(&path)
        .with_context(|| format!("读取配置 {} 失败", path.display()))?;

    if let Some(id) = &profile {
        if settings.profile(id).is_none() {
            let available = settings
                .profiles
                .iter()
                .map(|p| format!("{} ({})", p.id, p.name))
                .collect::<Vec<_>>()
                .join("、");
            bail!("配置中没有终端 '{id}'；可用：{available}");
        }
    }
    if list_profiles {
        for entry in &settings.profiles {
            let marker = if profile.as_deref() == Some(entry.id.as_str())
                || (profile.is_none()
                    && settings.default_profile.as_deref() == Some(entry.id.as_str()))
            {
                "*"
            } else {
                " "
            };
            println!(
                "{marker} {:<12} {}  [{}]",
                entry.id, entry.name, entry.program
            );
        }
        return Ok(());
    }

    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .context("初始化窗口事件循环失败")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = App::new(path, settings, profile, proxy);
    event_loop
        .run_app(&mut app)
        .context("窗口事件循环异常退出")?;
    Ok(())
}
