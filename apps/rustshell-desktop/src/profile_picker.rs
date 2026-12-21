//! Keyboard state for choosing the shell profile of a new tab.
//!
//! The picker only holds a snapshot of validated profiles. Creating a tab and
//! restoring IME/focus state stay with `App`, which keeps this model testable
//! without a window or a running shell.

use rustshell_settings::Profile;

/// The list scrolls past this many entries while keeping the selected profile
/// visible, so large user-defined profile sets still fit on a terminal grid.
pub const PROFILE_PICKER_VISIBLE_ROWS: usize = 8;

#[derive(Debug, Default)]
pub struct ProfilePicker {
    open: bool,
    entries: Vec<Profile>,
    selected: usize,
}

impl ProfilePicker {
    /// Open on the current tab's profile when possible, otherwise the first
    /// entry. An empty profile list leaves the picker closed.
    pub fn open(&mut self, profiles: &[Profile], preferred_id: Option<&str>) -> bool {
        self.close();
        if profiles.is_empty() {
            return false;
        }
        self.selected = preferred_id
            .and_then(|id| profiles.iter().position(|profile| profile.id == id))
            .unwrap_or(0);
        self.entries = profiles.to_vec();
        self.open = true;
        true
    }

    pub fn close(&mut self) {
        self.open = false;
        self.entries.clear();
        self.selected = 0;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn entries(&self) -> &[Profile] {
        &self.entries
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_profile(&self) -> Option<&Profile> {
        self.open.then(|| self.entries.get(self.selected)).flatten()
    }

    /// Move through the list with wrap-around. Returns whether the selection
    /// changed; a closed or empty picker ignores navigation.
    pub fn move_selection(&mut self, delta: i32) -> bool {
        if !self.open || self.entries.is_empty() || delta == 0 {
            return false;
        }
        let count = self.entries.len() as i32;
        let next = (self.selected as i32 + delta).rem_euclid(count) as usize;
        let changed = next != self.selected;
        self.selected = next;
        changed
    }

    pub fn select_first(&mut self) -> bool {
        self.select_index(0)
    }

    pub fn select_last(&mut self) -> bool {
        self.select_index(self.entries.len().saturating_sub(1))
    }

    fn select_index(&mut self, index: usize) -> bool {
        if !self.open || self.entries.is_empty() {
            return false;
        }
        let index = index.min(self.entries.len() - 1);
        let changed = index != self.selected;
        self.selected = index;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::ProfilePicker;
    use rustshell_settings::Profile;

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.to_owned(),
            name: name.to_owned(),
            program: format!("{id}.exe"),
            ..Profile::default()
        }
    }

    fn profiles() -> Vec<Profile> {
        vec![
            profile("pwsh", "PowerShell 7"),
            profile("cmd", "Command Prompt"),
            profile("bash", "Git Bash"),
        ]
    }

    #[test]
    fn opens_on_preferred_profile_or_first_and_rejects_an_empty_list() {
        let profiles = profiles();
        let mut picker = ProfilePicker::default();
        assert!(!picker.is_open());
        assert!(picker.open(&profiles, Some("missing")));
        assert_eq!(picker.selected_profile().unwrap().id, "pwsh");
        assert!(picker.open(&profiles, Some("bash")));
        assert_eq!(picker.selected(), 2);
        assert_eq!(picker.selected_profile().unwrap().id, "bash");
        assert!(picker.open(&profiles, None));
        assert_eq!(picker.selected(), 0);
        assert!(!picker.open(&[], Some("pwsh")));
        assert!(!picker.is_open());
        assert!(picker.entries().is_empty());
        assert!(picker.selected_profile().is_none());
    }

    #[test]
    fn navigation_wraps_jumps_to_edges_and_ignores_closed_state() {
        let mut picker = ProfilePicker::default();
        assert!(!picker.move_selection(1));
        assert!(!picker.select_last());
        assert!(picker.open(&profiles(), Some("pwsh")));
        assert!(picker.move_selection(-1));
        assert_eq!(picker.selected_profile().unwrap().id, "bash");
        assert!(picker.move_selection(1));
        assert_eq!(picker.selected(), 0);
        assert!(picker.select_last());
        assert_eq!(picker.selected(), 2);
        assert!(!picker.select_last());
        assert!(!picker.move_selection(3));
        assert!(picker.select_first());
        assert_eq!(picker.selected(), 0);
        assert!(!picker.move_selection(0));
    }

    #[test]
    fn close_clears_the_snapshot_and_reopening_recomputes_selection() {
        let profiles = profiles();
        let mut picker = ProfilePicker::default();
        assert!(picker.open(&profiles[..1], Some("pwsh")));
        assert_eq!(picker.entries().len(), 1);
        assert!(!picker.select_last());
        picker.close();
        assert!(!picker.is_open());
        assert!(picker.entries().is_empty());
        assert!(picker.selected_profile().is_none());
        assert!(picker.open(&profiles, Some("cmd")));
        assert_eq!(picker.entries().len(), 3);
        assert_eq!(picker.selected_profile().unwrap().name, "Command Prompt");
    }
}
