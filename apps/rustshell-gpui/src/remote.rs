//! Saved SSH endpoints and the small SFTP client used by the remote file tree.
//!
//! Passwords and key passphrases are encrypted with Windows DPAPI before they
//! are written beside the active configuration. Authentication happens in the
//! system OpenSSH client; this executable only acts as its short-lived askpass
//! helper. Directory listings speak the SFTP v3 wiring protocol directly over
//! `ssh -s sftp`, so remote filenames never become command-line input.

use std::{
    env,
    ffi::OsString,
    fs, io,
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use crate::directory::{EntryKind, RawEntry};

pub(crate) const ASKPASS_ENV: &str = "RUSTSHELL_SSH_ASKPASS";
const STORE_ENV: &str = "RUSTSHELL_SSH_STORE";
const CREDENTIAL_ENV: &str = "RUSTSHELL_SSH_CREDENTIAL";
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PACKET: usize = 16 * 1024 * 1024;
const MAX_REMOTE_ENTRIES: usize = 100_000;
const MAX_READDIR_BATCHES: usize = 4096;

const FXP_INIT: u8 = 1;
const FXP_VERSION: u8 = 2;
const FXP_CLOSE: u8 = 4;
const FXP_OPENDIR: u8 = 11;
const FXP_READDIR: u8 = 12;
const FXP_REALPATH: u8 = 16;
const FXP_STATUS: u8 = 101;
const FXP_HANDLE: u8 = 102;
const FXP_NAME: u8 = 104;

const FX_OK: u32 = 0;
const FX_EOF: u32 = 1;
const FX_NO_SUCH_FILE: u32 = 2;
const FX_PERMISSION_DENIED: u32 = 3;
const ATTR_SIZE: u32 = 0x0000_0001;
const ATTR_UIDGID: u32 = 0x0000_0002;
const ATTR_PERMISSIONS: u32 = 0x0000_0004;
const ATTR_ACMODTIME: u32 = 0x0000_0008;
const ATTR_EXTENDED: u32 = 0x8000_0000;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SshCredential {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) username: String,
    pub(crate) key_path: Option<String>,
    secret_hex: String,
}

impl std::fmt::Debug for SshCredential {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SshCredential")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("key_path", &self.key_path)
            .field("secret_hex", &"[protected]")
            .finish()
    }
}

impl SshCredential {
    pub(crate) fn endpoint(&self) -> String {
        format!("{}@{}:{}", self.username, self.host, self.port)
    }

    pub(crate) fn auth_label(&self) -> &'static str {
        if self.key_path.is_some() {
            "密钥"
        } else {
            "密码"
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteContext {
    pub(crate) credential: SshCredential,
    pub(crate) store_path: PathBuf,
}

impl RemoteContext {
    pub(crate) fn new(credential: SshCredential, store_path: PathBuf) -> Self {
        Self {
            credential,
            store_path,
        }
    }
}

pub(crate) fn credential_store_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("ssh-credentials.json")
}

fn known_hosts_path(store_path: &Path) -> PathBuf {
    store_path.with_file_name("ssh_known_hosts")
}

pub(crate) fn load_credentials(path: &Path) -> io::Result<Vec<SshCredential>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let root: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| io::Error::other(format!("凭据文件格式错误：{error}")))?;
    if root.get("version").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(io::Error::other("不支持的凭据文件版本"));
    }
    let items = root
        .get("credentials")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| io::Error::other("凭据文件缺少 credentials 列表"))?;
    let mut credentials = Vec::with_capacity(items.len());
    for item in items {
        let id = item
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .filter(|id| *id != 0)
            .ok_or_else(|| io::Error::other("凭据 id 无效"))?;
        let host = text_field(item, "host")?;
        let username = text_field(item, "username")?;
        let port = item
            .get("port")
            .and_then(serde_json::Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0)
            .ok_or_else(|| io::Error::other("凭据端口无效"))?;
        let name = item
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let key_path = item
            .get("key_path")
            .and_then(serde_json::Value::as_str)
            .filter(|path| !path.is_empty())
            .map(str::to_owned);
        let secret_hex = text_field(item, "secret")?;
        if decode_hex(&secret_hex).is_none() {
            return Err(io::Error::other("凭据密文格式无效"));
        }
        if credentials
            .iter()
            .any(|credential: &SshCredential| credential.id == id)
        {
            return Err(io::Error::other("凭据 id 重复"));
        }
        validate_fields(&host, port, &username)?;
        credentials.push(SshCredential {
            id,
            name: if name.trim().is_empty() {
                format!("{username}@{}", host.trim())
            } else {
                name
            },
            host,
            port,
            username,
            key_path,
            secret_hex,
        });
    }
    Ok(credentials)
}

