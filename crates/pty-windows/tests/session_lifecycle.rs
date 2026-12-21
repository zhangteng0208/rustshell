//! End-to-end lifecycle checks against a real, interactive `cmd.exe` hosted by
//! ConPTY. Unlike the in-module unit tests, these live at the public crate
//! boundary and are part of the default test run.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};

const READY: &str = "RUSTSHELL_LIFECYCLE>";

fn cmd() -> PathBuf {
    std::env::var_os("COMSPEC")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
}

fn interactive_cmd() -> PtyConfig {
    PtyConfig {
        program: cmd(),
        args: vec!["/D".into(), "/Q".into(), "/K".into()],
        cwd: None,
        env: vec![("PROMPT".into(), format!("{READY} "))],
        cols: 80,
        rows: 24,
    }
}

fn await_prompt(rx: &Receiver<PtyEvent>, output: &mut Vec<u8>, timeout: Duration) {
    let started = Instant::now();
    while !String::from_utf8_lossy(output).contains(READY) {
        match rx.recv_timeout(timeout.saturating_sub(started.elapsed())) {
            Ok(PtyEvent::Output(bytes)) => output.extend_from_slice(&bytes),
            Ok(PtyEvent::Closed(code)) => panic!(
                "cmd exited before its prompt ({code:?}); output={:?}",
                String::from_utf8_lossy(output)
            ),
            Err(error) => panic!(
                "timed out waiting for cmd prompt: {error}; output={:?}",
                String::from_utf8_lossy(output)
            ),
        }
        assert!(
            started.elapsed() < timeout,
            "timed out waiting for cmd prompt; output={:?}",
            String::from_utf8_lossy(output)
        );
    }
}

fn await_output(
    rx: &Receiver<PtyEvent>,
    output: &mut Vec<u8>,
    timeout: Duration,
    mut ready: impl FnMut(&str) -> bool,
) {
    let started = Instant::now();
    while !ready(&String::from_utf8_lossy(output)) {
        match rx.recv_timeout(timeout.saturating_sub(started.elapsed())) {
            Ok(PtyEvent::Output(bytes)) => output.extend_from_slice(&bytes),
            Ok(PtyEvent::Closed(code)) => panic!(
                "cmd exited before the expected output ({code:?}); output={:?}",
                String::from_utf8_lossy(output)
            ),
            Err(error) => panic!(
                "timed out waiting for shell output: {error}; output={:?}",
                String::from_utf8_lossy(output)
            ),
        }
        assert!(
            started.elapsed() < timeout,
            "timed out waiting for shell output; output={:?}",
            String::from_utf8_lossy(output)
        );
    }
}

fn await_closed(rx: &Receiver<PtyEvent>, timeout: Duration) -> Option<u32> {
    let started = Instant::now();
    loop {
        let remaining = timeout.saturating_sub(started.elapsed());
        assert!(!remaining.is_zero(), "timed out waiting for session Closed");
        match rx.recv_timeout(remaining) {
            Ok(PtyEvent::Output(_)) => {}
            Ok(PtyEvent::Closed(code)) => return code,
            Err(error) => panic!("session closed before a close event: {error}"),
        }
    }
}

#[test]
fn interactive_shell_exit_propagates_its_exit_code_and_closes_stream() {
    let config = interactive_cmd();
    let (session, rx) = PtySession::spawn(&config, None).expect("spawn interactive cmd");
    let mut output = Vec::new();
    await_prompt(&rx, &mut output, Duration::from_secs(15));

    session.write(b"exit 7\r\n").expect("write exit command");
    assert_eq!(
        await_closed(&rx, Duration::from_secs(15)),
        Some(7),
        "the shell's exit code must be delivered through ConPTY"
    );
    drop(session);
}

#[test]
fn interactive_shell_observes_resize_and_still_exits_cleanly() {
    let config = interactive_cmd();
    let (mut session, rx) = PtySession::spawn(&config, None).expect("spawn interactive cmd");
    let mut output = Vec::new();
    await_prompt(&rx, &mut output, Duration::from_secs(15));

    session.resize(107, 33).expect("resize ConPTY to 107x33");
    assert_eq!(session.size(), (107, 33));
    session.write(b"mode con\r\n").expect("write mode command");
    await_output(&rx, &mut output, Duration::from_secs(15), |text| {
        text.contains("107") && text.contains("33")
    });
    let text = String::from_utf8_lossy(&output);
    assert!(text.contains("107"), "new width missing from {text:?}");
    assert!(text.contains("33"), "new height missing from {text:?}");

    session.write(b"exit 0\r\n").expect("write exit command");
    assert_eq!(
        await_closed(&rx, Duration::from_secs(15)),
        Some(0),
        "shell must remain healthy after resize"
    );
    drop(session);
}
