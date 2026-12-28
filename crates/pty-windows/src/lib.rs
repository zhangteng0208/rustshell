//! Windows pseudo-console transport.
//!
//! This crate deliberately owns process lifetime but knows nothing about
//! terminal emulation or rendering. Output is delivered as raw bytes so split
//! UTF-8 sequences and split escape sequences stay lossless.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_void, OsStr, OsString};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

mod process_directory;
pub use process_directory::process_current_directory;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{
    ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON,
};
use windows_sys::Win32::System::Environment::{FreeEnvironmentStringsW, GetEnvironmentStringsW};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

const STILL_ACTIVE: u32 = 259;

/// Largest input backlog accepted by [`PtySession::write`] while the writer
/// thread is still draining earlier data. This keeps a paste flood bounded
/// without blocking the caller (typically the window event loop).
pub const MAX_QUEUED_INPUT_BYTES: usize = 64 * 1024 * 1024;
const INPUT_CHUNK_BYTES: usize = 64 * 1024;

/// Everything needed to start one shell under a Windows pseudo-console.
#[derive(Clone, Debug)]
pub struct PtyConfig {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Environment variables added to (or overriding) the inherited block.
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

impl PtyConfig {
    pub fn new(program: impl Into<PathBuf>, cols: u16, rows: u16) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            cols: cols.max(1),
            rows: rows.max(1),
        }
    }
}

/// Events emitted by the PTY reader thread.
#[derive(Debug)]
pub enum PtyEvent {
    /// Raw ConPTY bytes, safe to feed into an incremental VT parser.
    Output(Vec<u8>),
    /// The output stream ended. Contains the root process exit code if known.
    Closed(Option<u32>),
}

#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("{call} failed with status {code:#x}")]
    Api { call: &'static str, code: u32 },
    #[error("{call} failed: {source}")]
    Io {
        call: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("invalid pseudo-console size {cols}x{rows}")]
    InvalidSize { cols: u16, rows: u16 },
}

fn check_win(call: &'static str, ok: i32) -> Result<(), PtyError> {
    if ok != 0 {
        Ok(())
    } else {
        Err(PtyError::Io {
            call,
            source: io::Error::last_os_error(),
        })
    }
}

fn check_hresult(call: &'static str, hr: i32) -> Result<(), PtyError> {
    if hr >= 0 {
        Ok(())
    } else {
        Err(PtyError::Api {
            call,
            code: hr as u32,
        })
    }
}

/// A Windows handle with deterministic close. Stored as `isize` so a session can
/// move between UI and worker threads without exposing the raw pointer.
struct OwnedHandle(isize);

impl OwnedHandle {
    fn from_raw(handle: HANDLE) -> Option<Self> {
        if handle.is_null() || handle as isize == -1 {
            None
        } else {
            Some(Self(handle as isize))
        }
    }

    fn raw(&self) -> HANDLE {
        self.0 as HANDLE
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != -1 {
            unsafe {
                CloseHandle(self.raw());
            }
            self.0 = 0;
        }
    }
}

unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}

struct PipePair {
    read: OwnedHandle,
    write: OwnedHandle,
}

fn create_pipe(call: &'static str) -> Result<PipePair, PtyError> {
    let mut read: HANDLE = null_mut();
    let mut write: HANDLE = null_mut();
    // A null SECURITY_ATTRIBUTES means both ends are non-inheritable.
    check_win(call, unsafe {
        CreatePipe(&mut read, &mut write, null(), 0)
    })?;
    let read = OwnedHandle::from_raw(read).ok_or_else(|| PtyError::Io {
        call,
        source: io::Error::last_os_error(),
    })?;
    let write = OwnedHandle::from_raw(write).ok_or_else(|| PtyError::Io {
        call,
        source: io::Error::last_os_error(),
    })?;
    Ok(PipePair { read, write })
}

