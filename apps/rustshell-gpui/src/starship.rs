//! Optional Starship prompt presets owned by RustShell.
//!
//! We never edit a PowerShell `$PROFILE`. A supported PowerShell pane receives
//! extra startup arguments that dot-source our generated bootstrap, which in
//! turn exports the stock Starship prompt implementation with an isolated
//! `STARSHIP_CONFIG`. Turning the preset off or spawning a non-PowerShell shell
//! uses the user's original argv and environment unchanged.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};

use rustshell_settings::{Profile, StarshipPreset};

const DIRECTORY_BOOTSTRAP_FILE: &str = "rustshell-directory.ps1";
const DIRECTORY_BOOTSTRAP: &str = r#"# Managed by RustShell. Reports the PowerShell session location to its owning terminal.
$global:__RustShellPreviousPrompt = $function:prompt
function global:__RustShellReportDirectory {
    try {
        $path = $ExecutionContext.SessionState.Path.CurrentFileSystemLocation.ProviderPath
        if ([string]::IsNullOrEmpty($path) -or -not [System.IO.Path]::IsPathRooted($path)) { return }
        $encoded = [System.Uri]::EscapeDataString($path)
        $escape = [char]27
        [Console]::Out.Write("$escape]7;file:///$encoded$escape\")
    } catch {
    }
}
function global:prompt {
    __RustShellReportDirectory
    if ($null -ne $global:__RustShellPreviousPrompt) {
        & $global:__RustShellPreviousPrompt
    }
}
"#;

pub const NIGHT_CONFIG: &str = include_str!("../../../assets/starship/rustshell-night.toml");
pub const MONO_CONFIG: &str = include_str!("../../../assets/starship/rustshell-mono.toml");
pub const SPACEX_CONFIG: &str = include_str!("../../../assets/starship/rustshell-spacex.toml");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    pub executable: PathBuf,
    pub version: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProbeResult {
    Ready(Installation),
    Unavailable,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StarshipState {
    Unchecked,
    Ready,
    Unavailable,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub preset: StarshipPreset,
    pub config_path: PathBuf,
    pub bootstrap_path: PathBuf,
    pub init_path: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProbeOutcome {
    Ready {
        version: String,
        executable: PathBuf,
        prompt_ready: bool,
    },
    Unavailable,
    Failed(String),
}

/// A side-effect-free description of the next child process. Keeping this
/// separate from PTY spawning makes the fallback and quote rules testable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub args: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub prompt_enabled: bool,
}

pub struct StarshipManager {
    managed_dir: PathBuf,
    directory_bootstrap: Option<PathBuf>,
    installation: Option<Installation>,
    runtime: Option<Runtime>,
    pub state: StarshipState,
    events: Option<Receiver<ProbeResult>>,
}

impl StarshipManager {
    pub fn new(managed_dir: PathBuf) -> Self {
        let directory_path = managed_dir.join(DIRECTORY_BOOTSTRAP_FILE);
        let directory_bootstrap = fs::create_dir_all(&managed_dir)
            .and_then(|()| write_managed(&directory_path, DIRECTORY_BOOTSTRAP))
            .ok()
            .map(|()| directory_path);
        Self {
            managed_dir,
            directory_bootstrap,
            installation: None,
            runtime: None,
            state: StarshipState::Unchecked,
            events: None,
        }
    }

    pub fn can_select(&self) -> bool {
        self.installation.is_some() && matches!(self.state, StarshipState::Ready)
    }

    pub fn prepare_preset(&mut self, preset: StarshipPreset) -> Result<bool, String> {
        if !self.can_select() {
            return Err("未检测到可选择的 Starship".to_owned());
        }
        let result = self.configure(preset);
        if let Err(error) = &result {
            self.runtime = None;
            self.state = StarshipState::Failed(error.clone());
        }
        result
    }

    /// Synchronous startup probe. Unlike the settings refresh this runs before
    /// Root is constructed so a persisted preset also applies to the first
    /// pane. Only `starship --version` and, when enabled, `starship init` run.
    pub fn initialize(&mut self, preset: StarshipPreset) -> ProbeOutcome {
        let result = probe_starship();
        self.finish_probe(result, preset)
    }

    pub fn poll_probe(&mut self, preset: StarshipPreset) -> Option<ProbeOutcome> {
        let events = self.events.take()?;
        let result = match events.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                self.events = Some(events);
                return None;
            }
            Err(TryRecvError::Disconnected) => {
                self.forget_runtime();
                let error = "Starship 检测线程意外结束".to_owned();
                self.state = StarshipState::Failed(error.clone());
                return Some(ProbeOutcome::Failed(error));
            }
        };
        Some(self.finish_probe(result, preset))
    }

    fn finish_probe(&mut self, result: ProbeResult, preset: StarshipPreset) -> ProbeOutcome {
        match result {
            ProbeResult::Ready(installation) => {
                let version = installation.version.clone();
                let executable = installation.executable.clone();
                self.installation = Some(installation);
                match self.configure(preset) {
                    Ok(prompt_ready) => {
                        self.state = StarshipState::Ready;
                        ProbeOutcome::Ready {
                            version,
                            executable,
                            prompt_ready,
                        }
                    }
                    Err(error) => {
                        self.forget_runtime();
                        self.state = StarshipState::Failed(error.clone());
                        ProbeOutcome::Failed(error)
                    }
                }
            }
            ProbeResult::Unavailable => {
                self.forget_runtime();
                self.state = StarshipState::Unavailable;
                ProbeOutcome::Unavailable
            }
            ProbeResult::Failed(error) => {
                self.forget_runtime();
                self.state = StarshipState::Failed(error.clone());
                ProbeOutcome::Failed(error)
            }
        }
    }

    fn forget_runtime(&mut self) {
        self.installation = None;
        self.runtime = None;
    }

    /// Provision the selected embedded preset and a launcher for new panes.
    /// Off clears our active runtime without touching any files outside the
    /// managed directory or changing the user's PowerShell profiles.
    fn configure(&mut self, preset: StarshipPreset) -> Result<bool, String> {
        if preset == StarshipPreset::Off {
            self.runtime = None;
            return Ok(false);
        }
        let installation = self
            .installation
            .clone()
            .ok_or_else(|| "未检测到可用的 Starship".to_owned())?;
        let id = match preset {
            StarshipPreset::Night => "night",
            StarshipPreset::Mono => "mono",
            StarshipPreset::SpaceX => "spacex",
            StarshipPreset::Off => "off",
        };
        let config_path = self.managed_dir.join(format!("rustshell-{id}.toml"));
        let init_path = self.managed_dir.join("starship-init.ps1");
        let bootstrap_path = self.managed_dir.join("bootstrap.ps1");

        fs::create_dir_all(&self.managed_dir)
            .map_err(|error| format!("创建 Starship 托管目录失败：{error}"))?;
        write_managed(
            &config_path,
            match preset {
                StarshipPreset::Night => NIGHT_CONFIG,
                StarshipPreset::Mono => MONO_CONFIG,
                StarshipPreset::SpaceX => SPACEX_CONFIG,
                StarshipPreset::Off => "",
            },
        )
        .map_err(|error| format!("写入 Starship 配色失败：{error}"))?;

        let output = hidden_command(&installation.executable)
            .args(["init", "powershell", "--print-full-init"])
            .output()
            .map_err(|error| format!("无法运行 starship init：{error}"))?;
        let init = String::from_utf8(output.stdout)
            .map_err(|_| "starship init 返回了非 UTF-8 脚本".to_owned())?;
        if !output.status.success() || !init.contains("function global:prompt") {
            let detail = String::from_utf8_lossy(&output.stderr);
            let detail = detail.trim();
            return Err(format!(
                "starship init 失败（{}）{}",
                output.status,
                if detail.is_empty() {
                    ""
                } else {
                    "：见日志"
                }
            ));
        }
        write_managed(&init_path, &init)
            .map_err(|error| format!("写入 Starship 初始化脚本失败：{error}"))?;
        let bootstrap = render_bootstrap(
            &config_path,
            &init_path,
            self.directory_bootstrap.as_deref(),
        );
        write_managed(&bootstrap_path, &bootstrap)
            .map_err(|error| format!("写入 Starship 启动脚本失败：{error}"))?;
        self.runtime = Some(Runtime {
            preset,
            config_path,
            bootstrap_path,
            init_path,
        });
        Ok(true)
    }

    /// Compute the child launch without mutating the Profile in settings.
    pub fn launch_plan(&self, profile: &Profile, preset: StarshipPreset) -> LaunchPlan {
        let runtime = self
            .runtime
            .as_ref()
            .filter(|runtime| runtime.preset == preset);
        let plan = launch_plan(profile, preset, runtime);
        if plan.prompt_enabled {
            return plan;
        }
        let Some(directory_bootstrap) = self.directory_bootstrap.as_deref() else {
            return plan;
        };
        if !is_supported_powershell(&profile.program) {
            return plan;
        }
        let Some(args) = bootstrap_args(&profile.args, directory_bootstrap) else {
            return plan;
        };
        LaunchPlan { args, ..plan }
    }
}

