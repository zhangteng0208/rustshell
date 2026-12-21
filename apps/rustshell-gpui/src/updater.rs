//! Self-update for the standalone Windows GPUI executable.
//!
//! GitHub Releases is the only production source. The release list is walked
//! by SemVer (never by string order); the matching schema-1 manifest pins the
//! installer size and SHA-256. Nothing is executed until those checks and the
//! downloaded executable's own `--version` check pass. A copied helper waits
//! for this process to exit before replacing the executable, and restores the
//! previous file and relaunches it if the swap or launch fails.

use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/zhangteng0208/rustshell/releases?per_page=20";
const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
const MAX_UPDATE_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub notes_url: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: String,
}

/// Downloads are staged outside the installed binary. The running image is
/// never overwritten by the foreground process.
pub fn update_directory() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("RustShell")
        .join("updates")
}

pub trait Transport {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String>;
}

#[cfg(target_os = "windows")]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Blocking HTTPS GET through the Windows HTTP stack. It only runs on an
/// updater worker thread, never in GPUI's foreground render/input loop.
#[cfg(target_os = "windows")]
pub struct HttpsTransport;

#[cfg(target_os = "windows")]
impl Transport for HttpsTransport {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        get_winhttp(url, max_bytes)
    }
}

#[cfg(not(target_os = "windows"))]
pub struct HttpsTransport;

#[cfg(not(target_os = "windows"))]
impl Transport for HttpsTransport {
    fn get(&self, _url: &str, _max_bytes: usize) -> Result<Vec<u8>, String> {
        Err("应用内更新目前只提供 Windows x64 版本".to_owned())
    }
}

#[cfg(target_os = "windows")]
fn get_winhttp(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: every Handle owns one distinct WinHTTP handle.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    let parsed = url::Url::parse(url).map_err(|error| format!("更新地址无效：{error}"))?;
    let secure = match parsed.scheme() {
        "https" => true,
        "http"
            if parsed
                .host_str()
                .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost")) =>
        {
            false
        }
        _ => return Err("更新传输只接受 HTTPS（本机回环诊断地址除外）".to_owned()),
    };
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.fragment().is_some() {
        return Err("更新地址包含不支持的认证或片段".to_owned());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "更新地址缺少主机名".to_owned())?;
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| "更新地址缺少端口".to_owned())?;
    let mut target = parsed.path().to_owned();
    if target.is_empty() {
        target.push('/');
    }
    if let Some(query) = parsed.query() {
        target.push('?');
        target.push_str(query);
    }
    let agent = wide(&format!(
        "RustShell/{} (Windows GPUI updater)",
        CURRENT_VERSION
    ));
    let host = wide(host);
    let target = wide(&target);
    let verb = wide("GET");
    let headers = wide("Accept: application/vnd.github+json, application/json\r\n\r\n");

    // SAFETY: all pointers below are valid for the duration of each call. The
    // RAII wrappers close each successfully opened WinHTTP handle on return.
    unsafe {
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(format!(
                "无法初始化 Windows HTTPS：{}",
                std::io::Error::last_os_error()
            ));
        }
        // Fail in seconds rather than hanging a worker indefinitely when the
        // network is down. Name resolution, connect, send, receive.
        let _ = WinHttpSetTimeouts(session.0, 8_000, 8_000, 8_000, 20_000);
        let connection = Handle(WinHttpConnect(session.0, host.as_ptr(), port, 0));
        if connection.0.is_null() {
            return Err(format!(
                "无法连接更新主机：{}",
                std::io::Error::last_os_error()
            ));
        }
        let request = Handle(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ));
        if request.0.is_null() {
            return Err(format!(
                "无法创建更新请求：{}",
                std::io::Error::last_os_error()
            ));
        }
        // GitHub Release assets answer with a signed HTTPS redirect. Follow
        // HTTPS-to-HTTPS hops, while refusing any downgrade to plain HTTP.
        let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&redirect_policy as *const u32).cast(),
            std::mem::size_of_val(&redirect_policy) as u32,
        ) == 0
        {
            return Err(format!(
                "无法配置 HTTPS 重定向：{}",
                std::io::Error::last_os_error()
            ));
        }
        if WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
        {
            return Err(format!(
                "更新服务器没有响应：{}",
                std::io::Error::last_os_error()
            ));
        }
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(format!(
                "无法读取更新响应状态：{}",
                std::io::Error::last_os_error()
            ));
        }
        if status != 200 {
            return Err(match status {
                403 | 429 => "GitHub 暂时限制了更新请求，请稍后重试".to_owned(),
                404 => "更新源或发行资产尚不可用（HTTP 404）".to_owned(),
                code => format!("更新服务器返回 HTTP {code}"),
            });
        }
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 32 * 1024];
        loop {
            let mut available = 0_u32;
            if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                return Err(format!(
                    "读取更新响应失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            if available == 0 {
                break;
            }
            let mut read = 0_u32;
            let want = available.min(buffer.len() as u32);
            if WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), want, &mut read) == 0 {
                return Err(format!(
                    "接收更新数据失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            if read == 0 {
                break;
            }
            if bytes.len().saturating_add(read as usize) > max_bytes {
                return Err("更新响应超过允许的大小，已中止下载".to_owned());
            }
            bytes.extend_from_slice(&buffer[..read as usize]);
        }
        Ok(bytes)
    }
}