fn text_field(item: &serde_json::Value, key: &str) -> io::Result<String> {
    item.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other(format!("凭据字段 {key} 无效")))
}

fn validate_fields(host: &str, port: u16, username: &str) -> io::Result<()> {
    let valid = port != 0
        && !host.trim().is_empty()
        && host.trim() == host
        && !host.starts_with('-')
        && !host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '@')
        && !username.is_empty()
        && !username.starts_with('-')
        && !username
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '@');
    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "请检查主机地址、端口和用户名",
        ))
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_credential(
    id: u64,
    name: &str,
    host: &str,
    port: &str,
    username: &str,
    key_path: &str,
    secret: &str,
) -> io::Result<SshCredential> {
    let port = port
        .trim()
        .parse::<u16>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "端口需为 1–65535"))?;
    let host = host.trim();
    let username = username.trim();
    validate_fields(host, port, username)?;
    let key_path = key_path.trim().trim_matches('"');
    let mode_is_key = !key_path.is_empty();
    if !mode_is_key && secret.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "请输入登录密码",
        ));
    }
    if mode_is_key && !Path::new(key_path).is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "找不到所选私钥文件",
        ));
    }
    if secret.chars().any(|c| c == '\r' || c == '\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "密码或口令中不可包含换行",
        ));
    }
    let protected = protect_secret(secret.as_bytes())?;
    let display_name = if name.trim().is_empty() {
        format!("{username}@{host}")
    } else {
        name.trim().to_owned()
    };
    Ok(SshCredential {
        id,
        name: display_name,
        host: host.to_owned(),
        port,
        username: username.to_owned(),
        key_path: mode_is_key.then(|| key_path.to_owned()),
        secret_hex: encode_hex(&protected),
    })
}

pub(crate) fn save_credentials(path: &Path, credentials: &[SshCredential]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let items: Vec<serde_json::Value> = credentials
        .iter()
        .map(|credential| {
            let mut item = serde_json::Map::new();
            item.insert("id".to_owned(), credential.id.into());
            item.insert("name".to_owned(), credential.name.clone().into());
            item.insert("host".to_owned(), credential.host.clone().into());
            item.insert("port".to_owned(), credential.port.into());
            item.insert("username".to_owned(), credential.username.clone().into());
            if let Some(key_path) = &credential.key_path {
                item.insert("key_path".to_owned(), key_path.clone().into());
            }
            item.insert("secret".to_owned(), credential.secret_hex.clone().into());
            serde_json::Value::Object(item)
        })
        .collect();
    let mut root = serde_json::Map::new();
    root.insert("version".to_owned(), 1u32.into());
    root.insert("credentials".to_owned(), items.into());
    let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(root))
        .map_err(|error| io::Error::other(error.to_string()))?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)?;
    replace_file(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(())
}

#[cfg(windows)]
fn replace_file(temporary: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>()
    };
    let from = wide(temporary);
    let to = wide(destination);
    // SAFETY: both paths are nul-terminated UTF-16 buffers live for the call.
    let moved = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace_file(temporary: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(temporary, destination)
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        encoded.push(DIGITS[(byte >> 4) as usize] as char);
        encoded.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes = text.as_bytes();
    let digit = |value: u8| match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    };
    let mut decoded = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        decoded.push((digit(pair[0])? << 4) | digit(pair[1])?);
    }
    Some(decoded)
}