fn wide_null(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

/// Build a sorted, double-NUL-terminated Unicode environment block by merging
/// overrides into the parent environment. Keys are compared case-insensitively,
/// as Windows does. With no overrides we pass NULL to CreateProcessW and let
/// Windows inherit the parent block directly.
fn environment_block(overrides: &[(String, String)]) -> Result<Vec<u16>, PtyError> {
    if overrides.is_empty() {
        return Ok(Vec::new());
    }
    let mut merged: HashMap<String, Vec<u16>> = HashMap::new();
    let mut hidden: Vec<Vec<u16>> = Vec::new();
    let block = unsafe { GetEnvironmentStringsW() };
    if block.is_null() {
        return Err(PtyError::Io {
            call: "GetEnvironmentStringsW",
            source: io::Error::last_os_error(),
        });
    }
    let mut cursor = block;
    unsafe {
        loop {
            let mut len = 0usize;
            while *cursor.add(len) != 0 {
                len += 1;
            }
            if len == 0 {
                break;
            }
            let slice = std::slice::from_raw_parts(cursor, len);
            let text = String::from_utf16_lossy(slice);
            if text.starts_with('=') {
                // Per-drive current-directory variables (`=C:=...`) are real
                // hidden environment entries and must survive the rebuild.
                let mut raw = slice.to_vec();
                raw.push(0);
                hidden.push(raw);
            } else if let Some((key, value)) = text.split_once('=') {
                merged.insert(
                    key.to_uppercase(),
                    format!("{key}={value}")
                        .encode_utf16()
                        .chain(Some(0))
                        .collect(),
                );
            }
            cursor = cursor.add(len + 1);
        }
        FreeEnvironmentStringsW(block);
    }
    for (key, value) in overrides {
        if key.is_empty() || key.contains('=') || key.contains('\0') || value.contains('\0') {
            return Err(PtyError::Io {
                call: "environment variable",
                source: io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid environment entry {key:?}"),
                ),
            });
        }
        merged.insert(
            key.to_uppercase(),
            format!("{key}={value}")
                .encode_utf16()
                .chain(Some(0))
                .collect(),
        );
    }
    let mut sorted: Vec<(String, Vec<u16>)> = merged.into_iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for raw in hidden {
        out.extend_from_slice(&raw);
    }
    for (_, raw) in sorted {
        out.extend_from_slice(&raw);
    }
    // Each entry already ends in NUL; one extra NUL terminates the block.
    out.push(0);
    Ok(out)
}

/// Windows command-line quoting (the algorithm used by CommandLineToArgvW).
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_owned();
    }
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

fn command_line(program: &OsStr, args: &[String]) -> Vec<u16> {
    let mut command = OsString::new();
    command.push(quote_arg(&program.to_string_lossy()));
    for arg in args {
        command.push(" ");
        command.push(quote_arg(arg));
    }
    wide_null(&command)
}

fn read_exit_code(process: HANDLE) -> Option<u32> {
    let mut code = 0u32;
    if unsafe { GetExitCodeProcess(process, &mut code) } != 0 && code != STILL_ACTIVE {
        Some(code)
    } else {
        None
    }
}

fn close_pseudo_console(shared: &PtyShared) {
    let hpcon = shared
        .hpcon
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(hpcon) = hpcon {
        // ClosePseudoConsole is synchronous and may drain pending output. The
        // mutex is intentionally released first so another cleanup caller can
        // observe that closure is already in progress.
        unsafe {
            ClosePseudoConsole(hpcon);
        }
    }
}

fn reader_loop(
    output: OwnedHandle,
    process: isize,
    tx: Sender<PtyEvent>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                output.raw(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            break;
        }
        let mut bytes = Vec::with_capacity(read as usize);
        bytes.extend_from_slice(&buffer[..read as usize]);
        if tx.send(PtyEvent::Output(bytes)).is_err() {
            return;
        }
        if let Some(wake) = &waker {
            wake();
        }
    }
    // The waiter closes the pseudo-console once the root process exits, which
    // unblocks ReadFile with ERROR_BROKEN_PIPE. All queued output has then been
    // delivered on this same thread, so Closed always follows the final chunk.
    let _ = tx.send(PtyEvent::Closed(read_exit_code(process as HANDLE)));
    if let Some(wake) = &waker {
        wake();
    }
}

