//! Test probe: switch a ConPTY console input buffer to raw mode, consume an
//! exact number of bytes, and report only a length + FNV-1a fingerprint.
//! Used by the large-input integration test instead of echoing 16 MiB back
//! through the terminal renderer.
//!
//! `bracketed EXPECTED_BYTES [REPORT_PATH]` additionally enables xterm mode
//! 2004, requires the payload to be wrapped in `ESC[200~ ... ESC[201~`, and
//! optionally writes the result to a file. The desktop clipboard smoke uses
//! this mode so the data can only arrive through the real Ctrl+V path.
//!
//! `mouse REPORT_PATH` enables xterm mouse modes 1000/1002/1003/1006 and
//! records the raw VT bytes received from ConPTY until Enter. The desktop
//! mouse smoke drives the real window with physical mouse input and compares
//! this report with the expected SGR click, drag, motion, and wheel events.
//!
//! `resize REPORT_PATH` enables console window input and records every distinct
//! viewport size delivered to the child as the real desktop window is resized.
//! Enter ends the probe and appends a `RESIZE_OK` marker to the report.
//!
//! `scroll REPORT_PATH` prints a numbered history, enables SGR mouse reporting,
//! and records wheel/motion bytes until Enter. The desktop scrollback smoke
//! uses it to verify that Shift+wheel scrolls locally without reaching the app.
//!
//! `keys REPORT_PATH` records raw VT input from a protected console until the
//! `Ctrl+F12` sentinel arrives. The desktop keyboard smoke uses it to verify
//! xterm modifier encodings for cursor, editing, paging, and function keys.
//!
//! `scrollkeys REPORT_PATH` prints a numbered history without enabling mouse
//! reporting, then records raw keyboard input until Enter. It lets the desktop
//! smoke verify local viewport shortcuts do not leak to the child.
//!
//! `focus REPORT_PATH` enables xterm focus reporting (mode 1004) and records
//! raw VT input until Enter. The desktop focus smoke changes the real window
//! focus and compares the reports with focus-out and focus-in transitions.
//!
//! `focus-tabs REPORT_DIRECTORY` is the same probe for independent tabs: each
//! process writes `focus-<pid>.txt` inside the directory so concurrent children
//! cannot overwrite one another's reports.
//!
//! `tab-label REPORT_DIRECTORY` advertises a PID-specific OSC window title and
//! waits for the raw `Ctrl+F12` sentinel. The tab-overflow smoke uses it to
//! identify real background tabs without focusing them and verify that a
//! selected hidden tab becomes active and receives keyboard input.
//!
//! `scrollback REPORT_PATH INITIAL BATCH` prints INITIAL numbered history
//! lines, waits for `m`, prints BATCH more in the same session, and records
//! raw input until Enter. The desktop smoke uses the two batches to verify a
//! live history-limit change retains, trims, and then refills capacity.

