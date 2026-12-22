//! Split-pane layout for the native terminal workspace.
//!
//! This module is deliberately independent of GPUI, ConPTY and the terminal
//! engine. A binary tree stores only stable pane/split identifiers, direction
//! and ratios; the window renders those leaves and routes input to the active
//! one. Keeping the geometry pure makes focus, nesting, zoom and resize rules
//! deterministic and testable without a display.

pub type PaneId = u64;
pub type SplitId = u64;

pub const MAX_PANES: usize = 8;
pub const MIN_SPLIT_RATIO: f32 = 0.08;
pub const MAX_SPLIT_RATIO: f32 = 0.92;
pub const KEYBOARD_RESIZE_STEP: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// First and second leaves sit left and right of a vertical divider.
    Horizontal,
    /// First and second leaves sit above and below a horizontal divider.
    Vertical,
}

impl Axis {
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneShortcut {
    New(Axis),
    Focus(Direction),
    Resize(Direction),
    ToggleZoom,
    Equalize,
    Close,
}

/// Resolve layout chords before the terminal encoder sees them. Letters are
/// left alone when an AltGr layout produced text, so typing accented symbols
/// keeps working. The defaults mirror the proposed Ghostty-style command set.
pub fn pane_shortcut(
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    has_text: bool,
) -> Option<PaneShortcut> {
    if !ctrl || !alt || has_text {
        return None;
    }
    if key == "enter" {
        return Some(PaneShortcut::New(if shift {
            Axis::Vertical
        } else {
            Axis::Horizontal
        }));
    }
    let direction = match key {
        "left" => Direction::Left,
        "right" => Direction::Right,
        "up" => Direction::Up,
        "down" => Direction::Down,
        _ => {
            if shift {
                return None;
            }
            return match key {
                "z" => Some(PaneShortcut::ToggleZoom),
                "e" => Some(PaneShortcut::Equalize),
                "w" => Some(PaneShortcut::Close),
                _ => None,
            };
        }
    };
    Some(if shift {
        PaneShortcut::Resize(direction)
    } else {
        PaneShortcut::Focus(direction)
    })
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalRect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanePlacement {
    pub id: PaneId,
    pub rect: NormalRect,
}

/// A divider in normalized terminal-area coordinates. `boundary` is the x
/// coordinate for a horizontal split and the y coordinate for a vertical split.
/// Its parent's dimension on the split axis is the denominator for mouse drags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitHandle {
    pub id: SplitId,
    pub axis: Axis,
    pub ratio: f32,
    pub boundary: f32,
    pub cross_start: f32,
    pub cross_extent: f32,
    pub parent_axis_length: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum Layout {
    Leaf(PaneId),
    Split {
        id: SplitId,
        axis: Axis,
        ratio: f32,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

impl Layout {
    fn leaf_ids(&self, output: &mut Vec<PaneId>) {
        match self {
            Self::Leaf(id) => output.push(*id),
            Self::Split { first, second, .. } => {
                first.leaf_ids(output);
                second.leaf_ids(output);
            }
        }
    }

    fn rects(&self, rect: NormalRect, output: &mut Vec<PanePlacement>) {
        match self {
            Self::Leaf(id) => output.push(PanePlacement { id: *id, rect }),
            Self::Split {
                axis,
                ratio,
                first,
                second,
                ..
            } => match axis {
                Axis::Horizontal => {
                    let left = (rect.width * ratio).clamp(0.0, rect.width);
                    first.rects(
                        NormalRect {
                            width: left,
                            ..rect
                        },
                        output,
                    );
                    second.rects(
                        NormalRect {
                            x: rect.x + left,
                            width: rect.width - left,
                            ..rect
                        },
                        output,
                    );
                }
                Axis::Vertical => {
                    let top = (rect.height * ratio).clamp(0.0, rect.height);
                    first.rects(
                        NormalRect {
                            height: top,
                            ..rect
                        },
                        output,
                    );
                    second.rects(
                        NormalRect {
                            y: rect.y + top,
                            height: rect.height - top,
                            ..rect
                        },
                        output,
                    );
                }
            },
        }
    }

    fn handles(&self, rect: NormalRect, output: &mut Vec<SplitHandle>) {
        let Self::Split {
            id,
            axis,
            ratio,
            first,
            second,
        } = self
        else {
            return;
        };
        match axis {
            Axis::Horizontal => {
                let boundary = rect.x + rect.width * ratio;
                output.push(SplitHandle {
                    id: *id,
                    axis: *axis,
                    ratio: *ratio,
                    boundary,
                    cross_start: rect.y,
                    cross_extent: rect.height,
                    parent_axis_length: rect.width,
                });
                first.handles(
                    NormalRect {
                        width: rect.width * ratio,
                        ..rect
                    },
                    output,
                );
                second.handles(
                    NormalRect {
                        x: boundary,
                        width: rect.width * (1.0 - ratio),
                        ..rect
                    },
                    output,
                );
            }
            Axis::Vertical => {
                let boundary = rect.y + rect.height * ratio;
                output.push(SplitHandle {
                    id: *id,
                    axis: *axis,
                    ratio: *ratio,
                    boundary,
                    cross_start: rect.x,
                    cross_extent: rect.width,
                    parent_axis_length: rect.height,
                });
                first.handles(
                    NormalRect {
                        height: rect.height * ratio,
                        ..rect
                    },
                    output,
                );
                second.handles(
                    NormalRect {
                        y: boundary,
                        height: rect.height * (1.0 - ratio),
                        ..rect
                    },
                    output,
                );
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    root: Layout,
    active: PaneId,
    next_pane: PaneId,
    next_split: SplitId,
    zoomed: Option<PaneId>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    /// A fresh workspace owns pane 1 and no splits.
    pub fn new() -> Self {
        Self {
            root: Layout::Leaf(1),
            active: 1,
            next_pane: 2,
            next_split: 1,
            zoomed: None,
        }
    }

    pub fn len(&self) -> usize {
        self.leaf_ids().len()
    }

    pub fn active(&self) -> PaneId {
        self.active
    }

    pub fn zoomed(&self) -> Option<PaneId> {
        self.zoomed
    }

    #[cfg(test)]
    pub fn pane_ids(&self) -> Vec<PaneId> {
        self.leaf_ids()
    }

    fn leaf_ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        self.root.leaf_ids(&mut ids);
        ids
    }

    pub fn is_visible(&self, pane: PaneId) -> bool {
        self.zoomed.is_none_or(|zoomed| zoomed == pane) && self.contains(pane)
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.leaf_ids().contains(&pane)
    }

    /// Split the active leaf and return the new pane id. The new pane is placed
    /// after the original on the chosen axis and receives focus. Zoom, if any,
    /// is cleared before the split so both new leaves are visible.
    pub fn split_active(&mut self, axis: Axis) -> Option<PaneId> {
        if self.len() >= MAX_PANES {
            return None;
        }
        let new_id = self.next_pane;
        let split_id = self.next_split;
        let replacement = Layout::Split {
            id: split_id,
            axis,
            ratio: 0.5,
            first: Box::new(Layout::Leaf(self.active)),
            second: Box::new(Layout::Leaf(new_id)),
        };
        if !replace_leaf(&mut self.root, self.active, replacement) {
            return None;
        }
        self.next_pane += 1;
        self.next_split += 1;
        self.active = new_id;
        self.zoomed = None;
        Some(new_id)
    }

    /// Focus a pane that is present and currently visible.
    pub fn focus(&mut self, pane: PaneId) -> bool {
        if !self.is_visible(pane) || self.active == pane {
            return false;
        }
        self.active = pane;
        true
    }

    pub fn pane_rects(&self) -> Vec<PanePlacement> {
        if let Some(zoomed) = self.zoomed
            && self.contains(zoomed)
        {
            return vec![PanePlacement {
                id: zoomed,
                rect: NormalRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
            }];
        }
        let mut output = Vec::new();
        self.root.rects(
            NormalRect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            &mut output,
        );
        output
    }

    pub fn split_handles(&self) -> Vec<SplitHandle> {
        if self.zoomed.is_some() {
            return Vec::new();
        }
        let mut output = Vec::new();
        self.root.handles(
            NormalRect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            &mut output,
        );
        output
    }

    #[cfg(test)]
    pub fn split_handle(&self, split: SplitId) -> Option<SplitHandle> {
        self.split_handles()
            .into_iter()
            .find(|handle| handle.id == split)
    }

    /// Locate the pane at a normalized terminal-area point. This intentionally
    /// searches the full tree, so scrolling behind a temporary zoom is still
    /// resolved predictably; the renderer only shows the zoomed pane.
    pub fn pane_at(&self, x: f32, y: f32) -> Option<PaneId> {
        self.pane_rects()
            .into_iter()
            .find(|placement| placement.rect.contains(x, y))
            .map(|placement| placement.id)
    }

    /// Move focus to the closest pane in a direction. Candidates must lie
    /// across the requested edge and overlap the active pane on the other axis.
    /// If zoomed and a candidate exists, the zoom is released first.
    pub fn focus_direction(&mut self, direction: Direction) -> Option<PaneId> {
        if self.zoomed.is_some() {
            // pane_rects() would only return the zoomed leaf. Use a temporary
            // unzoomed view to find the candidate without losing state on a
            // no-op at the edge.
            let mut all = Self {
                root: self.root.clone(),
                active: self.active,
                next_pane: self.next_pane,
                next_split: self.next_split,
                zoomed: None,
            };
            let candidate = all.focus_direction(direction)?;
            self.active = candidate;
            self.zoomed = None;
            return Some(candidate);
        }
        let placements = self.pane_rects();
        let current = placements
            .iter()
            .find(|placement| placement.id == self.active)?
            .rect;
        const EPSILON: f32 = 0.0001;
        let mut best: Option<(PaneId, f32, f32)> = None;
        for placement in placements.iter().filter(|item| item.id != self.active) {
            let candidate = placement.rect;
            let (primary, secondary) = match direction {
                Direction::Right => {
                    let primary = candidate.x - (current.x + current.width);
                    let overlap = overlap_length(
                        current.y,
                        current.y + current.height,
                        candidate.y,
                        candidate.y + candidate.height,
                    );
                    if primary < -EPSILON || overlap <= EPSILON {
                        continue;
                    }
                    (
                        primary.max(0.0),
                        ((current.y + current.height * 0.5)
                            - (candidate.y + candidate.height * 0.5))
                            .abs(),
                    )
                }
                Direction::Left => {
                    let primary = current.x - (candidate.x + candidate.width);
                    let overlap = overlap_length(
                        current.y,
                        current.y + current.height,
                        candidate.y,
                        candidate.y + candidate.height,
                    );
                    if primary < -EPSILON || overlap <= EPSILON {
                        continue;
                    }
                    (
                        primary.max(0.0),
                        ((current.y + current.height * 0.5)
                            - (candidate.y + candidate.height * 0.5))
                            .abs(),
                    )
                }
                Direction::Down => {
                    let primary = candidate.y - (current.y + current.height);
                    let overlap = overlap_length(
                        current.x,
                        current.x + current.width,
                        candidate.x,
                        candidate.x + candidate.width,
                    );
                    if primary < -EPSILON || overlap <= EPSILON {
                        continue;
                    }
                    (
                        primary.max(0.0),
                        ((current.x + current.width * 0.5) - (candidate.x + candidate.width * 0.5))
                            .abs(),
                    )
                }
                Direction::Up => {
                    let primary = current.y - (candidate.y + candidate.height);
                    let overlap = overlap_length(
                        current.x,
                        current.x + current.width,
                        candidate.x,
                        candidate.x + candidate.width,
                    );
                    if primary < -EPSILON || overlap <= EPSILON {
                        continue;
                    }
                    (
                        primary.max(0.0),
                        ((current.x + current.width * 0.5) - (candidate.x + candidate.width * 0.5))
                            .abs(),
                    )
                }
            };
            let is_better = best.is_none_or(|(_, best_primary, best_secondary)| {
                primary < best_primary - EPSILON
                    || ((primary - best_primary).abs() <= EPSILON
                        && secondary < best_secondary - EPSILON)
            });
            if is_better {
                best = Some((placement.id, primary, secondary));
            }
        }
        let next = best?.0;
        self.active = next;
        Some(next)
    }

    /// Grow the active pane toward `direction` by `amount`, using the nearest
    /// enclosing split on the matching axis that has room on that side.
    pub fn resize_active(&mut self, direction: Direction, amount: f32) -> Option<(SplitId, f32)> {
        if self.zoomed.is_some() || amount <= 0.0 {
            return None;
        }
        let wanted_axis = match direction {
            Direction::Left | Direction::Right => Axis::Horizontal,
            Direction::Up | Direction::Down => Axis::Vertical,
        };
        let grow_positive = matches!(direction, Direction::Right | Direction::Down);
        let mut path = Vec::new();
        collect_path(&self.root, self.active, &mut path);
        for branch in path.iter().rev() {
            let (split_id, axis, in_first) = branch;
            if *axis != wanted_axis {
                continue;
            }
            // The first child expands when the ratio rises; the second expands
            // when it falls. Growing right/down is positive-axis growth;
            // growing left/up is negative-axis growth.
            let Some(ratio) = split_ratio_mut(&mut self.root, *split_id) else {
                continue;
            };
            if *in_first == grow_positive {
                let next = if *in_first {
                    *ratio + amount
                } else {
                    *ratio - amount
                };
                *ratio = next.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                return Some((*split_id, *ratio));
            }
        }
        None
    }

    pub fn set_split_ratio(&mut self, split: SplitId, ratio: f32) -> Option<f32> {
        if self.zoomed.is_some() || !ratio.is_finite() {
            return None;
        }
        let current = split_ratio_mut(&mut self.root, split)?;
        let next = ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
        if (*current - next).abs() < f32::EPSILON {
            return Some(*current);
        }
        *current = next;
        Some(next)
    }

    pub fn split_ratio(&self, split: SplitId) -> Option<f32> {
        self.split_handles()
            .into_iter()
            .find(|handle| handle.id == split)
            .map(|handle| handle.ratio)
    }

    pub fn equalize(&mut self) -> usize {
        fn reset(layout: &mut Layout) -> usize {
            match layout {
                Layout::Leaf(_) => 0,
                Layout::Split {
                    ratio,
                    first,
                    second,
                    ..
                } => {
                    *ratio = 0.5;
                    1 + reset(first) + reset(second)
                }
            }
        }
        reset(&mut self.root)
    }

    /// Toggle temporary full-area zoom for the active pane. Returns the new
    /// zoom state; `None` means there is only one pane and nothing changed.
    pub fn toggle_zoom(&mut self) -> Option<bool> {
        if self.len() <= 1 {
            return None;
        }
        if self.zoomed.take().is_some() {
            Some(false)
        } else {
            self.zoomed = Some(self.active);
            Some(true)
        }
    }

    /// Close the active pane and collapse its parent. The last pane stays open.
    /// Focus moves to the next pane in reading order, or the previous pane when
    /// the last one was closed.
    pub fn close_active(&mut self) -> Option<PaneId> {
        let ids = self.leaf_ids();
        if ids.len() <= 1 {
            return None;
        }
        let old_index = ids.iter().position(|id| *id == self.active)?;
        let closing = self.active;
        let root = remove_leaf(self.root.clone(), closing)?;
        self.root = root;
        self.zoomed = None;
        let remaining = self.leaf_ids();
        let next = remaining
            .get(old_index)
            .or_else(|| remaining.last())
            .copied()?;
        self.active = next;
        Some(closing)
    }
}

fn overlap_length(a_start: f32, a_end: f32, b_start: f32, b_end: f32) -> f32 {
    a_end.min(b_end) - a_start.max(b_start)
}

fn replace_leaf(layout: &mut Layout, target: PaneId, replacement: Layout) -> bool {
    match layout {
        Layout::Leaf(id) if *id == target => {
            *layout = replacement;
            true
        }
        Layout::Leaf(_) => false,
        Layout::Split { first, second, .. } => {
            replace_leaf(first, target, replacement.clone())
                || replace_leaf(second, target, replacement)
        }
    }
}

fn collect_path(layout: &Layout, target: PaneId, path: &mut Vec<(SplitId, Axis, bool)>) -> bool {
    match layout {
        Layout::Leaf(id) => *id == target,
        Layout::Split {
            id,
            axis,
            first,
            second,
            ..
        } => {
            if collect_path(first, target, path) {
                path.push((*id, *axis, true));
                true
            } else if collect_path(second, target, path) {
                path.push((*id, *axis, false));
                true
            } else {
                false
            }
        }
    }
}

fn split_ratio_mut(layout: &mut Layout, target: SplitId) -> Option<&mut f32> {
    match layout {
        Layout::Leaf(_) => None,
        Layout::Split {
            id,
            ratio,
            first,
            second,
            ..
        } => {
            if *id == target {
                Some(ratio)
            } else {
                split_ratio_mut(first, target).or_else(|| split_ratio_mut(second, target))
            }
        }
    }
}

fn remove_leaf(layout: Layout, target: PaneId) -> Option<Layout> {
    match layout {
        Layout::Leaf(id) if id == target => None,
        Layout::Leaf(id) => Some(Layout::Leaf(id)),
        Layout::Split {
            id,
            axis,
            ratio,
            first,
            second,
        } => match (remove_leaf(*first, target), remove_leaf(*second, target)) {
            (Some(first), Some(second)) => Some(Layout::Split {
                id,
                axis,
                ratio,
                first: Box::new(first),
                second: Box::new(second),
            }),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(left: f32, right: f32) -> bool {
        (left - right).abs() < 0.0001
    }

    fn placement(workspace: &Workspace, id: PaneId) -> NormalRect {
        workspace
            .pane_rects()
            .into_iter()
            .find(|item| item.id == id)
            .expect("pane has a visible rectangle")
            .rect
    }

    #[test]
    fn splits_allocate_stable_ids_and_keep_both_leaves_independently() {
        let mut workspace = Workspace::new();
        assert_eq!(workspace.pane_ids(), vec![1]);
        let right = workspace.split_active(Axis::Horizontal);
        assert_eq!(right, Some(2));
        assert_eq!(workspace.active(), 2);
        let down = workspace.split_active(Axis::Vertical);
        assert_eq!(down, Some(3));
        assert_eq!(workspace.pane_ids(), vec![1, 2, 3]);
        assert_eq!(workspace.split_handles().len(), 2);
        assert!(approx(placement(&workspace, 1).width, 0.5));
        assert!(approx(placement(&workspace, 1).height, 1.0));
        assert!(approx(placement(&workspace, 2).width, 0.5));
        assert!(approx(placement(&workspace, 2).height, 0.5));
        assert!(approx(placement(&workspace, 2).y, 0.0));
        assert!(approx(placement(&workspace, 3).x, 0.5));
        assert!(approx(placement(&workspace, 3).y, 0.5));
        // Removed identifiers are never recycled.
        workspace.focus(3);
        workspace.close_active();
        assert_eq!(workspace.active(), 2);
        assert_eq!(workspace.split_active(Axis::Vertical), Some(4));
    }

    #[test]
    fn eight_pane_limit_rejects_split_without_mutating_layout() {
        let mut workspace = Workspace::new();
        for _ in 1..MAX_PANES {
            assert!(workspace.split_active(Axis::Horizontal).is_some());
        }
        assert_eq!(workspace.len(), MAX_PANES);
        let before = workspace.clone();
        assert_eq!(workspace.split_active(Axis::Vertical), None);
        assert_eq!(workspace, before);
    }

    #[test]
    fn directional_focus_uses_geometry_not_only_creation_order() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal); // 1 left | 2 right, focus 2
        workspace.split_active(Axis::Vertical); // right column: 2 above 3
        workspace.focus(1);
        assert_eq!(workspace.focus_direction(Direction::Right), Some(2));
        assert_eq!(workspace.active(), 2);
        assert_eq!(workspace.focus_direction(Direction::Down), Some(3));
        assert_eq!(workspace.focus_direction(Direction::Left), Some(1));
        assert_eq!(workspace.focus_direction(Direction::Up), None);
        assert_eq!(workspace.focus_direction(Direction::Left), None);
        workspace.focus(3);
        assert_eq!(workspace.focus_direction(Direction::Up), Some(2));
        assert_eq!(workspace.focus_direction(Direction::Down), Some(3));
        workspace.focus(2);
        assert_eq!(workspace.focus_direction(Direction::Down), Some(3));
        workspace.focus(2);
        assert_eq!(workspace.focus_direction(Direction::Right), None);
    }

    #[test]
    fn focus_can_traverse_an_asymmetric_nested_layout() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Vertical); // left: 1 above 2
        workspace.focus(1);
        workspace.split_active(Axis::Horizontal); // 1 left | 3 right; left column 1/3 above 2
        workspace.focus(2);
        assert_eq!(workspace.focus_direction(Direction::Down), None);
        assert_eq!(workspace.focus_direction(Direction::Right), None);
        assert_eq!(workspace.focus_direction(Direction::Up), Some(1));
        workspace.focus(3);
        // The bottom pane spans both top columns, so it is below pane 3 too.
        assert_eq!(workspace.focus_direction(Direction::Down), Some(2));
        workspace.focus(3);
        assert_eq!(workspace.focus_direction(Direction::Left), Some(1));
    }

    #[test]
    fn resize_grows_active_pane_through_nearest_matching_ancestor() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal); // active 2 on the right
        let (split, ratio) = workspace
            .resize_active(Direction::Left, KEYBOARD_RESIZE_STEP)
            .unwrap();
        assert_eq!(split, 1);
        assert!(approx(ratio, 0.45));
        assert!(placement(&workspace, 2).width > 0.5);
        // The active pane already owns its right edge; growing beyond the
        // window is a no-op.
        assert_eq!(workspace.resize_active(Direction::Right, 0.05), None);
        workspace.focus(1);
        assert!(approx(
            workspace.resize_active(Direction::Right, 0.05).unwrap().1,
            0.5
        ));
        assert_eq!(workspace.resize_active(Direction::Left, 0.05), None);
    }

    #[test]
    fn resize_clamps_ratio_and_falls_back_to_outer_split() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal); // 1 | 2(right), focus2
        workspace.split_active(Axis::Vertical); // pane2 above pane3 on right
        workspace.focus(2);
        // Nearest matching Horizontal ancestor is the outer split.
        let (split, ratio) = workspace.resize_active(Direction::Left, 0.05).unwrap();
        assert_eq!(split, 1);
        assert!(approx(ratio, 0.45));
        let outer = workspace.split_handle(1).unwrap();
        workspace.set_split_ratio(1, 0.02);
        assert!(approx(workspace.split_ratio(1).unwrap(), MIN_SPLIT_RATIO));
        assert!(approx(
            workspace.split_handle(1).unwrap().boundary,
            MIN_SPLIT_RATIO
        ));
        assert!(approx(outer.boundary, 0.45));
        workspace.set_split_ratio(1, 2.0);
        assert!(approx(workspace.split_ratio(1).unwrap(), MAX_SPLIT_RATIO));
        // Vertical growth is independent of the horizontal split.
        workspace.focus(3);
        let (vertical, ratio) = workspace.resize_active(Direction::Up, 0.05).unwrap();
        assert_eq!(vertical, 2);
        assert!(approx(ratio, 0.45));
    }