struct PtyShared {
    hpcon: Mutex<Option<HPCON>>,
}

#[derive(Default)]
struct InputState {
    chunks: VecDeque<Vec<u8>>,
    queued_bytes: usize,
    closed: bool,
    failure: Option<(io::ErrorKind, Option<i32>, String)>,
}

#[derive(Default)]
struct InputQueue {
    state: Mutex<InputState>,
    ready: Condvar,
}

impl InputQueue {
    fn enqueue(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((kind, raw, message)) = &state.failure {
            let mut error = io::Error::new(*kind, message.clone());
            if let Some(raw) = raw {
                error = io::Error::from_raw_os_error(*raw);
            }
            return Err(error);
        }
        if state.closed {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "PTY input is closed",
            ));
        }
        if state.queued_bytes.saturating_add(bytes.len()) > MAX_QUEUED_INPUT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                format!(
                    "PTY input backlog would exceed {} bytes",
                    MAX_QUEUED_INPUT_BYTES
                ),
            ));
        }
        for chunk in bytes.chunks(INPUT_CHUNK_BYTES) {
            state.chunks.push_back(chunk.to_vec());
        }
        state.queued_bytes += bytes.len();
        drop(state);
        self.ready.notify_one();
        Ok(())
    }

    fn next(&self) -> Option<Vec<u8>> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if state.closed {
                return None;
            }
            if let Some(chunk) = state.chunks.pop_front() {
                state.queued_bytes = state.queued_bytes.saturating_sub(chunk.len());
                return Some(chunk);
            }
            state = self.ready.wait(state).unwrap_or_else(|p| p.into_inner());
        }
    }

    fn fail(&self, error: &io::Error) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.failure = Some((error.kind(), error.raw_os_error(), error.to_string()));
    }

    fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        drop(state);
        self.ready.notify_all();
    }
}

struct InputWriter {
    queue: Arc<InputQueue>,
    thread: Option<JoinHandle<()>>,
}

impl InputWriter {
    fn close(&self) {
        self.queue.close();
    }

    fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for InputWriter {
    fn drop(&mut self) {
        self.close();
        self.join();
    }
}

fn write_all_input(handle: HANDLE, bytes: &[u8]) -> io::Result<()> {
    let mut offset = 0usize;
    while offset < bytes.len() {
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                handle,
                bytes[offset..].as_ptr(),
                (bytes.len() - offset) as u32,
                &mut written,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if written == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "ConPTY wrote zero bytes",
            ));
        }
        offset += written as usize;
    }
    Ok(())
}

fn input_writer_loop(input: OwnedHandle, queue: Arc<InputQueue>) {
    while let Some(chunk) = queue.next() {
        if let Err(error) = write_all_input(input.raw(), &chunk) {
            queue.fail(&error);
            return;
        }
    }
}

fn waiter_loop(process: isize, shared: Arc<PtyShared>, waker: Option<Arc<dyn Fn() + Send + Sync>>) {
    unsafe {
        WaitForSingleObject(process as HANDLE, INFINITE);
    }
    // ConPTY keeps its output pipe open after the root shell exits. Closing
    // the pseudo-console lets our reader drain EOF instead of hanging forever.
    close_pseudo_console(&shared);
    if let Some(wake) = &waker {
        wake();
    }
}