fn write_managed(path: &Path, content: &str) -> std::io::Result<()> {
    if fs::read_to_string(path).ok().as_deref() == Some(content) {
        return Ok(());
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&temporary, content)?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn render_bootstrap(config: &Path, init: &Path, directory_bootstrap: Option<&Path>) -> String {
    let mut bootstrap = format!(
        "# Managed by RustShell. Reselect the preset to regenerate.\n$env:STARSHIP_CONFIG = '{}'\n. '{}'\n",
        quote_powershell(&config.to_string_lossy()),
        quote_powershell(&init.to_string_lossy()),
    );
    if let Some(directory_bootstrap) = directory_bootstrap {
        bootstrap.push_str(&format!(
            ". '{}'\n",
            quote_powershell(&directory_bootstrap.to_string_lossy())
        ));
    }
    bootstrap
}

fn quote_powershell(value: &str) -> String {
    value.replace('\'', "''")
}

/// Keep Starship's original stdout/stderr capture contract: calling
/// `--print-full-init` embeds the resolved executable path in the generated
/// script, so prompts do not depend on a second PATH lookup inside PowerShell.
pub fn launch_plan(
    profile: &Profile,
    preset: StarshipPreset,
    runtime: Option<&Runtime>,
) -> LaunchPlan {
    let original = LaunchPlan {
        args: profile.args.clone(),
        environment: profile.env.clone(),
        prompt_enabled: false,
    };
    let Some(runtime) =
        runtime.filter(|runtime| runtime.preset == preset && preset != StarshipPreset::Off)
    else {
        return original;
    };
    if !is_supported_powershell(&profile.program) {
        return original;
    }
    let Some(args) = bootstrap_args(&profile.args, &runtime.bootstrap_path) else {
        return original;
    };
    let mut environment = profile.env.clone();
    environment.insert(
        "STARSHIP_CONFIG".to_owned(),
        runtime.config_path.to_string_lossy().into_owned(),
    );
    LaunchPlan {
        args,
        environment,
        prompt_enabled: true,
    }
}

fn is_supported_powershell(program: &str) -> bool {
    Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "pwsh.exe" | "pwsh" | "powershell.exe" | "powershell"
            )
        })
}

