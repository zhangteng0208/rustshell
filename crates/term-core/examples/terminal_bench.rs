//! Dependency-free terminal core microbenchmarks.
//!
//! Run: cargo run --release -p rustshell-term-core --example terminal_bench
//!
//! Scope: allocation, steady-state VT parsing, snapshot creation and one
//! feed+snapshot frame cycle. It excludes ConPTY, GPU rasterisation,
//! presentation and input latency.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use rustshell_term_core::{Terminal, TerminalTheme};

fn styled_stream(lines: usize, width: usize, unicode: bool) -> Vec<u8> {
    let mut text = String::new();
    for row in 0..lines {
        write!(text, "\x1b[38;5;{}m", 16 + (row % 216)).unwrap();
        for column in 0..width {
            if unicode {
                text.push(match (row + column) % 4 {
                    0 => '终',
                    1 => '端',
                    2 => 'a',
                    _ => '中',
                });
            } else {
                text.push((b'!' + ((row + column) % 90) as u8) as char);
            }
        }
        text.push_str("\x1b[0m\r\n");
    }
    text.into_bytes()
}

fn latency(seconds: f64) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.3} s")
    } else if seconds >= 1e-3 {
        format!("{:.3} ms", seconds * 1e3)
    } else if seconds >= 1e-6 {
        format!("{:.3} us", seconds * 1e6)
    } else {
        format!("{:.1} ns", seconds * 1e9)
    }
}

fn measure<F: FnMut()>(name: &str, bytes: Option<usize>, mut f: F) {
    for _ in 0..5 {
        f();
    }

    // Calibrate to roughly 120 ms per sample, then take the median of five.
    let calibration_start = Instant::now();
    let mut calibration_iters = 0u64;
    while calibration_start.elapsed() < Duration::from_millis(120) || calibration_iters < 3 {
        f();
        black_box(());
        calibration_iters += 1;
    }
    let calibration_elapsed = calibration_start.elapsed().as_secs_f64();
    let per_iter = calibration_elapsed / calibration_iters as f64;
    let iterations = (Duration::from_millis(180).as_secs_f64() / per_iter)
        .ceil()
        .max(1.0) as u64;

    let mut samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..iterations {
            f();
            black_box(());
        }
        samples.push(start.elapsed().as_secs_f64() / iterations as f64);
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let median = samples[samples.len() / 2];

    if let Some(bytes) = bytes {
        let mib_per_second = bytes as f64 / median / (1024.0 * 1024.0);
        println!(
            "{name:<38} {:>12}   {mib_per_second:>8.1} MiB/s",
            latency(median)
        );
    } else {
        println!("{name:<38} {:>12}", latency(median));
    }
}

fn main() {
    println!("RustShell terminal core microbenchmarks (median of 5, release build)");
    println!("Excludes ConPTY, GPU text rendering and display latency.\n");
    println!("{:<38} {:>22}", "case", "result");

    measure("new_terminal_80x24", None, || {
        black_box(Terminal::new(80, 24, 2_000, TerminalTheme::default()));
    });

    // Feed into an already-allocated terminal so steady-state parsing is not
    // mixed with grid allocation. Scrollback is capped at 2,000 rows.
    let ascii_small = styled_stream(45, 80, false);
    let mut ascii_small_terminal = Terminal::new(80, 24, 2_000, TerminalTheme::default());
    measure("feed_ascii_styled_4kish", Some(ascii_small.len()), || {
        ascii_small_terminal.feed(black_box(&ascii_small));
        black_box(ascii_small_terminal.columns());
    });

    let ascii_large = styled_stream(720, 80, false);
    let mut ascii_large_terminal = Terminal::new(80, 24, 2_000, TerminalTheme::default());
    measure("feed_ascii_styled_64k", Some(ascii_large.len()), || {
        ascii_large_terminal.feed(black_box(&ascii_large));
        black_box(ascii_large_terminal.columns());
    });

    let wide = styled_stream(140, 80, true);
    let mut wide_terminal = Terminal::new(80, 24, 2_000, TerminalTheme::default());
    measure("feed_cjk_styled", Some(wide.len()), || {
        wide_terminal.feed(black_box(&wide));
        black_box(wide_terminal.columns());
    });

    let mut styled = Terminal::new(200, 50, 10_000, TerminalTheme::default());
    styled.feed(&styled_stream(60, 199, true));
    measure("snapshot_200x50_styled", None, || {
        black_box(styled.snapshot());
    });

    let frame = styled_stream(24, 80, false);
    let mut live = Terminal::new(200, 50, 10_000, TerminalTheme::default());
    measure("frame_cycle_80x24_ascii", Some(frame.len()), || {
        live.feed(black_box(&frame));
        black_box(live.snapshot());
    });
}