/// One live shell attached to a ConPTY.
///
/// Dropping the session closes input, terminates the job object (the root shell
/// plus descendants), closes the pseudo-console, and joins the reader thread.
pub struct PtySession {
    input: Option<InputWriter>,
    shared: Arc<PtyShared>,
    job: Option<OwnedHandle>,
    process: Option<OwnedHandle>,
    reader: Option<JoinHandle<()>>,
    waiter: Option<JoinHandle<()>>,
    pid: u32,
    cols: u16,
    rows: u16,
}

// All mutable state is either guarded or exclusively owned by the session.
unsafe impl Send for PtySession {}
unsafe impl Sync for PtySession {}

impl PtySession {
    /// Starts `config.program` under a new ConPTY.
    ///
    /// `waker` is invoked after output arrives and after the close event, making
    /// it suitable for an event-loop proxy wake-up.
    pub fn spawn(
        config: &PtyConfig,
        waker: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<(Self, Receiver<PtyEvent>), PtyError> {
        if config.cols == 0 || config.rows == 0 {
            return Err(PtyError::InvalidSize {
                cols: config.cols,
                rows: config.rows,
            });
        }
        if !config.program.is_file() {
            return Err(PtyError::Io {
                call: "open shell executable",
                source: io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{} was not found", config.program.display()),
                ),
            });
        }

        // Parent writes to input.write; ConPTY reads input.read.
        let input = create_pipe("CreatePipe(pty input)")?;
        // ConPTY writes to output.write; the reader thread drains output.read.
        let output = create_pipe("CreatePipe(pty output)")?;

        let mut hpcon: HPCON = 0;
        let size = COORD {
            X: config.cols as i16,
            Y: config.rows as i16,
        };
        check_hresult("CreatePseudoConsole", unsafe {
            CreatePseudoConsole(size, input.read.raw(), output.write.raw(), 0, &mut hpcon)
        })?;
        // ConPTY duplicated both handles it needs. Release our copies so that
        // only input.write and output.read remain open in this process.
        drop(input.read);
        drop(output.write);

        let mut shared_on_success: Option<Arc<PtyShared>> = None;
        let result = (|| -> Result<(Self, Receiver<PtyEvent>), PtyError> {
            let mut attr_bytes = {
                let mut bytes = 0usize;
                // First call is expected to fail with ERROR_INSUFFICIENT_BUFFER.
                unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes) };
                if bytes == 0 {
                    return Err(PtyError::Io {
                        call: "InitializeProcThreadAttributeList(size)",
                        source: io::Error::last_os_error(),
                    });
                }
                bytes
            };
            let mut attr_storage = vec![0usize; attr_bytes.div_ceil(size_of::<usize>()).max(1)];
            let attr_ptr = attr_storage.as_mut_ptr() as *mut c_void;
            check_win("InitializeProcThreadAttributeList", unsafe {
                InitializeProcThreadAttributeList(attr_ptr as _, 1, 0, &mut attr_bytes)
            } as i32)?;
            // From here on DeleteProcThreadAttributeList must run on all exits.
            let attr_guard = AttrGuard(attr_ptr);

            // PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE carries the HPCON value
            // itself in lpValue (the HPCON is already a handle). Passing the
            // address of a local HPCON here produces a broken attribute list:
            // CreateProcessW succeeds but the child dies with 0xC0000142.
            let pty_value: HPCON = hpcon;
            check_win("UpdateProcThreadAttribute(PSEUDOCONSOLE)", unsafe {
                UpdateProcThreadAttribute(
                    attr_guard.0 as _,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    pty_value as *const c_void,
                    size_of::<HPCON>(),
                    null_mut(),
                    null(),
                )
            }
                as i32)?;

            let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // The child must not inherit the GUI process's redirected stdio.
            // ConPTY supplies its own console handles through the attribute.
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
            startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
            startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
            startup.lpAttributeList = attr_guard.0 as _;
            let mut process_info: PROCESS_INFORMATION = unsafe { zeroed() };

            let application = wide_null(config.program.as_os_str());
            let mut command = command_line(config.program.as_os_str(), &config.args);
            let cwd = config.cwd.as_deref().map(|p| wide_null(p.as_os_str()));
            let cwd_ptr = cwd.as_ref().map_or(null(), |c| c.as_ptr());
            let environment = if config.env.is_empty() {
                None
            } else {
                Some(environment_block(&config.env)?)
            };
            let environment_ptr = environment
                .as_ref()
                .map_or(null(), |block| block.as_ptr() as *const c_void);
            let flags =
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED;
            check_win("CreateProcessW", unsafe {
                CreateProcessW(
                    application.as_ptr(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    flags,
                    environment_ptr,
                    cwd_ptr,
                    &startup.StartupInfo,
                    &mut process_info,
                )
            } as i32)?;
            let process =
                OwnedHandle::from_raw(process_info.hProcess).ok_or_else(|| PtyError::Io {
                    call: "CreateProcessW(process handle)",
                    source: io::Error::last_os_error(),
                })?;
            let thread =
                OwnedHandle::from_raw(process_info.hThread).ok_or_else(|| PtyError::Io {
                    call: "CreateProcessW(thread handle)",
                    source: io::Error::last_os_error(),
                })?;

            // Put the still-suspended root process into a kill-on-close job
            // before it can execute a single instruction.
            let job = OwnedHandle::from_raw(unsafe { CreateJobObjectW(null(), null()) })
                .ok_or_else(|| PtyError::Io {
                    call: "CreateJobObjectW",
                    source: io::Error::last_os_error(),
                })?;
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            check_win("SetInformationJobObject(KILL_ON_JOB_CLOSE)", unsafe {
                SetInformationJobObject(
                    job.raw(),
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            }
                as i32)?;
            check_win("AssignProcessToJobObject", unsafe {
                AssignProcessToJobObject(job.raw(), process.raw())
            } as i32)?;

            if unsafe { ResumeThread(thread.raw()) } == u32::MAX {
                let source = io::Error::last_os_error();
                unsafe {
                    TerminateProcess(process.raw(), 1);
                }
                return Err(PtyError::Io {
                    call: "ResumeThread",
                    source,
                });
            }
            drop(thread);

            let (tx, rx) = mpsc::channel();
            let output_handle = output.read;
            let process_raw = process.raw() as isize;
            let shared = Arc::new(PtyShared {
                hpcon: Mutex::new(Some(hpcon)),
            });
            shared_on_success = Some(Arc::clone(&shared));
            let reader_tx = tx;
            let reader_waker = waker.clone();
            let reader = thread::Builder::new()
                .name("rustshell-pty-reader".into())
                .spawn(move || reader_loop(output_handle, process_raw, reader_tx, reader_waker))
                .map_err(|source| PtyError::Io {
                    call: "spawn PTY reader thread",
                    source,
                })?;

            // Writes may far outpace the child (for example a multi-megabyte
            // paste). Keep WriteFile on a dedicated thread so callers only
            // append to a bounded queue and the window event loop stays live.
            let input_queue = Arc::new(InputQueue::default());
            let writer_queue = Arc::clone(&input_queue);
            let writer_input = input.write;
            let writer = match thread::Builder::new()
                .name("rustshell-pty-writer".into())
                .spawn(move || input_writer_loop(writer_input, writer_queue))
            {
                Ok(writer) => writer,
                Err(source) => {
                    close_pseudo_console(&shared);
                    let _ = reader.join();
                    return Err(PtyError::Io {
                        call: "spawn PTY writer thread",
                        source,
                    });
                }
            };
            let waiter_shared = Arc::clone(&shared);
            let waiter_process = process.raw() as isize;
            let waiter = match thread::Builder::new()
                .name("rustshell-pty-waiter".into())
                .spawn(move || waiter_loop(waiter_process, waiter_shared, waker))
            {
                Ok(waiter) => waiter,
                Err(source) => {
                    close_pseudo_console(&shared);
                    let _ = reader.join();
                    drop(writer);
                    return Err(PtyError::Io {
                        call: "spawn PTY waiter thread",
                        source,
                    });
                }
            };

            Ok((
                Self {
                    input: Some(InputWriter {
                        queue: input_queue,
                        thread: Some(writer),
                    }),
                    shared,
                    job: Some(job),
                    process: Some(process),
                    reader: Some(reader),
                    waiter: Some(waiter),
                    pid: process_info.dwProcessId,
                    cols: config.cols,
                    rows: config.rows,
                },
                rx,
            ))
        })();

        if result.is_err() {
            // No child was resumed on these paths (or it was explicitly
            // terminated). Close the pseudo-console to release conhost.
            if let Some(shared) = shared_on_success {
                close_pseudo_console(&shared);
            } else {
                unsafe {
                    ClosePseudoConsole(hpcon);
                }
            }
        }
        // On success `input.write` is either moved into the session or dropped
        // with the closure. On error it is dropped here with the closure.
        result
    }