fn bootstrap_args(original: &[String], bootstrap: &Path) -> Option<Vec<String>> {
    let mut args = Vec::with_capacity(original.len() + 3);
    for arg in original {
        let lower = arg.to_ascii_lowercase();
        match lower.as_str() {
            // Preserve benign startup switches, including the default -NoLogo.
            // -NoExit is added exactly once below. Anything that can consume a
            // command/file/encoded payload (or change how args are parsed) is
            // deliberately left on the original command line instead.
            "-nologo" | "-noprofile" | "-noprofileloadtime" => args.push(arg.clone()),
            "-noexit" => {}
            _ => return None,
        }
    }
    args.push("-NoExit".to_owned());
    args.push("-Command".to_owned());
    args.push(format!(
        ". '{}'",
        quote_powershell(&bootstrap.to_string_lossy())
    ));
    Some(args)
}

fn locate_in(
    paths: impl IntoIterator<Item = PathBuf>,
    mut exists: impl FnMut(&Path) -> bool,
) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["starship.exe"]
    } else {
        &["starship"]
    };
    for directory in paths {
        if directory.as_os_str().is_empty() {
            continue;
        }
        for name in names {
            let candidate = directory.join(name);
            if exists(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn probe_starship() -> ProbeResult {
    let Some(executable) = locate_in(
        env::split_paths(&env::var_os("PATH").unwrap_or_default()),
        |candidate| candidate.is_file(),
    ) else {
        return ProbeResult::Unavailable;
    };
    let output = match hidden_command(&executable).arg("--version").output() {
        Ok(output) => output,
        Err(error) => return ProbeResult::Failed(format!("无法执行 Starship：{error}")),
    };
    if !output.status.success() {
        return ProbeResult::Failed(format!("starship --version 失败（{}）", output.status));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(version) = stdout.lines().next().and_then(|line| {
        let mut words = line.split_whitespace();
        let name = words.next()?;
        let version = words.next()?;
        name.eq_ignore_ascii_case("starship")
            .then(|| version.trim_start_matches('v').to_owned())
    }) else {
        return ProbeResult::Failed("Starship 版本输出无法识别".to_owned());
    };
    ProbeResult::Ready(Installation {
        executable,
        version,
    })
}

fn hidden_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile {
            id: "fixture".into(),
            name: "Fixture".into(),
            program: r"C:\Program Files\PowerShell\7\pwsh.exe".into(),
            args: vec!["-NoLogo".into(), "-NoExit".into()],
            cwd: Some(r"E:\fixture".into()),
            env: BTreeMap::from([("FIXTURE".into(), "kept".into())]),
        }
    }

    fn runtime(preset: StarshipPreset) -> Runtime {
        let dir = PathBuf::from(r"C:\managed dir");
        Runtime {
            preset,
            config_path: dir.join("rustshell-night.toml"),
            bootstrap_path: dir.join("o'brien bootstrap.ps1"),
            init_path: dir.join("starship-init.ps1"),
        }
    }

    #[test]
    fn path_lookup_skips_empty_and_missing_entries_and_keeps_first_hit() {
        let first = PathBuf::from(r"C:\empty");
        let second = PathBuf::from(r"C:\tools");
        let third = PathBuf::from(r"C:\second");
        let found = locate_in(
            [PathBuf::new(), first.clone(), second.clone(), third.clone()],
            |candidate| {
                candidate == second.join("starship.exe") || candidate == third.join("starship.exe")
            },
        );
        assert_eq!(found, Some(second.join("starship.exe")));
        assert_eq!(locate_in([PathBuf::new()], |_| true), None);
        assert_eq!(locate_in([first.clone()], |_| false), None);
    }

    #[test]
    fn launch_plan_exports_preset_only_for_supported_powershell() {
        let profile = profile();
        let runtime = runtime(StarshipPreset::Night);
        let planned = launch_plan(&profile, StarshipPreset::Night, Some(&runtime));
        assert!(planned.prompt_enabled);
        assert_eq!(
            planned.args,
            [
                "-NoLogo",
                "-NoExit",
                "-Command",
                ". 'C:\\managed dir\\o''brien bootstrap.ps1'",
            ]
        );
        assert_eq!(
            planned
                .environment
                .get("STARSHIP_CONFIG")
                .map(String::as_str),
            Some(r"C:\managed dir\rustshell-night.toml")
        );
        assert_eq!(
            planned.environment.get("FIXTURE").map(String::as_str),
            Some("kept")
        );
        // Planning does not mutate the saved profile used by every other pane.
        assert_eq!(profile.args, ["-NoLogo", "-NoExit"]);
        assert_eq!(profile.env.len(), 1);

        for (preset, runtime) in [
            (StarshipPreset::Off, Some(runtime.clone())),
            (StarshipPreset::Mono, Some(runtime.clone())),
            (StarshipPreset::SpaceX, Some(runtime.clone())),
            (StarshipPreset::Night, None),
        ] {
            let fallback = launch_plan(&profile, preset, runtime.as_ref());
            assert!(!fallback.prompt_enabled);
            assert_eq!(fallback.args, profile.args);
            assert_eq!(fallback.environment, profile.env);
        }
        for program in ["cmd.exe", "C:\\tools\\bash.exe", "my-pwsh.exe", ""] {
            let mut other = profile.clone();
            other.program = program.into();
            let fallback = launch_plan(&other, StarshipPreset::Night, Some(&runtime));
            assert!(!fallback.prompt_enabled, "{program}");
            assert_eq!(fallback.args, profile.args);
        }
    }

    #[test]
    fn launch_plan_never_appends_to_unknown_or_dangerous_arguments() {
        let runtime = runtime(StarshipPreset::Mono);
        for args in [
            vec!["-Command".to_owned(), "Write-Output kept".to_owned()],
            vec!["-File".to_owned(), "script.ps1".to_owned()],
            vec!["-EncodedCommand".to_owned(), "ZgBvAG8=".to_owned()],
            vec!["-ExecutionPolicy".to_owned(), "Bypass".to_owned()],
            vec!["-CommandWithArgs".to_owned()],
            vec!["-WorkingDirectory".to_owned(), "subdir".to_owned()],
        ] {
            let mut profile = profile();
            profile.args = args.clone();
            let plan = launch_plan(&profile, StarshipPreset::Mono, Some(&runtime));
            assert!(!plan.prompt_enabled);
            assert_eq!(plan.args, args);
            assert!(!plan.environment.contains_key("STARSHIP_CONFIG"));
        }
        let mut powershell = profile();
        powershell.program = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into();
        powershell.args = vec!["-NOPROFILE".into(), "-NoProfileLoadTime".into()];
        let plan = launch_plan(&powershell, StarshipPreset::Mono, Some(&runtime));
        assert!(plan.prompt_enabled);
        assert_eq!(
            &plan.args[..5],
            [
                "-NOPROFILE",
                "-NoProfileLoadTime",
                "-NoExit",
                "-Command",
                ". 'C:\\managed dir\\o''brien bootstrap.ps1'"
            ]
        );
    }

    #[test]
    fn managed_directory_hook_keeps_prompt_off_and_original_args_when_unsafe() {
        let temp = tempfile::tempdir().unwrap();
        let managed = temp.path().join("starship");
        let manager = StarshipManager::new(managed.clone());
        let script = managed.join(DIRECTORY_BOOTSTRAP_FILE);
        let contents = fs::read_to_string(&script).unwrap();
        assert!(contents.contains("]7;file:///$encoded"));
        assert!(contents.contains("SessionState.Path.CurrentFileSystemLocation"));
        assert!(contents.contains("__RustShellPreviousPrompt"));

        let profile = profile();
        let planned = manager.launch_plan(&profile, StarshipPreset::Off);
        assert!(!planned.prompt_enabled);
        assert_eq!(planned.environment, profile.env);
        assert_eq!(&planned.args[..3], ["-NoLogo", "-NoExit", "-Command"]);
        assert_eq!(planned.args[3], format!(". '{}'", script.display()));
        assert_eq!(planned.args.len(), 4);

        let mut cmd = profile.clone();
        cmd.program = "cmd.exe".into();
        assert_eq!(
            manager.launch_plan(&cmd, StarshipPreset::Off).args,
            cmd.args
        );
        let mut custom = profile;
        custom.args = vec!["-File".into(), "kept.ps1".into()];
        assert_eq!(
            manager.launch_plan(&custom, StarshipPreset::Off).args,
            custom.args
        );
    }

    #[test]
    fn embedded_presets_keep_distinct_palettes_slanted_spacex_parallelograms_and_quotes() {
        for (preset, runtime, palette) in [
            (
                StarshipPreset::Night,
                runtime(StarshipPreset::Night),
                "rustshell_night",
            ),
            (
                StarshipPreset::Mono,
                runtime(StarshipPreset::Mono),
                "rustshell_mono",
            ),
            (
                StarshipPreset::SpaceX,
                runtime(StarshipPreset::SpaceX),
                "rustshell_spacex",
            ),
        ] {
            let config = match preset {
                StarshipPreset::Night => NIGHT_CONFIG,
                StarshipPreset::Mono => MONO_CONFIG,
                StarshipPreset::SpaceX => SPACEX_CONFIG,
                StarshipPreset::Off => "",
            };
            assert!(config.contains(&format!("palette = \"{palette}\"")));
            assert!(config.contains(&format!("[palettes.{palette}]")));
            // Both render budgets stay above the real cold start / Git status
            // latency, so no warning text can contaminate any preset's prompt.
            assert!(config.contains("scan_timeout = 500"));
            assert!(config.contains("command_timeout = 3000"));
            if preset == StarshipPreset::Night {
                assert!(config.contains("orange = \"#fe7715\""));
                assert!(config.contains("panel = \"#18181d\""));
                assert!(config.contains("cool = \"#f0f0fa\""));
                assert!(config.contains("fg:orange bg:panel"));
            } else if preset == StarshipPreset::Mono {
                assert!(!config.contains("orange ="));
                assert!(!config.contains("fg:orange"));
                assert!(!config.contains("bg:orange"));
                assert!(!config.contains("#fe7715"));
                assert!(config.contains("fg:ink bg:cool"));
                assert!(config.contains("panel = \"#18181d\""));
                assert!(config.contains("cool = \"#f0f0fa\""));
                assert!(config.contains("fg:cool bg:panel"));
            } else {
                // SpaceX uses slanted parallelogram bars. Its neutral tokens
                // follow DESIGN-spacex.md; Git status alone uses the warm
                // orange sampled from the RustShell logo, with black ink.
                let expected_palette = [
                    ("ink", "#000000"),
                    ("on_primary", "#ffffff"),
                    ("on_primary_mute", "#f0f0fa"),
                    ("canvas_night", "#000000"),
                    ("canvas_light", "#ffffff"),
                    ("canvas_cool", "#f0f0fa"),
                    ("hairline_on_dark", "#3a3a3f"),
                    ("logo_orange", "#fe7715"),
                ];
                let palette_section = config
                    .split("[palettes.rustshell_spacex]")
                    .nth(1)
                    .and_then(|rest| rest.split("\n[").next())
                    .expect("SpaceX palette block");
                let colors: Vec<(&str, &str)> = palette_section
                    .lines()
                    .filter_map(|line| line.split_once(" = \""))
                    .filter_map(|(name, value)| value.strip_suffix('"').map(|color| (name, color)))
                    .collect();
                assert_eq!(colors, expected_palette);
                for forbidden in ["lagoon", "violet", "indigo", "amber", "red"] {
                    for use_site in [format!("fg:{forbidden}"), format!("bg:{forbidden}")] {
                        assert!(!config.contains(&use_site), "{use_site}");
                    }
                }
                for forbidden_hex in ["#145b5a", "#4d3d69", "#284a68", "#e7b76e", "#f08a8a"] {
                    assert!(!config.contains(forbidden_hex), "{forbidden_hex}");
                }
                // Diagonal half-cells form both mirrored slants of every
                // parallelogram. Twelve rendered modules use both ends.
                assert_eq!(config.matches('').count(), 12);
                assert_eq!(config.matches('').count(), 12);
                for rounded in ['', '', '', ''] {
                    assert!(!config.contains(rounded), "{rounded}");
                }
                for pair in [
                    "[](fg:canvas_light bg:canvas_night)[  $user ]($style)[](fg:canvas_light bg:canvas_night)",
                    "[](fg:hairline_on_dark bg:canvas_night)[  $path ]($style)[](fg:hairline_on_dark bg:canvas_night)",
                    "[](fg:canvas_cool bg:canvas_night)[  $branch ]($style)[](fg:canvas_cool bg:canvas_night)",
                    "[](fg:logo_orange bg:canvas_night)[ $all_status$ahead_behind ]($style)[](fg:logo_orange bg:canvas_night)",
                    "[](fg:canvas_light bg:canvas_night)[  $time ]($style)[](fg:canvas_light bg:canvas_night)",
                ] {
                    assert!(config.contains(pair), "{pair}");
                }
                // Status row, then a white input chevron on its own line.
                assert!(config.contains(
                    "$username$directory$git_branch$git_status$cmd_duration$rust$nodejs$python$golang$java$haskell$time\n$character"
                ));
                for token in [
                    "add_newline = false",
                    "time_format = \"%H:%M\"",
                    "style_user = \"fg:ink bg:canvas_light bold\"",
                    "style = \"fg:on_primary_mute bg:hairline_on_dark bold\"",
                    "style = \"fg:ink bg:canvas_cool bold\"",
                    "style = \"fg:ink bg:logo_orange bold\"",
                    "style = \"fg:on_primary_mute bg:hairline_on_dark\"",
                    "style = \"fg:ink bg:canvas_light bold\"",
                    "success_symbol = \"[❯](fg:on_primary bold)\"",
                    "error_symbol = \"[❯](fg:on_primary bold)\"",
                    "vimcmd_symbol = \"[❮](fg:on_primary_mute bold)\"",
                    "format = ' [](fg:hairline_on_dark bg:canvas_night)[  $version ]($style)[](fg:hairline_on_dark bg:canvas_night)'",
                    "format = ' [](fg:hairline_on_dark bg:canvas_night)[  $version ]($style)[](fg:hairline_on_dark bg:canvas_night)'",
                ] {
                    assert!(config.contains(token), "{token}");
                }
            }
            let bootstrap = render_bootstrap(&runtime.config_path, &runtime.init_path, None);
            assert!(
                bootstrap
                    .contains("$env:STARSHIP_CONFIG = 'C:\\managed dir\\rustshell-night.toml'")
            );
            assert!(bootstrap.contains("\n. 'C:\\managed dir\\starship-init.ps1'\n"));
            assert!(!bootstrap.contains("bootstrap.ps1"));
        }
    }

    #[test]
    fn managed_files_refresh_atomically_and_leave_external_files_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let managed = temp.path().join("starship");
        let outside = temp.path().join("profile.ps1");
        fs::write(&outside, "# user-owned\n").unwrap();
        write_managed(&managed.join("bootstrap.ps1"), "first").unwrap();
        assert_eq!(
            fs::read_to_string(managed.join("bootstrap.ps1")).unwrap(),
            "first"
        );
        write_managed(&managed.join("bootstrap.ps1"), "second").unwrap();
        assert_eq!(
            fs::read_to_string(managed.join("bootstrap.ps1")).unwrap(),
            "second"
        );
        assert_eq!(fs::read_dir(&managed).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(outside).unwrap(), "# user-owned\n");
        let mut manager = StarshipManager::new(managed);
        assert!(!manager.can_select());
        assert_eq!(
            manager.prepare_preset(StarshipPreset::Night),
            Err("未检测到可选择的 Starship".into())
        );
    }
}
