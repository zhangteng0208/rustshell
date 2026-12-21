//! Opt-in, CPU-side latency telemetry for the desktop event loop.
//!
//! This measures the portion RustShell can observe directly:
//! input dispatched to the PTY -> first PTY output consumed by the UI ->
//! a frame submitted to the swapchain. It is not a photon-to-photon or
//! scanout measurement.

use std::collections::VecDeque;
use std::fmt;
use std::time::Instant;

const MAX_PENDING_INPUTS: usize = 1024;

#[derive(Clone, Copy, Debug)]
struct OutputMark {
    first_at: Instant,
    input_at: Option<Instant>,
}

/// One presented frame record. Optional fields are present only when the
/// frame could be associated with PTY output and/or a dispatched input.
#[derive(Debug, PartialEq, Eq)]
pub struct FrameReport {
    frame: u64,
    at_us: u128,
    render_us: u128,
    output_to_submit_us: Option<u128>,
    input_to_output_us: Option<u128>,
    input_to_submit_us: Option<u128>,
}

impl fmt::Display for FrameReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[rustshell:lat] frame={} at_us={} render_us={}",
            self.frame, self.at_us, self.render_us
        )?;
        if let Some(value) = self.output_to_submit_us {
            write!(f, " out_submit_us={value}")?;
        }
        if let Some(value) = self.input_to_output_us {
            write!(f, " input_out_us={value}")?;
        }
        if let Some(value) = self.input_to_submit_us {
            write!(f, " input_submit_us={value}")?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct LatencyTrace {
    origin: Instant,
    frame: u64,
    pending_inputs: VecDeque<Instant>,
    pending_output: Option<OutputMark>,
}

impl LatencyTrace {
    pub fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    fn starting_at(origin: Instant) -> Self {
        Self {
            origin,
            frame: 0,
            pending_inputs: VecDeque::new(),
            pending_output: None,
        }
    }

    /// Records bytes dispatched to the PTY as a direct result of user input.
    /// Terminal replies (for example cursor-position reports) bypass this.
    pub fn on_user_input(&mut self, at: Instant) {
        if self.pending_inputs.len() == MAX_PENDING_INPUTS {
            self.pending_inputs.pop_front();
        }
        self.pending_inputs.push_back(at);
    }

    /// Associates the first output chunk since the previous presented frame
    /// with the oldest unacknowledged input. More output chunks before that
    /// frame belong to the same burst and are coalesced into it.
    pub fn on_output(&mut self, at: Instant) {
        if self.pending_output.is_none() {
            self.pending_output = Some(OutputMark {
                first_at: at,
                input_at: self.pending_inputs.pop_front(),
            });
        }
    }

    /// Call only after `Renderer::render` has submitted and queued a present.
    pub fn on_frame_presented(&mut self, started: Instant, finished: Instant) -> FrameReport {
        self.frame += 1;
        let render_us = finished.saturating_duration_since(started).as_micros();
        let at_us = finished.saturating_duration_since(self.origin).as_micros();
        let mut output_to_submit_us = None;
        let mut input_to_output_us = None;
        let mut input_to_submit_us = None;

        if let Some(output) = self.pending_output.take() {
            output_to_submit_us = Some(
                finished
                    .saturating_duration_since(output.first_at)
                    .as_micros(),
            );
            if let Some(input_at) = output.input_at {
                input_to_output_us = Some(
                    output
                        .first_at
                        .saturating_duration_since(input_at)
                        .as_micros(),
                );
                input_to_submit_us = Some(finished.saturating_duration_since(input_at).as_micros());
            }
        }
        // Anything dispatched before this present has already had its chance
        // to produce the output shown in this frame. Keeping unmatched marks
        // would let an older keystroke be paired with a later, unrelated
        // redraw (notably during startup text or after an un-echoed reply).
        self.pending_inputs.clear();

        FrameReport {
            frame: self.frame,
            at_us,
            render_us,
            output_to_submit_us,
            input_to_output_us,
            input_to_submit_us,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn reports_input_output_and_submit_breakdown() {
        let origin = Instant::now();
        let mut trace = LatencyTrace::starting_at(origin);
        trace.on_user_input(origin + ms(10));
        trace.on_output(origin + ms(20));
        let report = trace.on_frame_presented(origin + ms(21), origin + ms(25));
        assert_eq!(
            report,
            FrameReport {
                frame: 1,
                at_us: 25_000,
                render_us: 4_000,
                output_to_submit_us: Some(5_000),
                input_to_output_us: Some(10_000),
                input_to_submit_us: Some(15_000),
            }
        );
    }

    #[test]
    fn coalesces_output_burst_until_the_next_presented_frame() {
        let origin = Instant::now();
        let mut trace = LatencyTrace::starting_at(origin);
        trace.on_output(origin + ms(20));
        trace.on_output(origin + ms(24));
        trace.on_output(origin + ms(28));
        let report = trace.on_frame_presented(origin + ms(29), origin + ms(30));
        assert_eq!(report.output_to_submit_us, Some(10_000));
        assert_eq!(report.input_to_submit_us, None);
        assert_eq!(report.frame, 1);
    }

    #[test]
    fn frame_without_output_still_reports_render_duration() {
        let origin = Instant::now();
        let mut trace = LatencyTrace::starting_at(origin);
        let report = trace.on_frame_presented(origin + ms(40), origin + ms(42));
        assert_eq!(report.frame, 1);
        assert_eq!(report.render_us, 2_000);
        assert_eq!(report.output_to_submit_us, None);
        assert!(report
            .to_string()
            .starts_with("[rustshell:lat] frame=1 at_us=42000 render_us=2000"));
    }

    #[test]
    fn unmatched_input_does_not_leak_into_a_later_frame() {
        let origin = Instant::now();
        let mut trace = LatencyTrace::starting_at(origin);
        trace.on_user_input(origin + ms(10));
        // A frame with no output still retires input marks from before it.
        let _ = trace.on_frame_presented(origin + ms(11), origin + ms(12));

        trace.on_user_input(origin + ms(20));
        trace.on_output(origin + ms(21));
        let report = trace.on_frame_presented(origin + ms(22), origin + ms(23));
        assert_eq!(report.input_to_output_us, Some(1_000));
        assert_eq!(report.input_to_submit_us, Some(3_000));
    }
}