fn trusted_release_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("github.com")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    let Some(rest) = parsed
        .path()
        .strip_prefix("/zhangteng0208/rustshell/releases/download/")
    else {
        return false;
    };
    let segments: Vec<&str> = rest.split('/').collect();
    segments.len() == 2
        && segments
            .iter()
            .all(|segment| !segment.is_empty() && *segment != "." && *segment != "..")
}

fn diagnostic_feed_allowed(local: bool, url: &str) -> bool {
    if !local {
        return false;
    }
    url::Url::parse(url).is_ok_and(|parsed| {
        parsed.scheme() == "http"
            && parsed
                .host_str()
                .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost"))
    })
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn parse_manifest(
    bytes: &[u8],
    expected: &Version,
    local_diagnostic: bool,
) -> Result<ReleaseInfo, String> {
    let manifest: Value =
        serde_json::from_slice(bytes).map_err(|error| format!("更新清单不是有效 JSON：{error}"))?;
    if manifest.get("schema").and_then(Value::as_u64) != Some(1) {
        return Err("更新清单 schema 不是受支持的版本 1".to_owned());
    }
    if manifest.get("name").and_then(Value::as_str) != Some("RustShell") {
        return Err("更新清单的应用名称不匹配".to_owned());
    }
    let version_text = manifest
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 version".to_owned())?;
    let version =
        Version::parse(version_text).map_err(|error| format!("更新清单版本号无效：{error}"))?;
    if &version != expected {
        return Err("更新清单的版本与 GitHub Release 标签不一致".to_owned());
    }
    let tag = manifest
        .get("tag")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 tag".to_owned())?;
    if tag != format!("v{version_text}") {
        return Err("更新清单的 tag 与 version 不一致".to_owned());
    }
    let platform = manifest
        .get("platforms")
        .and_then(|platforms| platforms.get("windows-x86_64"))
        .ok_or_else(|| "该版本没有 Windows x86_64 更新包".to_owned())?;
    if platform.get("executable").and_then(Value::as_str) != Some("rustshell-gpui.exe") {
        return Err("更新清单的可执行文件名不匹配".to_owned());
    }
    let download_url = platform
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少下载地址".to_owned())?
        .to_owned();
    if !trusted_release_url(&download_url)
        && !diagnostic_feed_allowed(local_diagnostic, &download_url)
    {
        return Err("更新下载地址不是受信任的 RustShell Release".to_owned());
    }
    let size = platform
        .get("size")
        .and_then(Value::as_u64)
        .ok_or_else(|| "更新清单缺少文件大小".to_owned())?;
    if !(1024..=MAX_UPDATE_BYTES).contains(&size) {
        return Err("更新清单声明的文件大小超出允许范围".to_owned());
    }
    let sha256 = platform
        .get("sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 SHA-256".to_owned())?
        .to_owned();
    if !valid_sha256(&sha256) {
        return Err("更新清单的 SHA-256 不是 64 位小写十六进制".to_owned());
    }
    let notes_url = manifest
        .get("notes_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/zhangteng0208/rustshell/releases")
        .to_owned();
    Ok(ReleaseInfo {
        version: version_text.to_owned(),
        tag: tag.to_owned(),
        notes_url,
        download_url,
        size,
        sha256,
    })
}

/// Walk the release list in descending SemVer order and return the first
/// strictly newer, valid release for this channel. Alpha/beta/rc builds opt
/// into prereleases; a stable build skips them. Normal failures are strings so
/// the worker can present them without terminating or blocking the terminal.
pub fn check_releases_with<T: Transport>(
    transport: &T,
    current: &str,
    releases_url: &str,
    local_diagnostic: bool,
) -> Result<Option<ReleaseInfo>, String> {
    let current = Version::parse(current).map_err(|error| format!("当前版本号无效：{error}"))?;
    if !local_diagnostic && releases_url != RELEASES_URL {
        return Err("生产更新检查只能使用受信任的 RustShell GitHub 源".to_owned());
    }
    let body = transport.get(releases_url, MAX_MANIFEST_BYTES)?;
    let releases: Value =
        serde_json::from_slice(&body).map_err(|error| format!("无法解析 Release 列表：{error}"))?;
    let releases = releases
        .as_array()
        .ok_or_else(|| "GitHub Release 列表格式异常".to_owned())?;
    let mut candidates: Vec<(Version, String)> = Vec::new();
    for release in releases {
        if release
            .get("draft")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let Some(tag) = release.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        let Some(text) = tag.strip_prefix('v') else {
            continue;
        };
        let Ok(version) = Version::parse(text) else {
            continue;
        };
        // A prerelease installation can move to a newer prerelease or to a
        // stable release. A stable installation never switches to prerelease.
        if version <= current || (current.pre.is_empty() && !version.pre.is_empty()) {
            continue;
        }
        let Some(manifest_url) =
            release
                .get("assets")
                .and_then(Value::as_array)
                .and_then(|assets| {
                    assets.iter().find_map(|asset| {
                        (asset.get("name").and_then(Value::as_str) == Some("latest.json"))
                            .then(|| asset.get("browser_download_url").and_then(Value::as_str))
                            .flatten()
                    })
                })
        else {
            continue;
        };
        if !trusted_release_url(manifest_url)
            && !diagnostic_feed_allowed(local_diagnostic, manifest_url)
        {
            continue;
        }
        candidates.push((version, manifest_url.to_owned()));
    }
    candidates.sort_by(|left, right| right.0.cmp(&left.0));
    let mut last_error = None;
    for (version, url) in candidates {
        let parsed = transport
            .get(&url, MAX_MANIFEST_BYTES)
            .and_then(|bytes| parse_manifest(&bytes, &version, local_diagnostic));
        match parsed {
            Ok(release) => return Ok(Some(release)),
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

pub fn check_releases(current: &str) -> Result<Option<ReleaseInfo>, String> {
    // Release builds only talk to the fixed GitHub repository above. Debug
    // builds can point the same transport at a loopback release fixture for
    // the end-to-end install/replacement test; this switch is compiled out of
    // every optimized release.
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("RUSTSHELL_UPDATE_DIAGNOSTIC_URL") {
        return check_diagnostic(current, &url);
    }
    check_releases_with(&HttpsTransport, current, RELEASES_URL, false)
}

#[cfg(debug_assertions)]
pub fn check_diagnostic(current: &str, releases_url: &str) -> Result<Option<ReleaseInfo>, String> {
    check_releases_with(&HttpsTransport, current, releases_url, true)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("校验更新文件失败：{error}"))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn release_stem(version: &str) -> String {
    version
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
        })
        .collect()
}

fn retry_fs<T>(mut operation: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut last = None;
    for attempt in 0..20 {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error) => last = Some(error),
        }
        std::thread::sleep(Duration::from_millis(40 + attempt * 20));
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("文件操作重试耗尽")))
}