/// Entry point for OpenSSH's askpass callback. The helper writes only the
/// requested secret to the inherited stdout and never opens a window.
pub(crate) fn write_askpass_secret() -> bool {
    let Ok(store_path) = env::var(STORE_ENV) else {
        return false;
    };
    let Ok(id) = env::var(CREDENTIAL_ENV)
        .and_then(|id| id.parse::<u64>().map_err(|_| env::VarError::NotPresent))
    else {
        return false;
    };
    let Ok(credentials) = load_credentials(Path::new(&store_path)) else {
        return false;
    };
    let Some(credential) = credentials.iter().find(|credential| credential.id == id) else {
        return false;
    };
    let Some(protected) = decode_hex(&credential.secret_hex) else {
        return false;
    };
    let Ok(secret) = unprotect_secret(&protected) else {
        return false;
    };
    if secret.contains(&b'\n') || secret.contains(&b'\r') {
        return false;
    }
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(&secret)
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush())
        .is_ok()
}

fn ssh_program() -> OsString {
    if let Some(program) = env::var_os("RUSTSHELL_SSH_PROGRAM") {
        return program;
    }
    let bundled = Path::new(r"C:\Windows\System32\OpenSSH\ssh.exe");
    if bundled.is_file() {
        bundled.as_os_str().to_owned()
    } else {
        OsString::from("ssh")
    }
}

pub(crate) fn ssh_program_path() -> PathBuf {
    PathBuf::from(ssh_program())
}

fn destination(credential: &SshCredential) -> String {
    let host = &credential.host;
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    format!("{}@{host}", credential.username)
}

fn shared_ssh_args(context: &RemoteContext, tty: bool) -> io::Result<Vec<String>> {
    let store_path = &context.store_path;
    if let Some(parent) = store_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let known_hosts = known_hosts_path(store_path)
        .to_string_lossy()
        .replace('\\', "/");
    let mut args = vec![
        "-F".to_owned(),
        "NUL".to_owned(),
        "-o".to_owned(),
        "StrictHostKeyChecking=accept-new".to_owned(),
        "-o".to_owned(),
        format!("UserKnownHostsFile=\"{known_hosts}\""),
        "-o".to_owned(),
        "GlobalKnownHostsFile=NUL".to_owned(),
        "-o".to_owned(),
        "ConnectTimeout=8".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        "-o".to_owned(),
        "ServerAliveCountMax=2".to_owned(),
        "-o".to_owned(),
        "LogLevel=ERROR".to_owned(),
    ];
    if tty {
        args.push("-tt".to_owned());
    }
    args.push("-p".to_owned());
    args.push(context.credential.port.to_string());
    if let Some(key_path) = &context.credential.key_path {
        args.extend([
            "-i".to_owned(),
            key_path.clone(),
            "-o".to_owned(),
            "IdentitiesOnly=yes".to_owned(),
            "-o".to_owned(),
            "PubkeyAuthentication=yes".to_owned(),
            "-o".to_owned(),
            "PasswordAuthentication=no".to_owned(),
            "-o".to_owned(),
            "KbdInteractiveAuthentication=no".to_owned(),
        ]);
    } else {
        args.extend([
            "-o".to_owned(),
            "PreferredAuthentications=password,keyboard-interactive".to_owned(),
            "-o".to_owned(),
            "PubkeyAuthentication=no".to_owned(),
            "-o".to_owned(),
            "NumberOfPasswordPrompts=1".to_owned(),
        ]);
    }
    Ok(args)
}

pub(crate) fn terminal_args(context: &RemoteContext) -> io::Result<Vec<String>> {
    let mut args = shared_ssh_args(context, true)?;
    args.push(destination(&context.credential));
    Ok(args)
}

