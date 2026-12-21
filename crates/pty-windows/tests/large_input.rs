use std::time::{Duration, Instant};

use rustshell_pty_windows::{PtyConfig, PtyEvent, PtySession};

const SIXTEEN_MIB: usize = 16 * 1024 * 1024;
const PATTERN: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_";

fn payload_and_hash(len: usize) -> (Vec<u8>, u64) {
    let mut payload = Vec::with_capacity(len);
    while payload.len() < len {
        let take = (len - payload.len()).min(PATTERN.len());
        payload.extend_from_slice(&PATTERN[..take]);
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in &payload {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (payload, hash)
}

fn collect_until(
    rx: &std::sync::mpsc::Receiver<PtyEvent>,
    deadline: Duration,
    needle: &str,
) -> String {
    let start = Instant::now();
    let mut all = Vec::new();
    loop {
        let remaining = deadline.saturating_sub(start.elapsed());
        assert!(
            !remaining.is_zero(),
            "timed out waiting for {needle:?}; tail={:?}",
            String::from_utf8_lossy(&all[all.len().saturating_sub(600)..])
        );
        match rx.recv_timeout(remaining) {
            Ok(PtyEvent::Output(bytes)) => {
                all.extend_from_slice(&bytes);
                let text = String::from_utf8_lossy(&all);
                if text.contains(needle) {
                    return text.into_owned();
                }
            }
            Ok(PtyEvent::Closed(code)) => {
                panic!(
                    "probe closed early ({code:?}): {:?}",
                    String::from_utf8_lossy(&all)
                );
            }
            Err(error) => panic!(
                "probe channel ended unexpectedly: {error}: {:?}",
                String::from_utf8_lossy(&all)
            ),
        }
    }
}

/// Sends 16 MiB through a real ConPTY without line buffering or echo. This is
/// an ignored stress test because it moves a large backlog and can take tens
/// of seconds on slow console hosts. Run with `--ignored --nocapture`.
#[test]
#[ignore = "16 MiB ConPTY stress; run explicitly for M0 paste evidence"]
fn sixteen_mib_paste_is_nonblocking_and_arrives_intact() {
    let program = std::path::PathBuf::from(env!("CARGO_BIN_EXE_rustshell-pty-probe"));
    let config = PtyConfig {
        program,
        args: vec![SIXTEEN_MIB.to_string()],
        cwd: None,
        env: Vec::new(),
        cols: 120,
        rows: 30,
    };
    let (session, rx) = PtySession::spawn(&config, None).expect("spawn ConPTY probe");
    let _ = collect_until(&rx, Duration::from_secs(15), "PROBE_READY");

    let (payload, hash) = payload_and_hash(SIXTEEN_MIB);
    let started = Instant::now();
    session.write(&payload).expect("queue 16 MiB input");
    let enqueue_time = started.elapsed();
    assert!(
        enqueue_time < Duration::from_millis(250),
        "UI-facing write blocked for {enqueue_time:?}; input must only enter the writer queue"
    );

    let needle = format!("PROBE_OK {SIXTEEN_MIB} {hash:016x}");
    let output = collect_until(&rx, Duration::from_secs(120), &needle);
    assert!(
        output.contains(&needle),
        "payload fingerprint did not match: expected {needle:?}, output {output:?}"
    );
    eprintln!(
        "RUSTSHELL_M0_LARGE_INPUT queued_mib=16 enqueue_ms={:.3} total_ms={:.3} fingerprint=fnv1a:{hash:016x}",
        enqueue_time.as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0
    );
    drop(session);
}