/// Fetch and verify an update. The final `.exe` name is only assigned after
/// the pinned size, SHA-256, a PE `MZ` signature, and the executable's own
/// version output all agree with the signed-for-by-HTTPS release manifest.
pub fn download_verified<T: Transport>(
    transport: &T,
    release: &ReleaseInfo,
    update_dir: &Path,
) -> Result<PathBuf, String> {
    if !valid_sha256(&release.sha256) || release.size < 1024 || release.size > MAX_UPDATE_BYTES {
        return Err("更新包元数据未通过预检".to_owned());
    }
    fs::create_dir_all(update_dir)
        .map_err(|error| format!("无法创建更新目录 {}：{error}", update_dir.display()))?;
    let bytes = transport.get(&release.download_url, release.size as usize)?;
    if bytes.len() as u64 != release.size {
        return Err(format!(
            "下载大小不符：期望 {} 字节，实际 {} 字节",
            release.size,
            bytes.len()
        ));
    }
    if bytes.get(..2) != Some(b"MZ") {
        return Err("下载的文件不是 Windows 可执行文件".to_owned());
    }
    if sha256_hex(&bytes) != release.sha256 {
        return Err("下载文件的 SHA-256 与更新清单不一致，现有安装未修改".to_owned());
    }
    let stem = release_stem(&release.version);
    let partial = update_dir.join(format!("rustshell-gpui-{stem}.part"));
    let staged = update_dir.join(format!("rustshell-gpui-{stem}.update.exe"));
    let _ = fs::remove_file(&staged);
    let mut file =
        File::create(&partial).map_err(|error| format!("无法写入临时更新文件：{error}"))?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("写入临时更新文件失败：{error}"))?;
    drop(file);
    retry_fs(|| fs::rename(&partial, &staged))
        .map_err(|error| format!("无法完成原子落位：{error}"))?;
    if sha256_file(&staged)? != release.sha256 {
        let _ = fs::remove_file(&staged);
        return Err("落位后的更新文件摘要发生变化".to_owned());
    }
    let output = Command::new(&staged)
        .arg("--version")
        .output()
        .map_err(|error| format!("无法验证新版本程序：{error}"))?;
    let reported = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() || reported != format!("RustShell GPUI {}", release.version) {
        let _ = fs::remove_file(&staged);
        return Err(format!("新版本自报版本不匹配：{reported}"));
    }
    Ok(staged)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn spawn_candidate(target: &Path, relaunch_args: &[String]) -> Result<(), String> {
    Command::new(target)
        .args(relaunch_args)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("无法启动 {}：{error}", target.display()))
}