use std::io::Write;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::ReadFile;
use windows_sys::Win32::System::Console::{
    GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, ReadConsoleInputW, SetConsoleCP,
    SetConsoleMode, CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT, ENABLE_EXTENDED_FLAGS,
    ENABLE_LINE_INPUT, ENABLE_MOUSE_INPUT, ENABLE_PROCESSED_INPUT, ENABLE_QUICK_EDIT_MODE,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_WINDOW_INPUT, INPUT_RECORD, KEY_EVENT, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE, WINDOW_BUFFER_SIZE_EVENT,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap_or_default();
    let probe_mode = match first.as_str() {
        "mouse" => ProbeMode::Mouse {
            report_path: args.next().unwrap_or_default(),
        },
        "resize" => ProbeMode::Resize {
            report_path: args.next().unwrap_or_default(),
        },
        "scroll" => ProbeMode::Scroll {
            report_path: args.next().unwrap_or_default(),
        },
        "keys" => ProbeMode::Keys {
            report_path: args.next().unwrap_or_default(),
        },
        "scrollkeys" => ProbeMode::ScrollKeys {
            report_path: args.next().unwrap_or_default(),
        },
        "scrollback" => ProbeMode::Scrollback {
            report_path: args.next().unwrap_or_default(),
            initial_lines: args.next().and_then(|value| value.parse().ok()),
            batch_lines: args.next().and_then(|value| value.parse().ok()),
        },
        "focus" => ProbeMode::Focus {
            report_path: args.next().unwrap_or_default(),
        },
        "focus-tabs" => ProbeMode::FocusTabs {
            report_directory: args.next().unwrap_or_default(),
        },
        "tab-label" => ProbeMode::TabLabel {
            report_directory: args.next().unwrap_or_default(),
        },
        "bracketed" => {
            let expected = args.next().and_then(|value| value.parse().ok());
            ProbeMode::Bracketed {
                expected,
                report_path: args.next(),
            }
        }
        _ => ProbeMode::Length(first.parse().ok()),
    };
    match &probe_mode {
        ProbeMode::Length(Some(value)) if *value > 0 => {}
        ProbeMode::Bracketed {
            expected: Some(value),
            ..
        } if *value > 0 => {}
        ProbeMode::Mouse { report_path } if !report_path.is_empty() => {}
        ProbeMode::Resize { report_path } if !report_path.is_empty() => {}
        ProbeMode::Scroll { report_path } if !report_path.is_empty() => {}
        ProbeMode::Keys { report_path } if !report_path.is_empty() => {}
        ProbeMode::ScrollKeys { report_path } if !report_path.is_empty() => {}
        ProbeMode::Scrollback {
            report_path,
            initial_lines: Some(initial),
            batch_lines: Some(batch),
        } if !report_path.is_empty()
            && *initial > 0
            && *initial <= 20_000
            && *batch > 0
            && *batch <= 20_000 => {}
        ProbeMode::Focus { report_path } if !report_path.is_empty() => {}
        ProbeMode::FocusTabs { report_directory } if !report_directory.is_empty() => {}
        ProbeMode::TabLabel { report_directory } if !report_directory.is_empty() => {}
        _ => usage(),
    }
    let (bracketed, expected, report_path) = match &probe_mode {
        ProbeMode::Length(Some(value)) => (false, *value, None),
        ProbeMode::Bracketed {
            expected: Some(value),
            report_path,
        } => (true, *value, report_path.as_deref()),
        ProbeMode::Mouse { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::Resize { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::Scroll { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::Keys { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::ScrollKeys { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::Scrollback { report_path, .. } => (false, 0, Some(report_path.as_str())),
        ProbeMode::Focus { report_path } => (false, 0, Some(report_path.as_str())),
        ProbeMode::FocusTabs { .. } => (false, 0, None),
        ProbeMode::TabLabel { .. } => (false, 0, None),
        _ => unreachable!("validated above"),
    };
    let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if input.is_null() || input as isize == -1 {
        eprintln!("GetStdHandle(STD_INPUT_HANDLE) failed");
        std::process::exit(2);
    }
    let mut mode = 0u32;
    if unsafe { GetConsoleMode(input, &mut mode) } == 0 {
        eprintln!("GetConsoleMode failed: {}", std::io::Error::last_os_error());
        std::process::exit(2);
    }
    let resize_mode = matches!(&probe_mode, ProbeMode::Resize { .. });
    let raw = if resize_mode {
        // ReadConsoleInputW delivers WINDOW_BUFFER_SIZE_EVENT records instead
        // of VT bytes. Turning off VT input and enabling window input lets the
        // probe observe the same ConPTY resize that an interactive console sees.
        (mode
            & !(ENABLE_LINE_INPUT
                | ENABLE_ECHO_INPUT
                | ENABLE_PROCESSED_INPUT
                | ENABLE_MOUSE_INPUT
                | ENABLE_QUICK_EDIT_MODE
                | ENABLE_VIRTUAL_TERMINAL_INPUT))
            | ENABLE_EXTENDED_FLAGS
            | ENABLE_WINDOW_INPUT
    } else {
        (mode
            & !(ENABLE_LINE_INPUT
                | ENABLE_ECHO_INPUT
                | ENABLE_PROCESSED_INPUT
                | ENABLE_WINDOW_INPUT
                | ENABLE_MOUSE_INPUT
                | ENABLE_QUICK_EDIT_MODE))
            | ENABLE_EXTENDED_FLAGS
            | ENABLE_VIRTUAL_TERMINAL_INPUT
    };
    if unsafe { SetConsoleMode(input, raw) } == 0 {
        eprintln!("SetConsoleMode failed: {}", std::io::Error::last_os_error());
        std::process::exit(2);
    }
    // ConPTY's input side converts pasted text to this console's input code
    // page. Use UTF-8 so the probe can compare the exact clipboard bytes
    // (including non-ASCII text) instead of the machine's ANSI code page.
    if unsafe { SetConsoleCP(65001) } == 0 {
        eprintln!(
            "SetConsoleCP(65001) failed: {}",
            std::io::Error::last_os_error()
        );
        std::process::exit(2);
    }
    // Let the terminal host/tool report readiness only after raw mode is live.
    if first == "mouse" {
        let path = report_path.expect("mouse report path was validated");
        print!(
            "\x1b[2J\x1b[H\
             RUSTSHELL MOUSE PROBE: click, drag, wheel, then press Enter\r\n\
             \x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006hMOUSE_READY\r\n"
        );
        let _ = std::io::stdout().flush();
        // Let the host consume and apply the DECSET sequences before the
        // external driver starts emitting real pointer input.
        std::thread::sleep(Duration::from_millis(700));
        let _ = std::fs::write(format!("{path}.ready"), "ready\n");
        read_mouse(input, path, "MOUSE_OK", "MOUSE_BAD");
        return;
    }
    if let ProbeMode::Focus { report_path } = &probe_mode {
        run_focus(input, report_path);
        return;
    }
    if let ProbeMode::FocusTabs { report_directory } = &probe_mode {
        let path = std::path::Path::new(report_directory)
            .join(format!("focus-{}.txt", std::process::id()));
        run_focus(input, &path.to_string_lossy());
        return;
    }
    if let ProbeMode::TabLabel { report_directory } = &probe_mode {
        run_tab_label(input, report_directory);
        return;
    }
    if let ProbeMode::Scroll { report_path } = &probe_mode {
        run_scroll(input, report_path);
        return;
    }
    if let ProbeMode::ScrollKeys { report_path } = &probe_mode {
        run_scrollkeys(input, report_path);
        return;
    }
    if let ProbeMode::Scrollback {
        report_path,
        initial_lines: Some(initial_lines),
        batch_lines: Some(batch_lines),
    } = &probe_mode
    {
        run_scrollback(input, report_path, *initial_lines, *batch_lines);
        return;
    }
    if let ProbeMode::Resize { report_path } = &probe_mode {
        run_resize(input, report_path);
        return;
    }
    if let ProbeMode::Keys { report_path } = &probe_mode {
        run_keys(input, report_path);
        return;
    }
    if bracketed {
        print!("\x1b[?2004hPROBE_READY {expected} bracketed\r\n");
    } else {
        print!("PROBE_READY {expected}\r\n");
    }
    let _ = std::io::stdout().flush();
    if bracketed {
        if let Some(path) = report_path {
            // The external smoke waits for this file before pressing Ctrl+V,
            // so the terminal has definitely seen mode 2004h and raw input is
            // already active even on a cold or temporarily slow launch.
            let _ = std::fs::write(format!("{path}.ready"), "ready\n");
        }
    }

    if bracketed {
        read_bracketed(input, expected, report_path);
        return;
    }

    let mut remaining = expected;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut received = 0usize;
    while remaining > 0 {
        let want = remaining.min(buffer.len());
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                want as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            println!(
                "PROBE_BAD received={received} expected={expected} hash={hash:016x} error={error}"
            );
            let _ = std::io::stdout().flush();
            std::process::exit(3);
        }
        for &byte in &buffer[..read as usize] {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        received += read as usize;
        remaining -= read as usize;
    }
    println!("PROBE_OK {received} {hash:016x}");
    let _ = std::io::stdout().flush();
}

enum ProbeMode {
    Length(Option<usize>),
    Bracketed {
        expected: Option<usize>,
        report_path: Option<String>,
    },
    Mouse {
        report_path: String,
    },
    Resize {
        report_path: String,
    },
    Scroll {
        report_path: String,
    },
    Keys {
        report_path: String,
    },
    ScrollKeys {
        report_path: String,
    },
    Scrollback {
        report_path: String,
        initial_lines: Option<usize>,
        batch_lines: Option<usize>,
    },
    Focus {
        report_path: String,
    },
    FocusTabs {
        report_directory: String,
    },
    TabLabel {
        report_directory: String,
    },
}

fn usage() -> ! {
    eprintln!(
        "usage: rustshell-pty-probe EXPECTED_BYTES\n       rustshell-pty-probe bracketed EXPECTED_BYTES [REPORT_PATH]\n       rustshell-pty-probe mouse REPORT_PATH\n       rustshell-pty-probe resize REPORT_PATH\n       rustshell-pty-probe scroll REPORT_PATH\n       rustshell-pty-probe keys REPORT_PATH\n       rustshell-pty-probe scrollkeys REPORT_PATH\n       rustshell-pty-probe scrollback REPORT_PATH INITIAL BATCH\n       rustshell-pty-probe focus REPORT_PATH\n       rustshell-pty-probe focus-tabs REPORT_DIRECTORY\n       rustshell-pty-probe tab-label REPORT_DIRECTORY"
    );
    std::process::exit(2);
}

fn run_resize(input: HANDLE, report_path: &str) {
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let mut info = std::mem::MaybeUninit::<CONSOLE_SCREEN_BUFFER_INFO>::zeroed();
    let (initial_cols, initial_rows) = if output.is_null()
        || output as isize == -1
        || unsafe { GetConsoleScreenBufferInfo(output, info.as_mut_ptr()) } == 0
    {
        let error = std::io::Error::last_os_error();
        let _ = std::fs::write(
            report_path,
            format!("RESIZE_BAD initial_size error={error}\n"),
        );
        eprintln!("GetConsoleScreenBufferInfo failed: {error}");
        std::process::exit(2);
    } else {
        let info = unsafe { info.assume_init() };
        let cols = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
        let rows = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
        (cols, rows)
    };
    let mut lines = vec![format!("INIT cols={initial_cols} rows={initial_rows}")];
    print!(
        "\x1b[2J\x1b[H\
         RUSTSHELL RESIZE PROBE\r\n\
         waiting for real window resize events\r\n\
         RESIZE_READY initial cols={initial_cols} rows={initial_rows}\r\n"
    );
    let _ = std::io::stdout().flush();
    let _ = std::fs::write(report_path, lines.join("\n") + "\n");
    // Give the host time to parse the DEC private mode sequences and paint the
    // marker before the driver starts changing the window rectangle.
    std::thread::sleep(Duration::from_millis(700));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");

    let (mut cols, mut rows) = (initial_cols, initial_rows);
    let mut recorded = 0usize;
    loop {
        let mut record = std::mem::MaybeUninit::<INPUT_RECORD>::zeroed();
        let mut read = 0u32;
        let ok = unsafe { ReadConsoleInputW(input, record.as_mut_ptr(), 1, &mut read) };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            lines.push(format!("RESIZE_BAD read error={error}"));
            let _ = std::fs::write(report_path, lines.join("\n") + "\n");
            println!("RESIZE_BAD error={error}");
            std::process::exit(3);
        }
        let record = unsafe { record.assume_init() };
        match u32::from(record.EventType) {
            WINDOW_BUFFER_SIZE_EVENT => {
                let size = unsafe { record.Event.WindowBufferSizeEvent.dwSize };
                let (next_cols, next_rows) = (i32::from(size.X), i32::from(size.Y));
                if (next_cols, next_rows) != (cols, rows) {
                    cols = next_cols;
                    rows = next_rows;
                    recorded += 1;
                    lines.push(format!("CHANGE seq={recorded} cols={cols} rows={rows}"));
                    let _ = std::fs::write(report_path, lines.join("\n") + "\n");
                    println!("RESIZED seq={recorded} cols={cols} rows={rows}");
                    let _ = std::io::stdout().flush();
                }
            }
            KEY_EVENT => {
                let key = unsafe { record.Event.KeyEvent };
                if key.bKeyDown != 0 && key.wVirtualKeyCode == 0x0D {
                    break;
                }
            }
            _ => {}
        }
    }
    lines.push(format!(
        "RESIZE_OK changes={recorded} final_cols={cols} final_rows={rows}"
    ));
    let _ = std::fs::write(report_path, lines.join("\n") + "\n");
    println!("RESIZE_OK changes={recorded} final_cols={cols} final_rows={rows}");
    let _ = std::io::stdout().flush();
}

fn run_scroll(input: windows_sys::Win32::Foundation::HANDLE, report_path: &str) {
    print!("\x1b[2J\x1b[H");
    for line in 1..=160 {
        print!("SCROLL_LINE_{line:03} alpha beta gamma delta epsilon zeta eta theta\r\n");
    }
    print!(
        "\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\
         SCROLL_READY lines=160 sgr=1006\r\n"
    );
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");
    read_mouse(input, report_path, "SCROLL_OK", "SCROLL_BAD");
}

fn run_scrollkeys(input: HANDLE, report_path: &str) {
    print!("\x1b[2J\x1b[H");
    for line in 1..=160 {
        print!("SCROLLKEY_LINE_{line:03} alpha beta gamma delta epsilon zeta eta theta\r\n");
    }
    print!("SCROLLKEYS_READY lines=160 raw-input awaiting-q-Enter\r\n");
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");
    read_mouse(input, report_path, "SCROLLKEYS_OK", "SCROLLKEYS_BAD");
}

fn run_scrollback(input: HANDLE, report_path: &str, initial_lines: usize, batch_lines: usize) {
    print!("\x1b[2J\x1b[H");
    for line in 1..=initial_lines {
        print!("HISTORY_{line:05} alpha beta gamma delta epsilon zeta eta theta\r\n");
    }
    print!("SCROLLBACK_READY initial={initial_lines} awaiting-m\r\n");
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");

    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut emitted = false;
    let mut buffer = [0u8; 256];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            report(
                Some(report_path),
                &format!(
                    "SCROLLBACK_BAD error={error} emitted={emitted} hex={}",
                    hex(&bytes)
                ),
            );
            std::process::exit(3);
        }
        for &byte in &buffer[..read as usize] {
            bytes.push(byte);
            if byte == b'm' && !emitted {
                emitted = true;
                for offset in 1..=batch_lines {
                    let line = initial_lines + offset;
                    print!("HISTORY_{line:05} alpha beta gamma delta epsilon zeta eta theta\r\n");
                }
                print!(
                    "SCROLLBACK_BATCH lines={batch_lines} next={} awaiting-Enter\r\n",
                    initial_lines + batch_lines
                );
                let _ = std::io::stdout().flush();
                let _ = std::fs::write(
                    format!("{report_path}.batch"),
                    format!("lines={batch_lines} next={}\n", initial_lines + batch_lines),
                );
            }
            if matches!(byte, b'\r' | b'\n' | 0x03) {
                let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                report(
                    Some(report_path),
                    &format!(
                        "SCROLLBACK_OK bytes={} emitted={emitted} elapsed_ms={elapsed_ms:.3} hex={}",
                        bytes.len(),
                        hex(&bytes)
                    ),
                );
                return;
            }
        }
        if bytes.len() > 1024 {
            report(Some(report_path), "SCROLLBACK_BAD error=report_too_large");
            std::process::exit(3);
        }
    }
}

fn run_focus(input: HANDLE, report_path: &str) {
    print!(
        "\x1b[2J\x1b[H\
         RUSTSHELL FOCUS PROBE: switch window focus, then press Enter\r\n\
         \x1b[?1004hFOCUS_READY\r\n"
    );
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");
    read_mouse(input, report_path, "FOCUS_OK", "FOCUS_BAD");
}

fn run_tab_label(input: HANDLE, report_directory: &str) {
    const SENTINEL: &[u8] = b"\x1b[24;5~"; // Ctrl+F12
    let pid = std::process::id();
    let label = format!("TAB-{pid}");
    let path = std::path::Path::new(report_directory).join(format!("{label}.txt"));
    // OSC 0 lets the real window expose the active process while the report
    // sentinel proves which independent child actually received keyboard input.
    print!(
        "\x1b[2J\x1b[H\x1b]0;{label}\x07\
         RUSTSHELL TAB PROBE\r\n\
         label={label}\r\n\
         Ctrl+F12 ends this probe\r\n\
         TAB_PROBE_READY\r\n"
    );
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{}.ready", path.display()), "ready\n");
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            report(
                Some(&path.to_string_lossy()),
                &format!("TAB_BAD label={label} error={error} hex={}", hex(&bytes)),
            );
            std::process::exit(3);
        }
        bytes.extend_from_slice(&buffer[..read as usize]);
        if bytes.len() > 1024 {
            report(
                Some(&path.to_string_lossy()),
                &format!("TAB_BAD label={label} error=report_too_large"),
            );
            std::process::exit(3);
        }
        if let Some(end) = bytes
            .windows(SENTINEL.len())
            .position(|window| window == SENTINEL)
        {
            bytes.truncate(end + SENTINEL.len());
            break;
        }
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    report(
        Some(&path.to_string_lossy()),
        &format!(
            "TAB_OK label={label} bytes={} elapsed_ms={elapsed_ms:.3} hex={}",
            bytes.len(),
            hex(&bytes)
        ),
    );
}

fn run_keys(input: HANDLE, report_path: &str) {
    const SENTINEL: &[u8] = b"\x1b[24;5~"; // Ctrl+F12
    print!(
        "\x1b[2J\x1b[H\
         RUSTSHELL KEY PROTOCOL PROBE: raw VT input, Ctrl+F12 ends\r\n\
         KEYS_READY\r\n"
    );
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(900));
    let _ = std::fs::write(format!("{report_path}.ready"), "ready\n");
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            report(
                Some(report_path),
                &format!("KEYS_BAD error={error} hex={}", hex(&bytes)),
            );
            std::process::exit(3);
        }
        bytes.extend_from_slice(&buffer[..read as usize]);
        if bytes.len() > 64 * 1024 {
            report(Some(report_path), "KEYS_BAD error=report_too_large");
            std::process::exit(3);
        }
        if let Some(end) = bytes
            .windows(SENTINEL.len())
            .position(|window| window == SENTINEL)
        {
            bytes.truncate(end + SENTINEL.len());
            break;
        }
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    report(
        Some(report_path),
        &format!(
            "KEYS_OK bytes={} elapsed_ms={elapsed_ms:.3} hex={}",
            bytes.len(),
            hex(&bytes)
        ),
    );
}

