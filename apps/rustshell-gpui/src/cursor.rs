//! Blink cadence for the terminal caret. Painting stays in `main.rs`; this
//! clock is dependency-free and deterministic to test at its phase boundaries.

use std::time::{Duration, Instant};

pub const CURSOR_BLINK_ON: Duration = Duration::from_millis(600);
pub const CURSOR_BLINK_OFF: Duration = Duration::from_millis(400);

/// Enabled carets are solid for 600 ms and rested for 400 ms after the last
/// terminal input or output. A window that loses focus shows a steady caret so
/// the user can find it again. An enabled non-blinking caret is always solid.
pub fn cursor_visible(
    blink_enabled: bool,
    terminal_visible: bool,
    window_active: bool,
    since_activity: Duration,
) -> bool {
    if !terminal_visible {
        return false;
    }
    if !blink_enabled || !window_active {
        return true;
    }
    since_activity.as_nanos() % (CURSOR_BLINK_ON + CURSOR_BLINK_OFF).as_nanos()
        < CURSOR_BLINK_ON.as_nanos()
}

#[derive(Debug, Clone)]
pub struct CursorBlinkState {
    last_activity: Instant,
    visible: bool,
}

impl Default for CursorBlinkState {
    fn default() -> Self {
        Self {
            last_activity: Instant::now(),
            visible: true,
        }
    }
}

impl CursorBlinkState {
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Called by the low-frequency caret timer. Returns true only when the
    /// painted state changed, so GPUI never redraws twice per phase.
    pub fn refresh(
        &mut self,
        blink_enabled: bool,
        terminal_visible: bool,
        window_active: bool,
    ) -> bool {
        let next = cursor_visible(
            blink_enabled,
            terminal_visible,
            window_active,
            self.last_activity.elapsed(),
        );
        let changed = next != self.visible;
        self.visible = next;
        changed
    }

    /// Keyboard input, PTY output, a restored window, or a settings change
    /// restarts the solid phase. Returns true if an off caret became visible.
    pub fn wake(&mut self) -> bool {
        self.last_activity = Instant::now();
        let changed = !self.visible;
        self.visible = true;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blink_has_stable_on_and_off_phases_for_an_active_terminal() {
        assert!(cursor_visible(true, true, true, Duration::ZERO));
        assert!(cursor_visible(true, true, true, Duration::from_millis(599)));
        assert!(!cursor_visible(
            true,
            true,
            true,
            Duration::from_millis(600)
        ));
        assert!(!cursor_visible(
            true,
            true,
            true,
            Duration::from_millis(999)
        ));
        assert!(cursor_visible(
            true,
            true,
            true,
            Duration::from_millis(1000)
        ));
        assert!(!cursor_visible(
            true,
            true,
            true,
            Duration::from_millis(7600)
        ));
    }

    #[test]
    fn disabled_blink_inactive_window_and_modal_have_explicit_visibility() {
        for elapsed in [0, 600, 1000, 7600] {
            assert!(cursor_visible(
                false,
                true,
                true,
                Duration::from_millis(elapsed)
            ));
            assert!(cursor_visible(
                true,
                true,
                false,
                Duration::from_millis(elapsed)
            ));
            assert!(!cursor_visible(
                true,
                false,
                true,
                Duration::from_millis(elapsed)
            ));
        }
    }

    #[test]
    fn activity_wakes_a_rested_caret_and_refresh_reports_only_changes() {
        let mut state = CursorBlinkState::default();
        assert!(state.visible());
        assert!(!state.refresh(true, true, true));
        state.visible = false;
        assert!(state.wake());
        assert!(state.visible());
        assert!(!state.wake());
        state.visible = false;
        assert!(state.refresh(true, true, false));
        assert!(state.visible());
        assert!(!state.refresh(false, true, true));
        assert!(!state.refresh(false, true, true));
        state.visible = true;
        assert!(state.refresh(false, false, true));
        assert!(!state.visible());
    }
}