pub(crate) fn askpass_environment(context: &RemoteContext) -> io::Result<Vec<(String, String)>> {
    let executable = env::current_exe()?;
    Ok(vec![
        (
            "SSH_ASKPASS".to_owned(),
            executable.to_string_lossy().into_owned(),
        ),
        ("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned()),
        ("DISPLAY".to_owned(), "rustshell:0".to_owned()),
        (ASKPASS_ENV.to_owned(), "1".to_owned()),
        (
            STORE_ENV.to_owned(),
            context.store_path.to_string_lossy().into_owned(),
        ),
        (CREDENTIAL_ENV.to_owned(), context.credential.id.to_string()),
    ])
}

/// Run a fixed remote command over the same authenticated, non-interactive
/// SSH transport as the file browser. Readers are drained concurrently so
/// neither output pipe can block the child; a stalled command is terminated.
pub(crate) fn run_remote_command(
    context: &RemoteContext,
    remote_command: &str,
    timeout: Duration,
    max_output: usize,
) -> io::Result<std::process::Output> {
    let mut args = shared_ssh_args(context, false)?;
    args.push(destination(&context.credential));
    args.push(remote_command.to_owned());
    let mut command = Command::new(ssh_program());
    command.args(args).envs(askpass_environment(context)?);
    capture_command(command, timeout, max_output)
}

/// Capture a local command with a hard deadline and bounded stdout/stderr.
/// Callers supply executable and arguments separately; no shell is involved.
pub(crate) fn capture_command(
    mut command: Command,
    timeout: Duration,
    max_output: usize,
) -> io::Result<std::process::Output> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("无法捕获命令输出"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("无法捕获命令错误输出"))?;
    let stdout_reader = thread::Builder::new()
        .name("rustshell-command-stdout".to_owned())
        .spawn(move || read_bounded(stdout, max_output))?;
    let stderr_reader = match thread::Builder::new()
        .name("rustshell-command-stderr".to_owned())
        .spawn(move || read_bounded(stderr, max_output))
    {
        Ok(reader) => reader,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            return Err(error);
        }
    };
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "命令执行超时"));
                }
                thread::sleep(
                    Duration::from_millis(10).min(deadline.saturating_duration_since(now)),
                );
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(error);
            }
        }
    };
    let join = |reader: thread::JoinHandle<io::Result<Vec<u8>>>| {
        reader
            .join()
            .map_err(|_| io::Error::other("读取命令输出时线程异常退出"))?
    };
    Ok(std::process::Output {
        status,
        stdout: join(stdout_reader)?,
        stderr: join(stderr_reader)?,
    })
}

