//! End-to-end checks for the console settings companion. These run the real
//! binary against temporary files, never the user's Windows Terminal settings.

use std::fs;
use std::process::{Command, Output};

use rustshell_settings::{Profile, Settings};

fn config_tool(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rustshell-config"))
        .args(args)
        .output()
        .expect("launch rustshell-config")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("RustShell CLI output is UTF-8")
}

fn isolated_base() -> Settings {
    Settings {
        auto_discover_profiles: false,
        default_profile: Some("existing".to_owned()),
        profiles: vec![Profile {
            id: "existing".to_owned(),
            name: "Existing Shell".to_owned(),
            program: "cmd.exe".to_owned(),
            args: vec!["/D".to_owned()],
            ..Profile::default()
        }],
        ..Settings::default()
    }
}

const SOURCE: &str = r##"{
  // A small JSONC document in Windows Terminal's real settings dialect.
  "defaultProfile": "{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}",
  "copyOnSelect": true,
  "keybindings": [{ "command": "paste", "keys": "ctrl+v" }],
  "profiles": {
    "defaults": { "font": { "face": "Cascadia Mono", "size": 10.5 } },
    "list": [{
      "guid": "{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}",
      "name": "Imported Shell",
      "commandline": "\"C:\\Program Files\\Tool\\shell.exe\" --login \"two words\"",
      "startingDirectory": "~/workspace",
      "font": { "face": "Cascadia Code", "size": 12, },
      "cursorShape": "bar",
      "colorScheme": "Mine",
    },],
  },
  "schemes": [{ "name": "Mine", "background": "#010203", "foreground": "#fafafa" }],
}"##;