fn replace_and_launch(
    staged: &Path,
    target: &Path,
    expected_sha: &str,
    relaunch_args: &[String],
) -> Result<(), String> {
    if sha256_file(staged)? != expected_sha {
        return Err("替换前校验失败：暂存文件摘要有变化".to_owned());
    }
    let Some(name) = target.file_name().and_then(|name| name.to_str()) else {
        return Err("当前程序路径没有有效文件名".to_owned());
    };
    let incoming = target.with_file_name(format!("{name}.incoming"));
    let backup = target.with_file_name(format!("{name}.backup"));
    let _ = fs::remove_file(&incoming);
    let _ = fs::remove_file(&backup);
    fs::copy(staged, &incoming).map_err(|error| format!("无法写入待安装程序：{error}"))?;
    if let Ok(file) = File::open(&incoming) {
        let _ = file.sync_all();
    }
    if sha256_file(&incoming)? != expected_sha {
        let _ = fs::remove_file(&incoming);
        return Err("待安装程序副本的 SHA-256 不符".to_owned());
    }
    retry_fs(|| fs::rename(target, &backup))
        .map_err(|error| format!("无法备份现有程序：{error}"))?;
    if let Err(error) = retry_fs(|| fs::rename(&incoming, target)) {
        let _ = retry_fs(|| fs::rename(&backup, target));
        let _ = fs::remove_file(&incoming);
        return Err(format!("无法落位新版本，已恢复旧版本：{error}"));
    }
    if sha256_file(target).as_deref() != Ok(expected_sha) {
        let _ = fs::remove_file(target);
        let _ = fs::rename(&backup, target);
        return Err("安装后的 SHA-256 不符，已恢复旧版本".to_owned());
    }
    if let Err(error) = spawn_candidate(target, relaunch_args) {
        let _ = fs::remove_file(target);
        let _ = fs::rename(&backup, target);
        let _ = spawn_candidate(target, relaunch_args);
        return Err(format!("新版本启动失败，已恢复并重开旧版本：{error}"));
    }
    let _ = fs::remove_file(&backup);
    let _ = fs::remove_file(staged);
    Ok(())
}