fn read_bounded(mut reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok(bytes);
        }
        if bytes.len().saturating_add(count) > limit {
            return Err(io::Error::other("命令输出超过大小上限"));
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

pub(crate) struct RemoteListing {
    pub(crate) root: String,
    pub(crate) entries: Vec<RawEntry>,
}

pub(crate) fn remote_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn join_remote(parent: &str, name: &str) -> String {
    if parent == "/" {
        format!("/{name}")
    } else {
        format!("{}/{name}", parent.trim_end_matches('/'))
    }
}

/// List the login home directory when `directory` is absent, otherwise list
/// exactly the supplied POSIX path.
pub(crate) fn list_directory(
    context: &RemoteContext,
    directory: Option<&str>,
) -> io::Result<RemoteListing> {
    let args = {
        let mut args = shared_ssh_args(context, false)?;
        args.extend([
            "-s".to_owned(),
            destination(&context.credential),
            "sftp".to_owned(),
        ]);
        args
    };
    let mut command = Command::new(ssh_program());
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command.envs(askpass_environment(context)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn()?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("SSH 输入管道不可用"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("SSH 输出管道不可用"))?;
    let mut client = SftpClient::new(child, stdin, stdout);
    client.initialize()?;
    let root = match directory {
        Some(path) if !path.is_empty() => path.to_owned(),
        _ => client.realpath(".")?,
    };
    let handle = client.open_dir(&root)?;
    let mut entries = Vec::new();
    let mut batches = 0usize;
    while let Some(batch) = client.read_dir(&handle, &root)? {
        batches += 1;
        if batches > MAX_READDIR_BATCHES
            || entries.len().saturating_add(batch.len()) > MAX_REMOTE_ENTRIES
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "远程目录条目过多",
            ));
        }
        entries.extend(batch);
    }
    let _ = client.close(&handle);
    entries.sort_by(|left, right| {
        let rank = |entry: &RawEntry| match entry.kind {
            EntryKind::Directory => 0,
            EntryKind::File => 1,
            EntryKind::Other => 2,
        };
        rank(left)
            .cmp(&rank(right))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(RemoteListing { root, entries })
}

struct SftpClient {
    child: Child,
    stdin: ChildStdin,
    receiver: Receiver<io::Result<Vec<u8>>>,
    next_id: u32,
}

impl Drop for SftpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl SftpClient {
    fn new(child: Child, stdin: ChildStdin, stdout: std::process::ChildStdout) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("rustshell-sftp-reader".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut length = [0u8; 4];
                    if let Err(error) = reader.read_exact(&mut length) {
                        let error = if error.kind() == io::ErrorKind::UnexpectedEof {
                            io::Error::new(
                                io::ErrorKind::ConnectionAborted,
                                "SSH 连接已关闭，或服务器未开启 SFTP",
                            )
                        } else {
                            error
                        };
                        let _ = sender.send(Err(error));
                        break;
                    }
                    let length = u32::from_be_bytes(length) as usize;
                    if length == 0 || length > MAX_PACKET {
                        let _ = sender.send(Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "SFTP 响应长度无效",
                        )));
                        break;
                    }
                    let mut packet = vec![0u8; length];
                    if let Err(error) = reader.read_exact(&mut packet) {
                        let _ = sender.send(Err(error));
                        break;
                    }
                    if sender.send(Ok(packet)).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self {
            child,
            stdin,
            receiver,
            next_id: 1,
        }
    }

    fn send(&mut self, payload: &[u8]) -> io::Result<()> {
        let length = u32::try_from(payload.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "SFTP 请求过长"))?;
        self.stdin.write_all(&length.to_be_bytes())?;
        self.stdin.write_all(payload)?;
        self.stdin.flush()
    }

    fn receive(&mut self) -> io::Result<Vec<u8>> {
        match self.receiver.recv_timeout(RESPONSE_TIMEOUT) {
            Ok(packet) => packet,
            Err(RecvTimeoutError::Timeout) => {
                Err(io::Error::new(io::ErrorKind::TimedOut, "读取远程目录超时"))
            }
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "SSH 会话已中断",
            )),
        }
    }

    fn initialize(&mut self) -> io::Result<()> {
        let mut init = Vec::with_capacity(5);
        init.push(FXP_INIT);
        init.extend_from_slice(&3u32.to_be_bytes());
        self.send(&init)?;
        let packet = self.receive()?;
        let mut cursor = Cursor::new(&packet);
        let kind = cursor.u8()?;
        let version = cursor.u32()?;
        if kind != FXP_VERSION || version < 3 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "服务器返回了不兼容的 SFTP 版本",
            ));
        }
        Ok(())
    }

    fn start_request(&mut self, kind: u8) -> io::Result<(u32, Vec<u8>)> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let mut payload = Vec::with_capacity(32);
        payload.push(kind);
        payload.extend_from_slice(&id.to_be_bytes());
        Ok((id, payload))
    }

    fn response(&mut self, expected_id: u32) -> io::Result<(u8, Vec<u8>)> {
        let packet = self.receive()?;
        if packet.len() < 5 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 响应不完整",
            ));
        }
        let kind = packet[0];
        let id = u32::from_be_bytes([packet[1], packet[2], packet[3], packet[4]]);
        if id != expected_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 响应序号不匹配",
            ));
        }
        let mut cursor = Cursor::new(&packet[5..]);
        if kind == FXP_STATUS {
            let code = cursor.u32()?;
            if code == FX_OK {
                return Ok((kind, Vec::new()));
            }
            let message = cursor.string().ok().unwrap_or_default();
            return Err(status_error(code, &String::from_utf8_lossy(&message)));
        }
        Ok((kind, packet[5..].to_vec()))
    }

    fn realpath(&mut self, path: &str) -> io::Result<String> {
        let (id, mut payload) = self.start_request(FXP_REALPATH)?;
        put_string(&mut payload, path.as_bytes());
        self.send(&payload)?;
        let (kind, body) = self.response(id)?;
        if kind != FXP_NAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 未返回主目录",
            ));
        }
        let mut cursor = Cursor::new(&body);
        let count = cursor.u32()?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 主目录为空",
            ));
        }
        let name = cursor.string()?;
        let _longname = cursor.string()?;
        let _attributes = cursor.attributes()?;
        Ok(String::from_utf8_lossy(&name).into_owned())
    }

    fn open_dir(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let (id, mut payload) = self.start_request(FXP_OPENDIR)?;
        put_string(&mut payload, path.as_bytes());
        self.send(&payload)?;
        let (kind, body) = self.response(id)?;
        if kind != FXP_HANDLE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 未返回目录句柄",
            ));
        }
        let mut cursor = Cursor::new(&body);
        cursor.string()
    }

    fn close(&mut self, handle: &[u8]) -> io::Result<()> {
        let (id, mut payload) = self.start_request(FXP_CLOSE)?;
        put_string(&mut payload, handle);
        self.send(&payload)?;
        self.response(id)?;
        Ok(())
    }

    fn read_dir(&mut self, handle: &[u8], parent: &str) -> io::Result<Option<Vec<RawEntry>>> {
        let (id, mut payload) = self.start_request(FXP_READDIR)?;
        put_string(&mut payload, handle);
        self.send(&payload)?;
        let packet = self.receive()?;
        if packet.len() < 5 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 目录响应不完整",
            ));
        }
        let kind = packet[0];
        let response_id = u32::from_be_bytes([packet[1], packet[2], packet[3], packet[4]]);
        if response_id != id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 目录响应序号不匹配",
            ));
        }
        let mut cursor = Cursor::new(&packet[5..]);
        if kind == FXP_STATUS {
            let code = cursor.u32()?;
            if code == FX_EOF {
                return Ok(None);
            }
            let message = cursor.string().ok().unwrap_or_default();
            return Err(status_error(code, &String::from_utf8_lossy(&message)));
        }
        if kind != FXP_NAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SFTP 返回了意外的目录数据",
            ));
        }
        let count = cursor.u32()? as usize;
        let mut entries = Vec::with_capacity(count.min(256));
        for _ in 0..count {
            let name = cursor.string()?;
            let _longname = cursor.string()?;
            let permissions = cursor.attributes()?;
            let name = String::from_utf8_lossy(&name).into_owned();
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let file_type = permissions.map(|mode| mode & 0o170000);
            let kind = match file_type {
                Some(0o040000) => EntryKind::Directory,
                Some(0o100000) => EntryKind::File,
                _ => EntryKind::Other,
            };
            entries.push(RawEntry {
                path: PathBuf::from(join_remote(parent, &name)),
                name,
                kind,
            });
        }
        Ok(Some(entries))
    }
}

