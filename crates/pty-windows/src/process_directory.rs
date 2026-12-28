//! Read-only lookup of the working directory a console process maintains in
//! its process parameters. Console programs update this block when they call
//! SetCurrentDirectory / chdir, so it tracks the live shell without injecting
//! input or scraping terminal output.

use std::ffi::{c_void, OsString};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HANDLE, NTSTATUS};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::{
    IsWow64Process, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        process: HANDLE,
        process_information_class: u32,
        process_information: *mut c_void,
        process_information_length: u32,
        return_length: *mut u32,
    ) -> NTSTATUS;
}

const PROCESS_BASIC_INFORMATION_CLASS: u32 = 0;
const MAX_DIRECTORY_UNITS: usize = 32 * 1024;

#[repr(C)]
struct BasicProcessInformation {
    exit_status: NTSTATUS,
    peb_base_address: *mut c_void,
    affinity_mask: usize,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
}

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn last_error(context: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::new(
        error.kind(),
        format!("{context}: {}", error.raw_os_error().unwrap_or(0)),
    )
}

unsafe fn read_memory<T: Copy>(process: HANDLE, address: usize) -> io::Result<T> {
    if address == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "working directory address is null",
        ));
    }
    let mut value: T = unsafe { zeroed() };
    let mut read = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            process,
            address as *const c_void,
            (&mut value as *mut T).cast::<c_void>(),
            size_of::<T>(),
            &mut read,
        )
    };
    if ok == 0 {
        return Err(last_error("ReadProcessMemory"));
    }
    if read != size_of::<T>() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short process memory read",
        ));
    }
    Ok(value)
}

/// Returns the current working directory of a live Windows console process.
///
/// The target may be a native x64 process or a 32-bit WOW64 process. Only
/// read/query access is requested; the target is never modified or suspended.
pub fn process_current_directory(pid: u32) -> io::Result<PathBuf> {
    if pid == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "process id is zero",
        ));
    }
    let process =
        ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) });
    if process.0.is_null() {
        return Err(last_error("OpenProcess"));
    }

    let mut is_wow64: BOOL = 0;
    if unsafe { IsWow64Process(process.0, &mut is_wow64) } == 0 {
        return Err(last_error("IsWow64Process"));
    }

    let mut basic: BasicProcessInformation = unsafe { zeroed() };
    let mut returned = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            process.0,
            PROCESS_BASIC_INFORMATION_CLASS,
            (&mut basic as *mut BasicProcessInformation).cast::<c_void>(),
            size_of::<BasicProcessInformation>() as u32,
            &mut returned,
        )
    };
    if status < 0 {
        return Err(io::Error::other(format!(
            "NtQueryInformationProcess failed: NTSTATUS {status:#010x}"
        )));
    }
    let peb = basic.peb_base_address as usize;
    if peb == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "process PEB address is null",
        ));
    }

    // Offsets are in the stable, public-symbol portion of PEB /
    // RTL_USER_PROCESS_PARAMETERS. UNICODE_STRING is length (u16), capacity
    // (u16), then the buffer pointer (pointer-sized, naturally aligned).
    // A WOW64 process maintains its live parameters in a separate 32-bit PEB;
    // the native PEB returned above can keep the startup directory. Ask for
    // the 32-bit PEB explicitly when needed, then use that architecture's
    // RTL_USER_PROCESS_PARAMETERS layout.
    let (target_is_64_bit, params) = if size_of::<usize>() == 8 && is_wow64 != 0 {
        let mut peb32 = 0usize;
        let mut returned32 = 0u32;
        let status = unsafe {
            NtQueryInformationProcess(
                process.0,
                26, // ProcessWow64Information
                (&mut peb32 as *mut usize).cast::<c_void>(),
                size_of::<usize>() as u32,
                &mut returned32,
            )
        };
        if status < 0 || peb32 == 0 {
            return Err(io::Error::other(format!(
                "ProcessWow64Information failed: NTSTATUS {status:#010x}"
            )));
        }
        let params = (unsafe { read_memory::<u32>(process.0, peb32 + 0x10)? }) as usize;
        (false, params)
    } else if size_of::<usize>() == 8 {
        let params = (unsafe { read_memory::<u64>(process.0, peb + 0x20)? }) as usize;
        (true, params)
    } else {
        let params = (unsafe { read_memory::<u32>(process.0, peb + 0x10)? }) as usize;
        (false, params)
    };
    if params == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "process parameters address is null",
        ));
    }

    let (header_offset, pointer_offset) = if target_is_64_bit {
        (0x38usize, 0x40usize)
    } else {
        (0x24usize, 0x28usize)
    };
    let header = unsafe { read_memory::<[u16; 4]>(process.0, params + header_offset)? };
    let byte_len = header[0] as usize;
    let capacity = header[1] as usize;
    if byte_len == 0
        || !byte_len.is_multiple_of(2)
        || byte_len > capacity
        || byte_len > MAX_DIRECTORY_UNITS * 2
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid working directory UTF-16 length",
        ));
    }
    let buffer = if target_is_64_bit {
        (unsafe { read_memory::<u64>(process.0, params + pointer_offset)? }) as usize
    } else {
        (unsafe { read_memory::<u32>(process.0, params + pointer_offset)? }) as usize
    };
    if buffer == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "working directory buffer is null",
        ));
    }
    let mut units = vec![0u16; byte_len / 2];
    let mut read = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            process.0,
            buffer as *const c_void,
            units.as_mut_ptr().cast::<c_void>(),
            byte_len,
            &mut read,
        )
    };
    if ok == 0 {
        return Err(last_error("ReadProcessMemory working directory"));
    }
    if read != byte_len {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short working directory read",
        ));
    }
    let path = PathBuf::from(OsString::from_wide(&units));
    if path.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "working directory is empty",
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[test]
    fn reads_current_process_directory() {
        let expected = std::env::current_dir().expect("current dir");
        let actual = process_current_directory(std::process::id()).expect("native PEB read");
        assert_eq!(actual, expected);
    }

    #[test]
    fn tracks_chdir_in_a_child_shell() {
        let dir = std::env::temp_dir().join(format!("rustshell-cwd-test-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create test dir");

        let mut shells = Vec::new();
        let comspec = std::env::var_os("COMSPEC").expect("COMSPEC");
        shells.push((PathBuf::from(comspec), "native cmd"));
        #[cfg(target_pointer_width = "64")]
        {
            let wow64 = PathBuf::from(r"C:\Windows\SysWOW64\cmd.exe");
            if wow64.is_file() {
                shells.push((wow64, "32-bit cmd"));
            }
        }

        for (program, label) in shells {
            let mut child = Command::new(&program)
                .args(["/Q", "/K"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .unwrap_or_else(|error| panic!("spawn {label}: {error}"));
            writeln!(
                child.stdin.as_mut().expect("child stdin"),
                "cd /D \"{}\"",
                dir.display()
            )
            .expect("send cd to child");
            let expected = dir.canonicalize().expect("canonical test dir");
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut actual = process_current_directory(child.id());
            let mut matched = false;
            while Instant::now() < deadline {
                if let Ok(path) = process_current_directory(child.id()) {
                    actual = Ok(path.clone());
                    if path.canonicalize().ok().as_ref() == Some(&expected) {
                        matched = true;
                        break;
                    }
                }
                if child.try_wait().expect("poll child").is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            let _ = child.kill();
            let _ = child.wait();
            assert!(matched, "live working directory for {label}: {actual:?}");
        }
        let _ = fs::remove_dir(&dir);
    }
}