fn read_mouse(
    input: windows_sys::Win32::Foundation::HANDLE,
    report_path: &str,
    success_label: &str,
    failure_label: &str,
) {
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            let _ = std::fs::write(
                report_path,
                format!("{failure_label} error={error} hex={}\n", hex(&bytes)),
            );
            std::process::exit(3);
        }
        let chunk = &buffer[..read as usize];
        if let Some(end) = chunk
            .iter()
            .position(|byte| matches!(*byte, b'\r' | b'\n' | 0x03))
        {
            bytes.extend_from_slice(&chunk[..end]);
            break;
        }
        bytes.extend_from_slice(chunk);
        if bytes.len() > 64 * 1024 {
            let _ = std::fs::write(
                report_path,
                format!("{failure_label} error=report_too_large\n"),
            );
            std::process::exit(3);
        }
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let message = format!(
        "{success_label} bytes={} elapsed_ms={elapsed_ms:.3} hex={}\n",
        bytes.len(),
        hex(&bytes)
    );
    report(Some(report_path), message.trim_end());
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn report(path: Option<&str>, message: &str) {
    println!("{message}");
    let _ = std::io::stdout().flush();
    if let Some(path) = path {
        let _ = std::fs::write(path, format!("{message}\n"));
    }
}

fn read_bracketed(
    input: windows_sys::Win32::Foundation::HANDLE,
    expected: usize,
    report_path: Option<&str>,
) {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    let mut started: Option<Instant> = None;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut prefix = 0usize;
    let mut payload = 0usize;
    let mut suffix = 0usize;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                input,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            let error = std::io::Error::last_os_error();
            report(
                report_path,
                &format!(
                    "PROBE_BAD phase={} received={payload} expected={expected} hash={hash:016x} error={error}",
                    if prefix < START.len() {
                        "prefix"
                    } else if payload < expected {
                        "payload"
                    } else {
                        "suffix"
                    }
                ),
            );
            std::process::exit(3);
        }
        // Measure only actual payload reception; the external harness may wait
        // for a synchronization margin after our ready marker before Ctrl+V.
        let started = *started.get_or_insert_with(Instant::now);
        for &byte in &buffer[..read as usize] {
            if prefix < START.len() {
                if byte == START[prefix] {
                    prefix += 1;
                    if prefix == START.len() {
                        // The start marker is not part of the payload hash.
                        continue;
                    }
                } else {
                    report(
                        report_path,
                        &format!(
                            "PROBE_BAD prefix expected_start_byte={:02x} got={byte:02x} matched={prefix}",
                            START[prefix]
                        ),
                    );
                    std::process::exit(3);
                }
                continue;
            }
            if payload < expected {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                payload += 1;
                continue;
            }
            if suffix < END.len() {
                if byte == END[suffix] {
                    suffix += 1;
                } else if suffix == 1 && byte == b'[' {
                    // A literal ESC followed by '[' inside the payload arrives
                    // here only if EXPECTED_BYTES was one byte too small.
                    report(
                        report_path,
                        &format!(
                            "PROBE_BAD suffix_mismatch expected_end_byte={:02x} got={byte:02x}",
                            END[suffix]
                        ),
                    );
                    std::process::exit(3);
                } else if suffix == 0 && byte == 0x1b {
                    suffix = 1;
                } else {
                    report(
                        report_path,
                        &format!(
                            "PROBE_BAD suffix_mismatch expected_end_byte={:02x} got={byte:02x}",
                            END[suffix]
                        ),
                    );
                    std::process::exit(3);
                }
                if suffix == END.len() {
                    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
                    report(
                        report_path,
                        &format!(
                            "PROBE_OK_BRACKETED {payload} {hash:016x} elapsed_ms={elapsed:.3}"
                        ),
                    );
                    return;
                }
            }
        }
    }
}