    #[test]
    fn zoom_hides_dividers_and_restore_preserves_ratios() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal);
        workspace.set_split_ratio(1, 0.63);
        assert_eq!(workspace.toggle_zoom(), Some(true));
        assert_eq!(workspace.zoomed(), Some(2));
        assert_eq!(workspace.pane_rects().len(), 1);
        assert!(workspace.split_handles().is_empty());
        assert!(approx(placement(&workspace, 2).width, 1.0));
        assert!(!workspace.focus(1));
        assert_eq!(workspace.resize_active(Direction::Left, 0.05), None);
        assert_eq!(workspace.toggle_zoom(), Some(false));
        assert!(approx(placement(&workspace, 2).width, 0.37));
        assert_eq!(workspace.split_handles().len(), 1);
        workspace.toggle_zoom();
        workspace.split_active(Axis::Vertical);
        assert_eq!(workspace.zoomed(), None);
        assert_eq!(workspace.pane_ids(), vec![1, 2, 3]);
        workspace.toggle_zoom();
        workspace.close_active();
        assert_eq!(workspace.zoomed(), None);
    }

    #[test]
    fn equalize_resets_every_nested_split_but_not_focus() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal);
        workspace.set_split_ratio(1, 0.7);
        workspace.split_active(Axis::Vertical);
        workspace.set_split_ratio(2, 0.3);
        let active = workspace.active();
        assert_eq!(workspace.equalize(), 2);
        assert!(approx(workspace.split_ratio(1).unwrap(), 0.5));
        assert!(approx(workspace.split_ratio(2).unwrap(), 0.5));
        assert_eq!(workspace.active(), active);
    }

    #[test]
    fn close_collapses_parent_and_focuses_reading_order_neighbor() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Horizontal); // 1 | 2
        workspace.split_active(Axis::Vertical); // right column 2 / 3
        workspace.focus(2);
        assert_eq!(workspace.close_active(), Some(2));
        assert_eq!(workspace.pane_ids(), vec![1, 3]);
        assert_eq!(workspace.active(), 3);
        assert!(approx(placement(&workspace, 3).height, 1.0));
        workspace.focus(1);
        workspace.split_active(Axis::Vertical); // 1 above 4, left column
        workspace.split_active(Axis::Horizontal); // 4 | 5 in bottom-left
        // Reading order is 1, 4, 5, 3. Closing pane 5 moves forward to 3.
        assert_eq!(workspace.close_active(), Some(5));
        assert_eq!(workspace.active(), 3);
        workspace.focus(4);
        assert_eq!(workspace.active(), 4);
        assert_eq!(workspace.pane_ids(), vec![1, 4, 3]);
        workspace.focus(3);
        assert_eq!(workspace.close_active(), Some(3));
        assert_eq!(workspace.active(), 4);
        assert_eq!(workspace.pane_ids(), vec![1, 4]);
        assert_eq!(workspace.close_active(), Some(4));
        assert_eq!(workspace.active(), 1);
        assert_eq!(workspace.pane_ids(), vec![1]);
        assert_eq!(workspace.close_active(), None);
        assert_eq!(workspace.active(), 1);
    }

    #[test]
    fn hit_testing_and_drag_clamping_use_normalized_terminal_coordinates() {
        let mut workspace = Workspace::new();
        workspace.split_active(Axis::Vertical); // 1 top | 2 bottom
        assert_eq!(workspace.pane_at(0.1, 0.1), Some(1));
        assert_eq!(workspace.pane_at(0.7, 0.7), Some(2));
        assert_eq!(workspace.pane_at(1.0, 0.5), None);
        let handle = workspace.split_handle(1).unwrap();
        assert_eq!(handle.axis, Axis::Vertical);
        assert!(approx(handle.boundary, 0.5));
        assert!(approx(handle.cross_extent, 1.0));
        assert!(approx(handle.parent_axis_length, 1.0));
        // A mouse drag uses the same clamping as the model even when the
        // pointer moves far outside the divider's displayed hit strip.
        let next = workspace.set_split_ratio(1, 0.76).unwrap();
        assert!(approx(next, 0.76));
        assert!(approx(placement(&workspace, 2).y, 0.76));
        workspace.set_split_ratio(1, -1.0);
        assert!(approx(workspace.split_handle(1).unwrap().boundary, 0.08));
        workspace.set_split_ratio(1, 99.0);
        assert!(approx(workspace.split_handle(1).unwrap().boundary, 0.92));
    }

    #[test]
    fn pane_chords_respect_modifiers_direction_and_altgr_text() {
        assert_eq!(
            pane_shortcut("enter", true, true, false, false),
            Some(PaneShortcut::New(Axis::Horizontal))
        );
        assert_eq!(
            pane_shortcut("enter", true, true, true, false),
            Some(PaneShortcut::New(Axis::Vertical))
        );
        for (key, direction) in [
            ("left", Direction::Left),
            ("right", Direction::Right),
            ("up", Direction::Up),
            ("down", Direction::Down),
        ] {
            assert_eq!(
                pane_shortcut(key, true, true, false, false),
                Some(PaneShortcut::Focus(direction))
            );
            assert_eq!(
                pane_shortcut(key, true, true, true, false),
                Some(PaneShortcut::Resize(direction))
            );
        }
        assert_eq!(
            pane_shortcut("z", true, true, false, false),
            Some(PaneShortcut::ToggleZoom)
        );
        assert_eq!(
            pane_shortcut("e", true, true, false, false),
            Some(PaneShortcut::Equalize)
        );
        assert_eq!(
            pane_shortcut("w", true, true, false, false),
            Some(PaneShortcut::Close)
        );
        // Plain keys, incomplete chords, extra modifiers and AltGr text stay
        // available to the terminal encoder.
        for (key, ctrl, alt, shift, has_text) in [
            ("w", false, true, false, false),
            ("w", true, false, false, false),
            ("z", true, true, true, false),
            ("enter", true, false, true, false),
            ("w", true, true, false, true),
        ] {
            assert_eq!(pane_shortcut(key, ctrl, alt, shift, has_text), None);
        }
    }
}
