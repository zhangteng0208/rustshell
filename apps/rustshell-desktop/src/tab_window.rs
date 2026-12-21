//! A bounded view of the tab strip. The window keeps the active tab visible
//! while preserving as much of the existing strip position as capacity allows.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabWindow {
    pub start: usize,
    pub end: usize,
    pub count: usize,
    pub capacity: usize,
}

impl TabWindow {
    pub fn has_previous(&self) -> bool {
        self.start > 0
    }

    pub fn has_next(&self) -> bool {
        self.end < self.count
    }

    /// Map a visible strip slot to the actual tab position. Blank space after
    /// the last visible tab is not a hit.
    pub fn model_index(&self, slot: usize) -> Option<usize> {
        let index = self.start.checked_add(slot)?;
        (index < self.end).then_some(index)
    }
}

/// Clamp a requested start and pan only enough to include `active`. Capacity is
/// in whole tabs; callers derive it from the physical strip width. At least one
/// slot is retained so narrow windows still expose the active tab and controls.
pub fn tab_window(
    count: usize,
    active: usize,
    requested_start: usize,
    capacity: usize,
) -> TabWindow {
    let capacity = capacity.max(1);
    if count == 0 {
        return TabWindow {
            start: 0,
            end: 0,
            count,
            capacity,
        };
    }
    let active = active.min(count - 1);
    let max_start = count.saturating_sub(capacity);
    let mut start = requested_start.min(max_start);
    if active < start {
        start = active;
    } else if active >= start.saturating_add(capacity) {
        start = active + 1 - capacity;
    }
    start = start.min(max_start);
    TabWindow {
        start,
        end: start.saturating_add(capacity).min(count),
        count,
        capacity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_strip_uses_only_available_slots() {
        let window = tab_window(3, 1, 0, 5);
        assert_eq!(
            window,
            TabWindow {
                start: 0,
                end: 3,
                count: 3,
                capacity: 5,
            }
        );
        assert!(!window.has_previous());
        assert!(!window.has_next());
        assert_eq!(window.model_index(2), Some(2));
        assert_eq!(window.model_index(3), None);
        assert_eq!(window.model_index(usize::MAX), None);
    }

    #[test]
    fn appended_active_tabs_pan_right_by_one_slot() {
        let six = tab_window(6, 5, 0, 5);
        assert_eq!((six.start, six.end), (1, 6));
        assert!(six.has_previous());
        assert!(!six.has_next());
        let seven = tab_window(7, 6, six.start, 5);
        assert_eq!((seven.start, seven.end), (2, 7));
        let eight = tab_window(8, 7, seven.start, 5);
        assert_eq!((eight.start, eight.end), (3, 8));
    }

    #[test]
    fn active_inside_window_keeps_existing_position() {
        let window = tab_window(10, 4, 2, 5);
        assert_eq!((window.start, window.end), (2, 7));
        assert!(window.has_previous());
        assert!(window.has_next());
        assert_eq!(window.model_index(0), Some(2));
        assert_eq!(window.model_index(4), Some(6));
        assert_eq!(window.model_index(5), None);
    }

    #[test]
    fn moving_to_either_side_pans_minimally_and_clamps_request() {
        let before = tab_window(10, 2, 4, 4);
        assert_eq!((before.start, before.end), (2, 6));
        let after = tab_window(10, 8, 1, 4);
        assert_eq!((after.start, after.end), (5, 9));
        assert!(after.has_next());
        let right_edge = tab_window(10, 9, 7, 4);
        assert_eq!((right_edge.start, right_edge.end), (6, 10));
        let huge_request = tab_window(10, 0, usize::MAX, 4);
        assert_eq!((huge_request.start, huge_request.end), (0, 4));
    }

    #[test]
    fn empty_shrinking_and_single_slot_windows_stay_bounded() {
        let empty = tab_window(0, 99, 99, 0);
        assert_eq!((empty.start, empty.end, empty.capacity), (0, 0, 1));
        assert!(!empty.has_previous());
        assert!(!empty.has_next());
        assert_eq!(empty.model_index(0), None);
        let shrunk = tab_window(4, 2, 3, 3);
        assert_eq!((shrunk.start, shrunk.end), (1, 4));
        assert!(shrunk.has_previous());
        assert!(!shrunk.has_next());
        let single = tab_window(6, 4, 0, 1);
        assert_eq!((single.start, single.end), (4, 5));
        assert!(single.has_previous());
        assert!(single.has_next());
        assert_eq!(single.model_index(0), Some(4));
        assert_eq!(single.model_index(1), None);
    }
}