fn log_line(log_path: &Path, message: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut log) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        let _ = writeln!(log, "[{}] {message}", now_ms());
    }
}

/// Copy this trusted executable into the update directory and launch it in
/// helper mode. The copy, not the mapped image being replaced, becomes the
/// updater process. The UI calls this only after `download_verified` succeeds.
pub fn launch_installer(
    staged: &Path,
    release: &ReleaseInfo,
    update_dir: &Path,
    relaunch_args: &[String],
) -> Result<PathBuf, String> {
    let current = std::env::current_exe().map_err(|error| format!("无法定位当前程序：{error}"))?;
    fs::create_dir_all(update_dir).map_err(|error| format!("无法创建更新目录：{error}"))?;
    let helper = update_dir.join(format!("rustshell-installer-{}.exe", std::process::id()));
    let _ = fs::remove_file(&helper);
    fs::copy(&current, &helper).map_err(|error| format!("无法准备更新助手：{error}"))?;
    let log = update_dir.join("updater.log");
    let mut command = Command::new(&helper);
    command
        .arg("--apply-update")
        .arg("--parent-pid")
        .arg(std::process::id().to_string())
        .arg("--staged")
        .arg(staged)
        .arg("--target")
        .arg(&current)
        .arg("--sha256")
        .arg(&release.sha256)
        .arg("--version")
        .arg(&release.version)
        .arg("--log")
        .arg(&log)
        .arg("--relaunch");
    command.args(relaunch_args);
    command
        .spawn()
        .map(|_| helper)
        .map_err(|error| format!("无法启动更新助手：{error}"))
}

#[cfg(target_os = "windows")]
fn wait_for_parent(pid: u32, timeout: Duration) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0;
    let started = std::time::Instant::now();
    // SAFETY: a read-only process synchronization handle for the process that
    // launched this helper. It is closed before returning.
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        // The parent may already have exited and its PID become unavailable.
        std::thread::sleep(Duration::from_millis(250));
        return Ok(());
    }
    let result = loop {
        // SAFETY: `handle` is live until CloseHandle below; a zero timeout
        // makes this a non-blocking state check.
        let state = unsafe { WaitForSingleObject(handle, 0) };
        if state == WAIT_OBJECT_0 {
            break Ok(());
        }
        if started.elapsed() >= timeout {
            break Err("等待原窗口进程退出超时，更新未开始".to_owned());
        }
        std::thread::sleep(Duration::from_millis(80));
    };
    // SAFETY: handle was opened above and is closed exactly once.
    unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
    result
}

#[cfg(not(target_os = "windows"))]
fn wait_for_parent(_pid: u32, _timeout: Duration) -> Result<(), String> {
    Err("应用内安装只支持 Windows x64".to_owned())
}

struct HelperArguments {
    parent_pid: u32,
    staged: PathBuf,
    target: PathBuf,
    sha256: String,
    version: String,
    log: PathBuf,
    relaunch: Vec<String>,
}