    /// Queues raw input bytes (already encoded for the terminal) for serial
    /// delivery to ConPTY, without line-ending translation.
    ///
    /// Returns as soon as the bytes are copied into the writer queue, not when
    /// the child has consumed them. The queue is bounded by
    /// [`MAX_QUEUED_INPUT_BYTES`]; exceeding it returns
    /// [`io::ErrorKind::WouldBlock`] without accepting any part of the write.
    /// A write to a closed session returns [`io::ErrorKind::NotConnected`].
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.input
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "PTY input is closed"))?
            .queue
            .enqueue(bytes)
    }

    /// Resizes the pseudo-console. Callers should apply the same grid size to
    /// the VT model so cursor coordinates stay consistent.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        if cols == 0 || rows == 0 {
            return Err(PtyError::InvalidSize { cols, rows });
        }
        let hpcon = self
            .shared
            .hpcon
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .copied()
            .ok_or(PtyError::InvalidSize { cols, rows })?;
        check_hresult("ResizePseudoConsole", unsafe {
            ResizePseudoConsole(
                hpcon,
                COORD {
                    X: cols as i16,
                    Y: rows as i16,
                },
            )
        })?;
        self.cols = cols;
        self.rows = rows;
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Reads this shell's live working directory without writing to the PTY.
    pub fn current_directory(&self) -> io::Result<PathBuf> {
        process_current_directory(self.pid)
    }

    pub fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        // Stop accepting input first.
        if let Some(input) = &self.input {
            input.close();
        }
        // Kill the whole shell tree, then release conhost. The reader thread
        // continues draining output while ClosePseudoConsole runs.
        if let Some(job) = self.job.take() {
            unsafe {
                TerminateJobObject(job.raw(), 1);
            }
        }
        close_pseudo_console(&self.shared);
        if let Some(waiter) = self.waiter.take() {
            let _ = waiter.join();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(mut input) = self.input.take() {
            input.join();
        }
        self.process.take();
    }
}