fn put_string(payload: &mut Vec<u8>, bytes: &[u8]) {
    payload.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    payload.extend_from_slice(bytes);
}

fn status_error(code: u32, message: &str) -> io::Error {
    let (kind, fallback) = match code {
        FX_NO_SUCH_FILE => (io::ErrorKind::NotFound, "远程目录不存在"),
        FX_PERMISSION_DENIED => (io::ErrorKind::PermissionDenied, "没有读取远程目录的权限"),
        _ => (io::ErrorKind::Other, "远程目录读取失败"),
    };
    if message.is_empty() {
        io::Error::new(kind, fallback)
    } else {
        io::Error::new(kind, format!("{fallback}（{message}）"))
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, length: usize) -> io::Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "SFTP 数据被截断"))?;
        let slice = &self.bytes[self.position..end];
        self.position = end;
        Ok(slice)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().expect("four byte slice"),
        ))
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().expect("eight byte slice"),
        ))
    }

    fn string(&mut self) -> io::Result<Vec<u8>> {
        let length = self.u32()? as usize;
        Ok(self.take(length)?.to_vec())
    }

    fn attributes(&mut self) -> io::Result<Option<u32>> {
        let flags = self.u32()?;
        if flags & ATTR_SIZE != 0 {
            let _ = self.u64()?;
        }
        if flags & ATTR_UIDGID != 0 {
            let _ = self.u32()?;
            let _ = self.u32()?;
        }
        let permissions = if flags & ATTR_PERMISSIONS != 0 {
            Some(self.u32()?)
        } else {
            None
        };
        if flags & ATTR_ACMODTIME != 0 {
            let _ = self.u32()?;
            let _ = self.u32()?;
        }
        if flags & ATTR_EXTENDED != 0 {
            let count = self.u32()?;
            if count > 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "SFTP 扩展属性数量无效",
                ));
            }
            for _ in 0..count {
                let _ = self.string()?;
                let _ = self.string()?;
            }
        }
        Ok(permissions)
    }
}