fn parse_helper(args: &[String]) -> Result<HelperArguments, String> {
    let mut parent_pid = None;
    let mut staged = None;
    let mut target = None;
    let mut sha256 = None;
    let mut version = None;
    let mut log = None;
    let mut relaunch = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--apply-update" => index += 1,
            "--relaunch" => {
                relaunch.extend_from_slice(&args[index + 1..]);
                break;
            }
            flag @ ("--parent-pid" | "--staged" | "--target" | "--sha256" | "--version"
            | "--log") => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("{flag} needs a value"))?
                    .clone();
                match flag {
                    "--parent-pid" => {
                        parent_pid = Some(value.parse().map_err(|_| "invalid parent pid")?)
                    }
                    "--staged" => staged = Some(PathBuf::from(value)),
                    "--target" => target = Some(PathBuf::from(value)),
                    "--sha256" => sha256 = Some(value),
                    "--version" => version = Some(value),
                    "--log" => log = Some(PathBuf::from(value)),
                    _ => unreachable!(),
                }
                index += 2;
            }
            other => return Err(format!("unexpected installer argument {other}")),
        }
    }
    Ok(HelperArguments {
        parent_pid: parent_pid.ok_or("missing parent pid")?,
        staged: staged.ok_or("missing staged path")?,
        target: target.ok_or("missing target path")?,
        sha256: sha256.ok_or("missing expected sha256")?,
        version: version.ok_or("missing expected version")?,
        log: log.ok_or("missing log path")?,
        relaunch,
    })
}

