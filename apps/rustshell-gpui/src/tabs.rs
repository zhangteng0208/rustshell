//! Terminal tabs own independent shell workspaces. Switching tabs never moves
//! a pane or an SSH session between them.

pub(crate) struct TabSet<T> {
    entries: Vec<T>,
    active: usize,
}

impl<T> TabSet<T> {
    pub(crate) fn new(first: T) -> Self {
        Self {
            entries: vec![first],
            active: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    pub(crate) fn active(&self) -> &T {
        &self.entries[self.active]
    }

    pub(crate) fn active_mut(&mut self) -> &mut T {
        &mut self.entries[self.active]
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.entries.iter()
    }

    pub(crate) fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.entries.iter_mut()
    }

    pub(crate) fn push_active(&mut self, entry: T) {
        self.entries.push(entry);
        self.active = self.entries.len() - 1;
    }

    pub(crate) fn activate(&mut self, index: usize) -> bool {
        if index >= self.entries.len() || self.active == index {
            return false;
        }
        self.active = index;
        true
    }

    /// The last shell stays open, just like the last pane in a workspace.
    pub(crate) fn close(&mut self, index: usize) -> Option<T> {
        if self.entries.len() <= 1 || index >= self.entries.len() {
            return None;
        }
        let closed = self.entries.remove(index);
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = self.active.min(self.entries.len() - 1);
        }
        Some(closed)
    }
}

#[cfg(test)]
mod tests {
    use super::TabSet;

    #[test]
    fn opening_switching_and_closing_tabs_preserves_the_remaining_shells() {
        let mut tabs = TabSet::new("local-1");
        tabs.push_active("ssh-a");
        tabs.push_active("local-2");
        assert_eq!((tabs.len(), *tabs.active()), (3, "local-2"));

        assert!(tabs.activate(1));
        assert!(!tabs.activate(1));
        assert!(!tabs.activate(3));
        assert_eq!(*tabs.active(), "ssh-a");

        assert_eq!(tabs.close(0), Some("local-1"));
        assert_eq!(*tabs.active(), "ssh-a");
        assert_eq!(tabs.close(1), Some("local-2"));
        assert_eq!(*tabs.active(), "ssh-a");
        assert!(tabs.close(0).is_none(), "the final shell stays open");
        assert_eq!(tabs.len(), 1);
        assert!(!tabs.activate(0));
    }

    #[test]
    fn closing_the_active_tab_selects_the_next_and_then_the_previous_neighbor() {
        let mut tabs = TabSet::new(1);
        tabs.push_active(2);
        tabs.push_active(3);
        assert!(tabs.activate(1));
        assert_eq!(tabs.close(1), Some(2));
        assert_eq!(tabs.active(), &3);
        assert_eq!(tabs.close(1), Some(3));
        assert_eq!(tabs.active(), &1);
        assert!(tabs.close(4).is_none());
    }
}