#[test]
fn preview_has_no_side_effects_and_explicit_write_is_an_idempotent_import() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("wt-source.json");
    let config = directory
        .path()
        .join("new")
        .join("nested")
        .join("rustshell.json");
    fs::write(&source, SOURCE).unwrap();
    isolated_base().save(&config).unwrap();
    // Exercise creation of the destination directory too.
    let nested = directory
        .path()
        .join("fresh")
        .join("deep")
        .join("settings.json");
    let original_source = fs::read(&source).unwrap();
    let original_base = fs::read(&config).unwrap();

    let preview = config_tool(&["--help".as_ref()]);
    assert!(preview.status.success());
    assert!(text(&preview.stdout).contains("import-wt"));

    let preview = config_tool(&[
        "import-wt".as_ref(),
        "--source".as_ref(),
        source.as_os_str(),
        "--config".as_ref(),
        config.as_os_str(),
    ]);
    assert!(preview.status.success(), "{}", text(&preview.stderr));
    let stdout = text(&preview.stdout);
    assert!(stdout
        .contains("[已导入] 终端配置 wt-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee ← “Imported Shell”"));
    assert!(stdout.contains("[未支持] keybindings："));
    assert!(stdout.contains("预览完成：未写入任何文件。"));
    assert!(!stdout.contains("已原子写入"));
    assert_eq!(fs::read(&source).unwrap(), original_source);
    assert_eq!(fs::read(&config).unwrap(), original_base);

    let write = config_tool(&[
        "import-wt".as_ref(),
        "--config".as_ref(),
        nested.as_os_str(),
        "--write".as_ref(),
        "--source".as_ref(),
        source.as_os_str(),
    ]);
    assert!(write.status.success(), "{}", text(&write.stderr));
    assert!(text(&write.stdout).contains("已原子写入 RustShell 配置"));
    assert_eq!(
        fs::read(&source).unwrap(),
        original_source,
        "Windows Terminal source is read-only"
    );
    let imported = Settings::load(&nested).unwrap();
    // The fresh destination had no prior settings, so normal first-run
    // discovery remains enabled alongside the imported terminals.
    assert!(imported.auto_discover_profiles);
    assert_eq!(
        imported.default_profile.as_deref(),
        Some("wt-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
    );
    assert!(!imported.profiles.is_empty());
    let profile = imported
        .profile("wt-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
        .unwrap();
    assert_eq!(profile.name, "Imported Shell");
    assert_eq!(profile.program, r"C:\Program Files\Tool\shell.exe");
    assert_eq!(profile.args, ["--login", "two words"]);
    let expected_cwd = format!(r"{}\workspace", std::env::var("USERPROFILE").unwrap());
    assert_eq!(profile.cwd.as_deref(), Some(expected_cwd.as_str()));
    assert_eq!(imported.appearance.font_family, "Cascadia Code");
    assert_eq!(imported.appearance.font_size, 16.0);
    assert_eq!(imported.appearance.theme.name, "Mine");
    assert_eq!(imported.appearance.theme.background, "#010203");
    assert!(imported.terminal.copy_on_select);

    let first_written = fs::read(&nested).unwrap();
    let again = config_tool(&[
        "import-wt".as_ref(),
        "--source".as_ref(),
        source.as_os_str(),
        "--config".as_ref(),
        nested.as_os_str(),
        "--write".as_ref(),
    ]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(text(&again.stdout)
        .contains("终端配置 wt-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee ← “Imported Shell”"));
    assert_eq!(Settings::load(&nested).unwrap().profiles, imported.profiles);
    assert_eq!(
        fs::read(&nested).unwrap(),
        first_written,
        "second identical import is deterministic"
    );

    let listed = config_tool(&[
        "list-profiles".as_ref(),
        "--config".as_ref(),
        nested.as_os_str(),
    ]);
    assert!(listed.status.success(), "{}", text(&listed.stderr));
    let listed_text = text(&listed.stdout);
    assert!(listed_text.contains("* wt-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"));
    assert!(listed_text.contains("Imported Shell"));
}

#[test]
fn writing_the_source_onto_itself_is_rejected_without_modification() {
    let directory = tempfile::tempdir().unwrap();
    let same = directory.path().join("settings.json");
    fs::write(&same, SOURCE).unwrap();
    let before = fs::read(&same).unwrap();
    let result = config_tool(&[
        "import-wt".as_ref(),
        "--source".as_ref(),
        same.as_os_str(),
        "--config".as_ref(),
        same.as_os_str(),
        "--write".as_ref(),
    ]);
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("指向同一文件"));
    assert_eq!(fs::read(&same).unwrap(), before);
}

#[test]
fn malformed_source_does_not_replace_an_existing_rustshell_config() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("broken.json");
    let config = directory.path().join("rustshell.json");
    fs::write(&source, "{ \"profiles\": [ // truncated").unwrap();
    isolated_base().save(&config).unwrap();
    let before = fs::read(&config).unwrap();
    let result = config_tool(&[
        "import-wt".as_ref(),
        "--source".as_ref(),
        source.as_os_str(),
        "--config".as_ref(),
        config.as_os_str(),
        "--write".as_ref(),
    ]);
    assert!(!result.status.success());
    let stderr = text(&result.stderr);
    assert!(stderr.contains("解析 Windows Terminal 配置"), "{stderr}");
    assert_eq!(fs::read(&config).unwrap(), before);
    assert!(
        text(&result.stdout).is_empty(),
        "failed import must not claim it applied anything"
    );
    let leftovers: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(
        leftovers.len(),
        2,
        "no temporary file left behind: {leftovers:?}"
    );
    assert!(leftovers.iter().any(|name| name == "broken.json"));
    assert!(leftovers.iter().any(|name| name == "rustshell.json"));
}

#[test]
fn invalid_arguments_fail_cleanly() {
    let result = config_tool(&["import-wt".as_ref(), "--unknown".as_ref()]);
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("未知参数"));
    let result = config_tool(&["import-wt".as_ref()]);
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("需要 --source"));
    let result = config_tool(&["no-such-command".as_ref()]);
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("未知命令"));
}