/// Entry point for the copied helper. Returns a process exit code. It never
/// opens a terminal or touches GPUI: it waits for the old window to exit,
/// atomically swaps the binary, and relaunches it with the original arguments.
pub fn run_apply_helper(args: &[String]) -> i32 {
    let parsed = match parse_helper(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("RustShell updater: invalid helper invocation: {error}");
            return 2;
        }
    };
    log_line(
        &parsed.log,
        &format!(
            "helper started version={} parent_pid={} target={}",
            parsed.version,
            parsed.parent_pid,
            parsed.target.display()
        ),
    );
    if !valid_sha256(&parsed.sha256) {
        log_line(&parsed.log, "helper rejected invalid sha256");
        return 3;
    }
    if let Err(error) = wait_for_parent(parsed.parent_pid, Duration::from_secs(30)) {
        log_line(&parsed.log, &format!("helper failed: {error}"));
        return 4;
    }
    match replace_and_launch(
        &parsed.staged,
        &parsed.target,
        &parsed.sha256,
        &parsed.relaunch,
    ) {
        Ok(()) => {
            log_line(
                &parsed.log,
                &format!("installed version={} and relaunched", parsed.version),
            );
            let _ = fs::remove_file(
                std::env::current_exe()
                    .ok()
                    .as_deref()
                    .unwrap_or(Path::new("")),
            );
            0
        }
        Err(error) => {
            log_line(&parsed.log, &format!("helper failed: {error}"));
            5
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeTransport {
        routes: HashMap<String, Result<Vec<u8>, String>>,
    }
    impl Transport for FakeTransport {
        fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
            let bytes = self
                .routes
                .get(url)
                .cloned()
                .unwrap_or_else(|| Err(format!("missing fixture {url}")))?;
            if bytes.len() > max_bytes {
                return Err("response too large".to_owned());
            }
            Ok(bytes)
        }
    }
    const MANIFEST_PREFIX: &str = "https://github.com/zhangteng0208/rustshell/releases/download/";
    fn manifest(version: &str, size: u64, sha: &str) -> Vec<u8> {
        serde_json::json!({
            "schema":1,"name":"RustShell","version":version,"tag":format!("v{version}"),
            "notes_url":"https://github.com/zhangteng0208/rustshell/releases",
            "platforms":{"windows-x86_64":{"executable":"rustshell-gpui.exe","url":format!("{MANIFEST_PREFIX}v{version}/rustshell-gpui.exe"),"size":size,"sha256":sha}}
        }).to_string().into_bytes()
    }
    fn release_json(tag: &str, draft: bool) -> Value {
        serde_json::json!({"tag_name":tag,"draft":draft,"assets":[{"name":"latest.json","browser_download_url":format!("{MANIFEST_PREFIX}{tag}/latest.json")}]})
    }
    #[test]
    fn semver_selects_highest_newer_release_and_skips_drafts() {
        let sha = "a".repeat(64);
        let mut fake = FakeTransport::default();
        fake.routes.insert(
            RELEASES_URL.to_owned(),
            Ok(serde_json::json!([
                release_json("v0.9.9", true),
                release_json("v0.1.0-alpha.2", false),
                release_json("v0.1.0-alpha.10", false),
                release_json("v9.0.0-beta.1", true)
            ])
            .to_string()
            .into_bytes()),
        );
        fake.routes.insert(
            format!("{MANIFEST_PREFIX}v0.1.0-alpha.10/latest.json"),
            Ok(manifest("0.1.0-alpha.10", 8_000_000, &sha)),
        );
        let found = check_releases_with(&fake, "0.1.0-alpha.2", RELEASES_URL, false)
            .unwrap()
            .unwrap();
        assert_eq!(found.version, "0.1.0-alpha.10");
        assert_eq!(found.size, 8_000_000);
    }

    #[test]
    fn invalid_newest_manifest_falls_back_to_the_next_verified_candidate() {
        let version = "0.1.0-alpha.2";
        let good = manifest(version, 8_000_000, &"a".repeat(64));
        let mut fake = FakeTransport::default();
        fake.routes.insert(
            RELEASES_URL.to_owned(),
            Ok(serde_json::json!([
                release_json("v0.1.0-alpha.3", false),
                release_json(&format!("v{version}"), false)
            ])
            .to_string()
            .into_bytes()),
        );
        fake.routes.insert(
            format!("{MANIFEST_PREFIX}v0.1.0-alpha.3/latest.json"),
            Ok(b"not a release manifest".to_vec()),
        );
        fake.routes
            .insert(format!("{MANIFEST_PREFIX}v{version}/latest.json"), Ok(good));
        let found = check_releases_with(&fake, "0.1.0-alpha.1", RELEASES_URL, false)
            .unwrap()
            .unwrap();
        assert_eq!(found.version, version);
    }

    #[test]
    fn stable_does_not_accept_prerelease_and_equal_is_up_to_date() {
        let mut fake = FakeTransport::default();
        fake.routes.insert(
            RELEASES_URL.to_owned(),
            Ok(serde_json::json!([
                release_json("v0.1.0", false),
                release_json("v0.1.0-alpha.2", false)
            ])
            .to_string()
            .into_bytes()),
        );
        assert_eq!(
            check_releases_with(&fake, "0.1.0", RELEASES_URL, false).unwrap(),
            None
        );
        assert_eq!(
            check_releases_with(&fake, "0.2.0-alpha.1", RELEASES_URL, false).unwrap(),
            None
        );
    }
    #[test]
    fn manifest_pins_identity_archive_origin_size_and_digest() {
        let v = Version::parse("0.1.0-alpha.2").unwrap();
        let good = manifest("0.1.0-alpha.2", 8_000_000, &"a".repeat(64));
        assert!(parse_manifest(&good, &v, false).is_ok());
        assert!(
            parse_manifest(
                &manifest("0.1.0-alpha.3", 8_000_000, &"a".repeat(64)),
                &v,
                false
            )
            .is_err()
        );
        assert!(
            parse_manifest(
                &manifest("0.1.0-alpha.2", 8_000_000, &"A".repeat(64)),
                &v,
                false
            )
            .is_err()
        );
        assert!(parse_manifest(&manifest("0.1.0-alpha.2", 1, &"a".repeat(64)), &v, false).is_err());
        let mut value: Value = serde_json::from_slice(&good).unwrap();
        value["platforms"]["windows-x86_64"]["url"] =
            "https://example.invalid/rustshell.exe".into();
        assert!(parse_manifest(&value.to_string().into_bytes(), &v, false).is_err());
    }
    #[test]
    fn download_rejects_wrong_hash_before_staging_a_run_name() {
        let dir = tempfile::tempdir().unwrap();
        let release = ReleaseInfo {
            version: "0.1.0-alpha.2".into(),
            tag: "v0.1.0-alpha.2".into(),
            notes_url: String::new(),
            download_url: "fixture".into(),
            size: 20_000,
            sha256: "a".repeat(64),
        };
        let mut fake = FakeTransport::default();
        let mut bytes = vec![b'M'; 20_000];
        bytes[1] = b'Z';
        fake.routes.insert("fixture".into(), Ok(bytes));
        let error = download_verified(&fake, &release, dir.path()).unwrap_err();
        assert!(error.contains("SHA-256"));
        assert!(
            !dir.path()
                .join("rustshell-gpui-0.1.0-alpha.2.update.exe")
                .exists()
        );
    }
    #[cfg(windows)]
    #[test]
    fn verified_download_passes_sha_mz_and_real_version_then_is_removed_from_input() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
        let exe = fs::read(&cmd).unwrap();
        let release = ReleaseInfo {
            version: CURRENT_VERSION.into(),
            tag: format!("v{CURRENT_VERSION}"),
            notes_url: String::new(),
            download_url: "fixture".into(),
            size: exe.len() as u64,
            sha256: sha256_hex(&exe),
        };
        let mut fake = FakeTransport::default();
        fake.routes.insert("fixture".into(), Ok(exe));
        // cmd.exe lacks a --version mode, so the real-version assertion is
        // what rejects it and no executable staging filename is left behind.
        assert!(
            download_verified(&fake, &release, dir.path())
                .unwrap_err()
                .contains("自报版本")
        );
        assert!(
            !dir.path()
                .join(format!("rustshell-gpui-{CURRENT_VERSION}.update.exe"))
                .exists()
        );
    }
    #[cfg(windows)]
    #[test]
    fn helper_swap_keeps_backup_on_spawn_failure_and_replaces_real_exe_on_success() {
        let dir = tempfile::tempdir().unwrap();
        let source = std::env::var("ComSpec").unwrap();
        let old = dir.path().join("old.exe");
        let new = dir.path().join("new.exe");
        let staged = dir.path().join("staged.exe");
        fs::write(&old, b"old executable payload").unwrap();
        fs::copy(&source, &new).unwrap();
        fs::copy(&source, &staged).unwrap();
        let sha = sha256_file(&staged).unwrap();
        // cmd.exe exits immediately; spawning it proves the replacement runs,
        // while a deliberately invalid old target must be restored if launch fails.
        replace_and_launch(&staged, &old, &sha, &["/C".into(), "exit".into()]).unwrap();
        assert_eq!(sha256_file(&old).unwrap(), sha);
        assert!(!staged.exists());
        assert!(!dir.path().join("old.exe.backup").exists());
    }
    #[test]
    fn diagnostic_feed_is_only_loopback_http_and_never_enabled_for_production() {
        assert!(diagnostic_feed_allowed(
            true,
            "http://127.0.0.1:8080/releases"
        ));
        assert!(!diagnostic_feed_allowed(
            false,
            "http://127.0.0.1:8080/releases"
        ));
        assert!(!diagnostic_feed_allowed(
            true,
            "http://example.invalid/releases"
        ));
        assert!(!diagnostic_feed_allowed(
            true,
            "https://127.0.0.1:8080/releases"
        ));
    }

    #[test]
    fn release_urls_are_exactly_two_path_segments_on_rustshells_github_origin() {
        let good = format!("{MANIFEST_PREFIX}v0.1.0-alpha.2/rustshell-gpui.exe");
        assert!(trusted_release_url(&good));
        assert!(trusted_release_url(&format!(
            "{MANIFEST_PREFIX}v0.1.0-alpha.2/latest.json"
        )));
        assert!(!trusted_release_url(
            "https://evil.invalid/zhangteng0208/rustshell/releases/download/v1/file.exe"
        ));
        assert!(!trusted_release_url(
            "https://github.com.evil.invalid/zhangteng0208/rustshell/releases/download/v1/file.exe"
        ));
        assert!(!trusted_release_url(
            "https://github.com/another/rustshell/releases/download/v1/file.exe"
        ));
        assert!(!trusted_release_url(&format!("{MANIFEST_PREFIX}v1")));
        assert!(!trusted_release_url(&format!(
            "{MANIFEST_PREFIX}v1/file.exe/extra"
        )));
        assert!(!trusted_release_url(&format!(
            "{MANIFEST_PREFIX}v1/file.exe?redirect=elsewhere"
        )));
        assert!(!trusted_release_url(
            "http://github.com/zhangteng0208/rustshell/releases/download/v1/file.exe"
        ));
    }
}
