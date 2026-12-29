//! Terminal input-method state. Composition belongs to one live pane and is
//! only painted as a preedit overlay until the IME commits it.

use std::ops::Range;

use crate::{Root, panes::PaneId};

#[derive(Clone, Copy, Debug)]
pub(crate) struct TerminalCaret {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) height: f32,
}

#[derive(Debug)]
struct Composition {
    pane: PaneId,
    text: String,
}

/// Keeps control characters out of both the preview and committed input.
/// Whitespace such as an ideographic space remains printable text.
fn printable_text(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect()
}

#[derive(Debug, Default)]
pub(crate) struct TerminalIme {
    composition: Option<Composition>,
    caret: Option<TerminalCaret>,
}

impl TerminalIme {
    #[cfg(test)]
    pub(crate) fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    pub(crate) fn marked_range_utf16(&self) -> Option<Range<usize>> {
        let composition = self.composition.as_ref()?;
        Some(0..composition.text.encode_utf16().count())
    }

    pub(crate) fn text_for_range(
        &self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
    ) -> Option<String> {
        let composition = self.composition.as_ref()?;
        let units: Vec<u16> = composition.text.encode_utf16().collect();
        if range.start > range.end || range.end > units.len() {
            return None;
        }
        adjusted_range.replace(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    /// An IME's preview lives only in this overlay. Replacing it must not
    /// produce PTY bytes; an empty preedit simply cancels the preview.
    pub(crate) fn set_composition(&mut self, pane: PaneId, text: &str) -> Option<usize> {
        let text = printable_text(text);
        if text.is_empty() {
            self.composition = None;
            return None;
        }
        let chars = text.chars().count();
        self.composition = Some(Composition { pane, text });
        Some(chars)
    }

    pub(crate) fn composition_for_pane(&self, pane: PaneId) -> Option<&str> {
        self.composition
            .as_ref()
            .filter(|composition| composition.pane == pane)
            .map(|composition| composition.text.as_str())
    }

    /// Consume the preedit and return the printable text the IME committed.
    /// The second value distinguishes a commit of a live composition from a
    /// direct character message.
    pub(crate) fn finish(&mut self, pane: PaneId, text: &str) -> (String, bool) {
        let from_composition = self
            .composition
            .take()
            .is_some_and(|composition| composition.pane == pane);
        (printable_text(text), from_composition)
    }

    /// Drop uncommitted text, returning the pane whose preview was removed.
    pub(crate) fn cancel(&mut self) -> Option<PaneId> {
        self.composition.take().map(|composition| composition.pane)
    }

    pub(crate) fn set_caret(&mut self, caret: Option<TerminalCaret>) {
        self.caret = caret;
    }

    pub(crate) fn caret(&self) -> Option<TerminalCaret> {
        self.caret
    }
}

impl Root {
    /// Discard a pending IME preview without sending it to a shell. Call this
    /// before moving focus, opening another text editor, or leaving the window.
    pub(crate) fn cancel_terminal_composition(&mut self, reason: &str) -> bool {
        let Some(pane) = self.terminal_ime.cancel() else {
            return false;
        };
        eprintln!("[rustshell:gpui:event] terminal_ime cancelled pane={pane} reason={reason}");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composing_preserves_trailing_spaces_and_uses_utf16_ranges() {
        let mut ime = TerminalIme::default();
        assert_eq!(ime.set_composition(7, "ni hao "), Some(7));
        assert_eq!(ime.marked_range_utf16(), Some(0..7));
        let mut adjusted = None;
        assert_eq!(
            ime.text_for_range(3..7, &mut adjusted),
            Some("hao ".to_owned())
        );
        assert_eq!(adjusted, Some(3..7));
        assert_eq!(ime.composition_for_pane(7), Some("ni hao "));
        assert_eq!(ime.composition_for_pane(8), None);

        assert_eq!(ime.set_composition(7, "你😀"), Some(2));
        assert_eq!(ime.marked_range_utf16(), Some(0..3));
        let mut adjusted = None;
        assert_eq!(
            ime.text_for_range(1..3, &mut adjusted),
            Some("😀".to_owned())
        );
        assert_eq!(ime.text_for_range(0..4, &mut None), None);
    }

    #[test]
    fn preview_is_not_committed_and_cancel_or_empty_update_drops_it() {
        let mut ime = TerminalIme::default();
        assert_eq!(ime.set_composition(2, "zhong'wen"), Some(9));
        assert!(ime.is_composing());

        let (text, from_composition) = ime.finish(2, "中文");
        assert_eq!(text, "中文");
        assert!(from_composition);
        assert!(!ime.is_composing());
        assert_eq!(ime.marked_range_utf16(), None);

        ime.set_composition(2, "pin'ying");
        assert_eq!(ime.cancel(), Some(2));
        assert!(!ime.is_composing());
        assert_eq!(ime.cancel(), None);

        ime.set_composition(2, "xuan");
        assert_eq!(ime.set_composition(2, ""), None);
        assert!(!ime.is_composing());
    }

    #[test]
    fn control_characters_never_reach_preview_or_commit_and_owner_is_tracked() {
        let mut ime = TerminalIme::default();
        assert_eq!(ime.set_composition(3, "\r\n\t\x1b"), None);
        assert!(!ime.is_composing());
        assert_eq!(ime.set_composition(3, "ni\u{0000}\nhao"), Some(5));
        assert_eq!(ime.composition_for_pane(3), Some("nihao"));

        let (text, from_composition) = ime.finish(4, "后\n续\t文");
        assert_eq!(text, "后续文");
        assert!(!from_composition);
        assert!(!ime.is_composing());

        ime.set_composition(3, "中");
        let (text, from_composition) = ime.finish(3, "\r\n");
        assert!(text.is_empty());
        assert!(from_composition);
        assert!(!ime.is_composing());
    }

    #[test]
    fn ideographic_space_and_combining_marks_are_printable_preedit() {
        let mut ime = TerminalIme::default();
        assert_eq!(ime.set_composition(9, "中\u{3000}文"), Some(3));
        assert_eq!(ime.composition_for_pane(9), Some("中\u{3000}文"));
        let (text, from_composition) = ime.finish(9, "你\u{0301}好");
        assert_eq!(text, "你\u{0301}好");
        assert!(from_composition);
    }
}