#[cfg(windows)]
fn protect_secret(plain: &[u8]) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    let length = u32::try_from(plain.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "凭据内容过长"))?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: length,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input borrows `plain` for the duration of the call; Windows
    // allocates output with LocalAlloc and returns an owned, sized buffer.
    let result = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success output.pbData points to output.cbData initialized bytes.
    let protected =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData as *mut core::ffi::c_void);
    }
    Ok(protected)
}

#[cfg(windows)]
fn unprotect_secret(protected: &[u8]) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let length = u32::try_from(protected.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "凭据密文过长"))?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: length,
        pbData: protected.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input is initialized for this call; output is owned by Windows.
    let result = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success output.pbData points to output.cbData initialized bytes.
    let plain =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData as *mut core::ffi::c_void);
    }
    Ok(plain)
}

#[cfg(not(windows))]
fn protect_secret(_plain: &[u8]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SSH 凭据需要 Windows DPAPI",
    ))
}

#[cfg(not(windows))]
fn unprotect_secret(_protected: &[u8]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SSH 凭据需要 Windows DPAPI",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_rejects_bad_input() {
        assert_eq!(encode_hex(&[0, 1, 15, 16, 255]), "00010f10ff");
        assert_eq!(decode_hex("00010f10ff").unwrap(), vec![0, 1, 15, 16, 255]);
        assert!(decode_hex("0").is_none());
        assert!(decode_hex("zz").is_none());
    }

    #[test]
    fn remote_join_preserves_unicode_and_root() {
        assert_eq!(join_remote("/", "项目 空间"), "/项目 空间");
        assert_eq!(
            join_remote("/home/fixture/", "README.md"),
            "/home/fixture/README.md"
        );
    }

    #[test]
    fn cursor_rejects_truncated_lengths_and_extended_attrs() {
        let mut short = Cursor::new(&[0, 0, 0, 8, 1]);
        assert!(short.string().is_err());
        let flags = ATTR_EXTENDED.to_be_bytes();
        let mut extended = Cursor::new(&flags);
        assert!(extended.attributes().is_err());
    }

    #[test]
    fn dpapi_roundtrip_does_not_store_plaintext() {
        let plain = b"correct-horse-battery-staple";
        let protected = protect_secret(plain).unwrap();
        assert_ne!(protected, plain);
        assert_eq!(unprotect_secret(&protected).unwrap(), plain);
    }

    #[test]
    fn credential_validation_rejects_incomplete_or_ambiguous_endpoints() {
        let missing_key = "definitely-not-a-saved-private-key";
        for (host, port, username) in [
            ("", "22", "alice"),
            ("-oProxyCommand=x", "22", "alice"),
            ("host name", "22", "alice"),
            ("alice@host", "22", "alice"),
            ("host", "0", "alice"),
            ("host", "65536", "alice"),
            ("host", "ssh", "alice"),
            ("host", "22", ""),
            ("host", "22", "-alice"),
            ("host", "22", "alice@host"),
        ] {
            assert!(
                make_credential(1, "bad", host, port, username, "", "secret").is_err(),
                "accepted host={host:?} port={port:?} username={username:?}"
            );
        }
        assert!(make_credential(1, "bad", "host", "22", "alice", "", "").is_err());
        assert!(make_credential(1, "bad", "host", "22", "alice", "", "one\ntwo").is_err());
        assert!(make_credential(1, "bad", "host", "22", "alice", missing_key, "secret").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn saved_credentials_replace_atomically_and_decrypt_only_for_login() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ssh-credentials.json");
        let key_path = folder.path().join("fixture key");
        fs::write(&key_path, "test key placeholder").unwrap();
        let key_path = key_path.to_string_lossy().into_owned();
        let password = "saved-password-value";
        let passphrase = "saved-key-passphrase-value";
        let first = make_credential(1, "", "example.test", "2202", "alice", "", password).unwrap();
        assert_eq!(first.name, "alice@example.test");
        assert_eq!(first.auth_label(), "密码");
        save_credentials(&path, std::slice::from_ref(&first)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(password));
        assert_eq!(load_credentials(&path).unwrap(), vec![first.clone()]);

        let second = make_credential(
            2,
            "Key host",
            "example.test",
            "2222",
            "alice",
            &key_path,
            passphrase,
        )
        .unwrap();
        assert_eq!(second.auth_label(), "密钥");
        save_credentials(&path, &[first, second.clone()]).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(password));
        assert!(!text.contains(passphrase));
        let loaded = load_credentials(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[1], second);
        assert_eq!(
            unprotect_secret(&decode_hex(&loaded[1].secret_hex).unwrap()).unwrap(),
            passphrase.as_bytes()
        );
        assert_eq!(
            loaded[1]
                .key_path
                .as_deref()
                .and_then(|path| Path::new(path).file_name())
                .and_then(|name| name.to_str()),
            Some("fixture key")
        );
    }

    #[test]
    fn cursor_reads_standard_attributes_then_rejects_truncated_extension() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(
            &(ATTR_SIZE | ATTR_UIDGID | ATTR_PERMISSIONS | ATTR_ACMODTIME | ATTR_EXTENDED)
                .to_be_bytes(),
        );
        bytes.extend_from_slice(&123u64.to_be_bytes());
        bytes.extend_from_slice(&7u32.to_be_bytes());
        bytes.extend_from_slice(&8u32.to_be_bytes());
        bytes.extend_from_slice(&(0o100644u32).to_be_bytes());
        bytes.extend_from_slice(&1u32.to_be_bytes());
        bytes.extend_from_slice(&2u32.to_be_bytes());
        bytes.extend_from_slice(&1u32.to_be_bytes());
        put_string(&mut bytes, b"extension");
        put_string(&mut bytes, b"value");
        let mut cursor = Cursor::new(&bytes);
        assert_eq!(cursor.attributes().unwrap(), Some(0o100644));

        bytes.truncate(bytes.len() - 1);
        let mut truncated = Cursor::new(&bytes);
        assert!(truncated.attributes().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn bounded_command_capture_reads_both_pipes_and_rejects_errors() {
        let mut command = Command::new("cmd.exe");
        command.args(["/C", "echo stdout-value & echo stderr-value 1>&2"]);
        let output = capture_command(command, Duration::from_secs(5), 4096).unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "stdout-value"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            "stderr-value"
        );

        let mut command = Command::new("cmd.exe");
        command.args(["/C", "echo 1234567890"]);
        assert!(capture_command(command, Duration::from_secs(5), 4).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn bounded_command_capture_terminates_a_stalled_process() {
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep -Seconds 15",
        ]);
        let started = Instant::now();
        let error = capture_command(command, Duration::from_millis(350), 4096).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(8));
    }
}
