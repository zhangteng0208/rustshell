//! Cursor blink timing kept independent of the window and GPU.
//!
//! The timer only exists while blinking is enabled and eligible. The default
//! configuration keeps it stopped, preserving the at-rest zero-present gate.

use std::time::{Duration, Instant};

/// Half-period used for a visible/hidden cursor cycle (530 ms per phase).
pub const CURSOR_BLINK_INTERVAL: Duration = Duration::from_millis(530);

#[derive(Debug)]
pub struct CursorBlink {
    visible: bool,
    deadline: Option<Instant>,
}

impl Default for CursorBlink {
    fn default() -> Self {
        Self {
            visible: true,
            deadline: None,
        }
    }
}

impl CursorBlink {
    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Begin blinking in the visible phase. Calling this while already running
    /// restarts the phase rather than stacking or advancing a second timer.
    pub fn start(&mut self, now: Instant) {
        self.visible = true;
        self.deadline = Some(now + CURSOR_BLINK_INTERVAL);
    }

    /// Stop and restore a visible cursor so focus loss or a modal never leaves
    /// a stale half-frame behind.
    pub fn stop(&mut self) {
        self.visible = true;
        self.deadline = None;
    }

    /// A delivered key, paste or terminal output restarts the visible phase.
    /// This has no effect on a stopped timer (for example, in the background).
    pub fn wake(&mut self, now: Instant) -> bool {
        if self.deadline.is_some() {
            let restored = !self.visible;
            self.start(now);
            return restored;
        }
        false
    }

    /// Toggle once when the current deadline is due. Returns the new visible
    /// state only on an actual toggle. A late wake skips missed phases instead
    /// of replaying a burst of invisible frames.
    pub fn advance(&mut self, now: Instant) -> Option<bool> {
        if now < self.deadline? {
            return None;
        }
        self.visible = !self.visible;
        self.deadline = Some(now + CURSOR_BLINK_INTERVAL);
        Some(self.visible)
    }
}

#[cfg(test)]
mod tests {
    use super::{CursorBlink, CURSOR_BLINK_INTERVAL};
    use std::time::{Duration, Instant};

    #[test]
    fn wake_only_runs_while_started_and_toggles_at_each_deadline() {
        let start = Instant::now();
        let mut blink = CursorBlink::default();
        assert!(blink.visible());
        assert_eq!(blink.deadline(), None);
        assert!(!blink.wake(start));
        assert_eq!(blink.deadline(), None);

        blink.start(start);
        assert!(blink.visible());
        let first = blink.deadline().unwrap();
        assert_eq!(first, start + CURSOR_BLINK_INTERVAL);
        assert_eq!(blink.advance(first), Some(false));
        assert!(!blink.visible());
        assert_eq!(blink.deadline(), Some(first + CURSOR_BLINK_INTERVAL));
        assert_eq!(blink.advance(first + Duration::from_millis(1)), None);
        assert_eq!(blink.advance(first + CURSOR_BLINK_INTERVAL), Some(true));
        assert!(blink.visible());
    }

    #[test]
    fn activity_shows_cursor_again_and_defers_the_next_hide() {
        let start = Instant::now();
        let mut blink = CursorBlink::default();
        blink.start(start);
        let first = blink.deadline().unwrap();
        assert_eq!(blink.advance(first), Some(false));
        let activity = first + Duration::from_millis(120);
        assert!(blink.wake(activity));
        let further_output = activity + Duration::from_millis(10);
        assert!(!blink.wake(further_output));
        assert!(blink.visible());
        assert_eq!(
            blink.deadline(),
            Some(further_output + CURSOR_BLINK_INTERVAL)
        );
        assert_eq!(blink.advance(first + Duration::from_millis(150)), None);
        assert_eq!(blink.advance(activity + CURSOR_BLINK_INTERVAL), None);
        assert_eq!(
            blink.advance(further_output + CURSOR_BLINK_INTERVAL),
            Some(false)
        );
    }

    #[test]
    fn stop_restores_visibility_and_a_late_poll_does_not_burst() {
        let start = Instant::now();
        let mut blink = CursorBlink::default();
        blink.start(start);
        blink.advance(start + CURSOR_BLINK_INTERVAL);
        assert!(!blink.visible());
        blink.stop();
        assert!(blink.visible());
        assert_eq!(blink.deadline(), None);
        assert_eq!(blink.advance(start + CURSOR_BLINK_INTERVAL * 4), None);

        blink.start(start);
        let late = start + Duration::from_secs(10);
        assert_eq!(blink.advance(late), Some(false));
        assert_eq!(blink.deadline(), Some(late + CURSOR_BLINK_INTERVAL));
        assert_eq!(blink.advance(late + Duration::from_millis(20)), None);
    }
}