struct AttrGuard(*mut c_void);

impl Drop for AttrGuard {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.0 as _);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn cmd() -> PathBuf {
        std::env::var_os("COMSPEC")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
    }

    fn collect_until(
        rx: &Receiver<PtyEvent>,
        deadline: Duration,
        mut done: impl FnMut(&[u8], bool) -> bool,
    ) -> Vec<u8> {
        let start = Instant::now();
        let mut all = Vec::new();
        loop {
            let remaining = deadline.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                panic!(
                    "timed out waiting for ConPTY output; collected {} bytes: {:?}",
                    all.len(),
                    String::from_utf8_lossy(&all)
                );
            }
            match rx.recv_timeout(remaining) {
                Ok(PtyEvent::Output(bytes)) => {
                    all.extend_from_slice(&bytes);
                    if done(&all, false) {
                        return all;
                    }
                }
                Ok(PtyEvent::Closed(_)) => {
                    done(&all, true);
                    return all;
                }
                Err(err) => panic!("ConPTY channel closed unexpectedly: {err}"),
            }
        }
    }

    #[test]
    fn quoting_matches_windows_rules_for_representative_arguments() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("two words"), "\"two words\"");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_arg(r"C:\a b\"), "\"C:\\a b\\\\\"");
        assert_eq!(quote_arg("x\\\"y"), "\"x\\\\\\\"y\"");
    }

    #[test]
    fn runs_a_real_process_and_streams_its_output() {
        let config = PtyConfig {
            program: cmd(),
            args: vec!["/D".into(), "/C".into(), "echo rustshell-pty-ok".into()],
            cwd: None,
            env: Vec::new(),
            cols: 80,
            rows: 24,
        };
        let (session, rx) = PtySession::spawn(&config, None).expect("spawn ConPTY session");
        let deadline = Duration::from_secs(15);
        let start = Instant::now();
        let mut output = Vec::new();
        let mut closed = false;
        while !closed && start.elapsed() < deadline {
            match rx.recv_timeout(deadline.saturating_sub(start.elapsed())) {
                Ok(PtyEvent::Output(bytes)) => output.extend_from_slice(&bytes),
                Ok(PtyEvent::Closed(code)) => {
                    assert_eq!(code, Some(0), "cmd should exit successfully");
                    closed = true;
                }
                Err(err) => panic!("no close event from ConPTY: {err}"),
            }
        }
        assert!(closed, "session did not close");
        let text = String::from_utf8_lossy(&output);
        assert!(
            text.contains("rustshell-pty-ok"),
            "missing marker in {text:?}"
        );
        drop(session);
    }

    #[test]
    fn child_receives_profile_environment_overrides() {
        let config = PtyConfig {
            program: cmd(),
            args: vec![
                "/D".into(),
                "/C".into(),
                "echo RUSTSHELL_ENV=%RUSTSHELL_TEST_TOKEN%".into(),
            ],
            cwd: None,
            env: vec![(
                "RustShell_Test_Token".into(),
                "inherited-and-overridden-42".into(),
            )],
            ..PtyConfig::new(cmd(), 80, 24)
        };
        let (session, rx) = PtySession::spawn(&config, None).expect("spawn with environment");
        let deadline = Duration::from_secs(15);
        let start = Instant::now();
        let mut output = Vec::new();
        loop {
            match rx.recv_timeout(deadline.saturating_sub(start.elapsed())) {
                Ok(PtyEvent::Output(bytes)) => output.extend_from_slice(&bytes),
                Ok(PtyEvent::Closed(code)) => {
                    assert_eq!(code, Some(0));
                    break;
                }
                Err(err) => panic!("ConPTY closed without delivering environment output: {err}"),
            }
        }
        let text = String::from_utf8_lossy(&output);
        assert!(
            text.contains("RUSTSHELL_ENV=inherited-and-overridden-42"),
            "profile environment was not visible to the child: {text:?}"
        );
        drop(session);
    }

    #[test]
    fn environment_block_overrides_case_insensitively_and_keeps_hidden_entries() {
        let inherited_hidden = unsafe {
            let parent = GetEnvironmentStringsW();
            assert!(!parent.is_null());
            let mut count = 0;
            let mut cursor = parent;
            loop {
                let mut len = 0usize;
                while *cursor.add(len) != 0 {
                    len += 1;
                }
                if len == 0 {
                    break;
                }
                let entry = String::from_utf16_lossy(std::slice::from_raw_parts(cursor, len));
                if entry.starts_with('=') {
                    count += 1;
                }
                cursor = cursor.add(len + 1);
            }
            FreeEnvironmentStringsW(parent);
            count
        };
        let block = environment_block(&[
            ("RustShell_Block_Probe".into(), "visible".into()),
            ("PATH".into(), r"C:\rustshell-test-path".into()),
        ])
        .expect("build environment block");
        assert_eq!(&block[block.len() - 2..], &[0, 0]);
        let entries: Vec<String> = block
            .split(|unit| *unit == 0)
            .filter(|entry| !entry.is_empty())
            .map(String::from_utf16)
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(entries.iter().any(|e| e == "RustShell_Block_Probe=visible"));
        assert!(entries
            .iter()
            .any(|e| e.eq_ignore_ascii_case(r"PATH=C:\rustshell-test-path")));
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.to_ascii_uppercase().starts_with("PATH="))
                .count(),
            1,
            "an override must replace the inherited variable rather than duplicate it"
        );
        assert_eq!(
            entries.iter().filter(|e| e.starts_with('=')).count(),
            inherited_hidden,
            "hidden drive-current variables must survive the rebuild"
        );
        assert!(environment_block(&[("A=B".into(), "x".into())]).is_err());
        assert!(environment_block(&[("OK".into(), "bad\0value".into())]).is_err());
    }

    #[test]
    fn interactive_input_reaches_the_shell() {
        let config = PtyConfig {
            program: cmd(),
            args: vec!["/D".into(), "/Q".into(), "/K".into()],
            cwd: None,
            env: Vec::new(),
            cols: 100,
            rows: 24,
        };
        let (session, rx) = PtySession::spawn(&config, None).expect("spawn interactive cmd");
        // Let conhost/cmd initialize before sending input.
        thread::sleep(Duration::from_millis(250));
        session
            .write(b"echo RUSTSHELLINPUTFOUND\r\n")
            .expect("write input");
        let output = collect_until(&rx, Duration::from_secs(15), |all, _| {
            String::from_utf8_lossy(all)
                .matches("RUSTSHELLINPUTFOUND")
                .count()
                >= 2
        });
        let text = String::from_utf8_lossy(&output);
        assert!(
            text.matches("RUSTSHELLINPUTFOUND").count() >= 2,
            "input was not echoed and executed: {text:?}"
        );
        session.write(b"exit\r\n").expect("write exit");
        // Give the shell time to consume the line before drop.
        thread::sleep(Duration::from_millis(150));
        drop(session);
    }

    #[test]
    fn resize_and_drop_tear_down_a_long_lived_session() {
        let config = PtyConfig {
            program: cmd(),
            args: vec!["/D".into(), "/C".into(), "ping -n 30 127.0.0.1 >nul".into()],
            cwd: None,
            env: Vec::new(),
            cols: 80,
            rows: 24,
        };
        let (mut session, rx) = PtySession::spawn(&config, None).expect("spawn long-lived cmd");
        session.resize(120, 30).expect("resize ConPTY");
        assert_eq!(session.size(), (120, 30));
        let started = Instant::now();
        drop(session);
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "drop blocked too long"
        );
        let mut closed = false;
        while let Ok(event) = rx.try_recv() {
            if let PtyEvent::Closed(_) = event {
                closed = true;
            }
        }
        assert!(
            closed,
            "reader must emit Closed when the session is torn down"
        );
    }

    #[test]
    fn missing_program_and_invalid_dimensions_are_rejected() {
        let config = PtyConfig::new(r"C:\definitely-not-installed\rustshell-nope.exe", 80, 24);
        assert!(matches!(
            PtySession::spawn(&config, None),
            Err(PtyError::Io { .. })
        ));
        let mut valid = PtyConfig::new(cmd(), 1, 1);
        valid.rows = 0;
        assert!(matches!(
            PtySession::spawn(&valid, None),
            Err(PtyError::InvalidSize { .. })
        ));
        valid.rows = 24;
        let (mut session, _rx) = PtySession::spawn(&valid, None).expect("spawn for resize check");
        assert!(matches!(
            session.resize(0, 24),
            Err(PtyError::InvalidSize { .. })
        ));
    }
}
