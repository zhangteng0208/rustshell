//! Floating file-directory trigger and shell-anchored directory tree.
//!
//! Opening the menu reads the active terminal's announced working directory,
//! falling back to its process parameters, then lists that directory on a
//! short-lived worker thread. An open tree is replaced when the shell moves to
//! another directory. Directories expand lazily; files remain visible as
//! leaves. Right-clicking a file or directory opens a small action menu that
//! hands that path to the operating system's default program. No shell command
//! is typed or executed to discover the location.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use gpui::{AnyElement, Context, FontWeight, MouseButton, ScrollHandle, div, prelude::*, px, rgb};

use crate::{
    Root, TitlebarHint, TitlebarHintView,
    commands::{TOGGLE_RIGHT, TOGGLE_TOP},
    design::{
        BRAND_ORANGE, CANVAS_COOL, CANVAS_NIGHT_SOFT, CHROME_CONTROL_SIZE, COMMAND_INPUT,
        COMMAND_SURFACE, COMMAND_SURFACE_HOVER, CONTROL_OUTLINE, FONT_DISPLAY, FONT_MONO,
        HAIRLINE_ON_DARK, NIGHT_CONTROL_ACTIVE, ON_PRIMARY, ON_PRIMARY_MUTE, TEXT_MUTED_ON_DARK,
        chrome_control, chrome_folder_glyph,
    },
    panes::PaneId,
    remote::{self, RemoteContext},
};

const MENU_TOP: f32 = TOGGLE_TOP + (CHROME_CONTROL_SIZE + 8.0) * 4.0;
const MENU_WIDTH: f32 = 372.0;
const MENU_MAX_HEIGHT: f32 = 452.0;
const MENU_ERROR_HEIGHT: f32 = 204.0;
const MENU_BOTTOM_GAP: f32 = 16.0;
const INDENT: f32 = 14.0;
const CONTEXT_WIDTH: f32 = 260.0;
const CONTEXT_HEIGHT: f32 = 110.0;
const CONTEXT_MARGIN: f32 = 8.0;
const CONTEXT_CURSOR_OFFSET: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    Directory,
    File,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) kind: EntryKind,
}

#[derive(Debug)]
struct LoadResult {
    generation: u64,
    node: usize,
    path: PathBuf,
    resolved_root: Option<PathBuf>,
    result: io::Result<Vec<RawEntry>>,
}

#[derive(Debug, Clone)]
pub(crate) enum DirectorySource {
    Local,
    Remote(RemoteContext),
}

#[derive(Debug)]
struct TreeNode {
    name: String,
    path: PathBuf,
    kind: EntryKind,
    depth: usize,
    children: Vec<usize>,
    expanded: bool,
    loading: bool,
    loaded: bool,
    error: Option<String>,
}

impl TreeNode {
    fn root(path: PathBuf) -> Self {
        Self {
            name: directory_display_name(&path),
            path,
            kind: EntryKind::Directory,
            depth: 0,
            children: Vec::new(),
            expanded: true,
            loading: true,
            loaded: false,
            error: None,
        }
    }
}

#[derive(Debug)]
enum TreeRow {
    Node(usize),
    Status {
        depth: usize,
        text: String,
        error: bool,
    },
}

/// Pure tree state: nodes live in a stable arena and each directory owns the
/// indices of its direct children. Appending a lazy load therefore never
/// invalidates indices held by an in-flight worker.
#[derive(Debug)]
struct TreeState {
    pane_id: PaneId,
    generation: u64,
    root: PathBuf,
    source: DirectorySource,
    nodes: Vec<TreeNode>,
}

impl TreeState {
    fn new(pane_id: PaneId, generation: u64, root: PathBuf, source: DirectorySource) -> Self {
        Self {
            pane_id,
            generation,
            root: root.clone(),
            source,
            nodes: vec![TreeNode::root(root)],
        }
    }

    fn apply(&mut self, generation: u64, index: usize, result: io::Result<Vec<RawEntry>>) -> bool {
        if generation != self.generation {
            return false;
        }
        let Some(parent) = self.nodes.get(index) else {
            return false;
        };
        if parent.kind != EntryKind::Directory || !parent.loading {
            return false;
        }
        let parent_depth = parent.depth;
        match result {
            Ok(entries) => {
                let mut children = Vec::with_capacity(entries.len());
                for entry in entries {
                    let child = self.nodes.len();
                    self.nodes.push(TreeNode {
                        name: entry.name,
                        path: entry.path,
                        kind: entry.kind,
                        depth: parent_depth + 1,
                        children: Vec::new(),
                        expanded: false,
                        loading: false,
                        loaded: false,
                        error: None,
                    });
                    children.push(child);
                }
                let parent = &mut self.nodes[index];
                parent.children = children;
                parent.loading = false;
                parent.loaded = true;
                parent.error = None;
            }
            Err(error) => {
                let parent = &mut self.nodes[index];
                parent.loading = false;
                parent.loaded = false;
                parent.error = Some(compact_error(&error));
            }
        }
        true
    }

    /// Toggle one directory row. The returned path is present only when the
    /// directory just became expanded and has never been read successfully.
    fn toggle(&mut self, index: usize) -> (bool, Option<PathBuf>) {
        let Some(node) = self.nodes.get_mut(index) else {
            return (false, None);
        };
        if node.kind != EntryKind::Directory {
            return (false, None);
        }
        if node.expanded {
            node.expanded = false;
            return (true, None);
        }
        node.expanded = true;
        if !node.loaded && !node.loading {
            node.loading = true;
            node.error = None;
            return (true, Some(node.path.clone()));
        }
        (true, None)
    }

    fn visible_rows(&self) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            let Some(node) = self.nodes.get(index) else {
                continue;
            };
            rows.push(TreeRow::Node(index));
            if !node.expanded {
                continue;
            }
            if !node.children.is_empty() {
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            } else if let Some(error) = &node.error {
                rows.push(TreeRow::Status {
                    depth: node.depth + 1,
                    text: format!("读取失败 · {error}"),
                    error: true,
                });
            } else if node.loaded {
                rows.push(TreeRow::Status {
                    depth: node.depth + 1,
                    text: "空目录".to_owned(),
                    error: false,
                });
            } else if node.loading {
                rows.push(TreeRow::Status {
                    depth: node.depth + 1,
                    text: "正在读取目录…".to_owned(),
                    error: false,
                });
            }
        }
        rows
    }
}

enum DirectoryState {
    Tree(Box<TreeState>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContextTarget {
    pub(crate) node: usize,
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    kind: EntryKind,
}

impl ContextTarget {
    pub(crate) fn kind_label(&self) -> &'static str {
        match self.kind {
            EntryKind::Directory => "文件夹",
            EntryKind::File => "文件",
            EntryKind::Other => "项目",
        }
    }
}

#[derive(Debug)]
struct DirectoryContext {
    target: ContextTarget,
    x: f32,
    y: f32,
}

struct OpenOutcome {
    generation: u64,
    target: ContextTarget,
    result: io::Result<()>,
}

/// UI state for the directory popover plus the worker result channel polled
/// from Root's existing timer. A new open invalidates every earlier result.
pub(crate) struct DirectoryMenu {
    state: Option<DirectoryState>,
    next_generation: u64,
    sender: Sender<LoadResult>,
    receiver: Receiver<LoadResult>,
    open_sender: Sender<OpenOutcome>,
    open_receiver: Receiver<OpenOutcome>,
    scroll: ScrollHandle,
    context: Option<DirectoryContext>,
    action_error: Option<String>,
}

impl DirectoryMenu {
    pub(crate) fn new() -> Self {
        let (sender, receiver) = channel();
        let (open_sender, open_receiver) = channel();
        Self {
            state: None,
            next_generation: 0,
            sender,
            receiver,
            open_sender,
            open_receiver,
            scroll: ScrollHandle::new(),
            context: None,
            action_error: None,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.state.is_some()
    }

    /// Close without logging. Returns whether an open menu was dismissed.
    pub(crate) fn close(&mut self) -> bool {
        self.context = None;
        self.action_error = None;
        if self.state.take().is_some() {
            self.scroll = ScrollHandle::new();
            true
        } else {
            false
        }
    }

    /// Show the tree for a freshly queried root and start reading its entries.
    pub(crate) fn open_tree(&mut self, pane_id: PaneId, root: PathBuf) -> u64 {
        self.open_tree_with_source(pane_id, root, DirectorySource::Local)
    }

    pub(crate) fn open_remote_tree(&mut self, pane_id: PaneId, context: RemoteContext) -> u64 {
        self.open_tree_with_source(
            pane_id,
            PathBuf::from("~"),
            DirectorySource::Remote(context),
        )
    }

    fn open_tree_with_source(
        &mut self,
        pane_id: PaneId,
        root: PathBuf,
        source: DirectorySource,
    ) -> u64 {
        self.context = None;
        self.action_error = None;
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let generation = self.next_generation;
        self.scroll = ScrollHandle::new();
        self.state = Some(DirectoryState::Tree(Box::new(TreeState::new(
            pane_id,
            generation,
            root.clone(),
            source,
        ))));
        self.request_load(generation, 0, root);
        generation
    }

    pub(crate) fn open_error(&mut self, message: String) {
        self.context = None;
        self.action_error = None;
        self.scroll = ScrollHandle::new();
        self.state = Some(DirectoryState::Error(message));
    }

    /// Replace an open tree when the active shell announces a different root.
    /// Resetting scroll is intentional: positions in the old tree have no
    /// meaning in the new one. Identical locations keep their expansion state.
    pub(crate) fn refresh_tree(&mut self, pane_id: PaneId, root: PathBuf) -> Option<u64> {
        if let Some(DirectoryState::Tree(tree)) = &self.state
            && tree.pane_id == pane_id
            && matches!(&tree.source, DirectorySource::Local)
            && same_directory(&tree.root, &root)
        {
            return None;
        }
        self.state.as_ref()?;
        Some(self.open_tree(pane_id, root))
    }

    fn request_load(&self, generation: u64, node: usize, path: PathBuf) {
        let sender = self.sender.clone();
        let worker_sender = sender.clone();
        let worker_path = path.clone();
        let Some(DirectoryState::Tree(tree)) = self.state.as_ref() else {
            return;
        };
        let source = tree.source.clone();
        let spawned = thread::Builder::new()
            .name("rustshell-directory-tree".to_owned())
            .spawn(move || {
                let (result, resolved_root) = match &source {
                    DirectorySource::Local => (read_directory(&worker_path), None),
                    DirectorySource::Remote(context) => {
                        let directory = (worker_path != Path::new("~"))
                            .then(|| remote::remote_path(&worker_path));
                        match remote::list_directory(context, directory.as_deref()) {
                            Ok(listing) => (Ok(listing.entries), Some(PathBuf::from(listing.root))),
                            Err(error) => (Err(error), None),
                        }
                    }
                };
                let _ = worker_sender.send(LoadResult {
                    generation,
                    node,
                    path: worker_path,
                    resolved_root,
                    result,
                });
            });
        if let Err(error) = spawned {
            let _ = sender.send(LoadResult {
                generation,
                node,
                path,
                resolved_root: None,
                result: Err(error),
            });
        }
    }

    pub(crate) fn toggle_node(&mut self, index: usize) -> bool {
        let Some(DirectoryState::Tree(tree)) = self.state.as_mut() else {
            return false;
        };
        let (changed, load) = tree.toggle(index);
        let generation = tree.generation;
        if let Some(path) = load {
            self.request_load(generation, index, path);
        }
        changed
    }

    pub(crate) fn has_context_menu(&self) -> bool {
        self.context.is_some()
    }

    /// Anchor the context menu at a workspace-local cursor position. Only
    /// files and directories have a default-program action; unsupported
    /// entries and stale node indices leave no popup behind.
    pub(crate) fn open_context(
        &mut self,
        index: usize,
        cursor_x: f32,
        cursor_y: f32,
        viewport_width: f32,
        content_height: f32,
    ) -> Option<&ContextTarget> {
        self.action_error = None;
        self.context = None;
        let Some(DirectoryState::Tree(tree)) = self.state.as_ref() else {
            return None;
        };
        if !matches!(&tree.source, DirectorySource::Local) {
            return None;
        }
        let node = tree.nodes.get(index)?;
        if !matches!(node.kind, EntryKind::Directory | EntryKind::File) {
            return None;
        }
        let target = ContextTarget {
            node: index,
            name: node.name.clone(),
            path: node.path.clone(),
            kind: node.kind,
        };
        let (x, y) = context_origin(cursor_x, cursor_y, viewport_width, content_height);
        self.context = Some(DirectoryContext { target, x, y });
        self.context.as_ref().map(|context| &context.target)
    }

    pub(crate) fn close_context(&mut self) -> bool {
        self.context.take().is_some()
    }

    #[cfg(test)]
    fn take_context_target(&mut self) -> Option<ContextTarget> {
        self.context.take().map(|context| context.target)
    }

    /// Consume the selected action and perform the Shell call on a short-lived
    /// worker. `ShellExecuteW` can pump operating-system launch messages; doing
    /// that inside a GPUI mouse callback would re-enter the window update
    /// borrow. The result comes back through the same timer poll as tree reads.
    pub(crate) fn launch_context_target(&mut self) -> bool {
        let Some(context) = self.context.take() else {
            return false;
        };
        let Some(DirectoryState::Tree(tree)) = self.state.as_ref() else {
            return false;
        };
        if !matches!(&tree.source, DirectorySource::Local) {
            return false;
        }
        let generation = tree.generation;
        let sender = self.open_sender.clone();
        thread::spawn(move || {
            let result = open_with_default_program(&context.target.path);
            let _ = sender.send(OpenOutcome {
                generation,
                target: context.target,
                result,
            });
        });
        true
    }

    /// Apply all completed directory reads. Stale results from a closed or
    /// refreshed menu are ignored.
    pub(crate) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(result) = self.receiver.try_recv() {
            changed |= self.apply_result(result);
        }
        while let Ok(outcome) = self.open_receiver.try_recv() {
            changed |= self.apply_open_result(outcome);
        }
        changed
    }

    fn apply_open_result(&mut self, outcome: OpenOutcome) -> bool {
        let OpenOutcome {
            generation,
            target,
            result,
        } = outcome;
        let kind = target.kind_label();
        let path = target.path.display();
        match result {
            Ok(()) => {
                eprintln!(
                    "[rustshell:gpui:event] directory_open kind={kind} path={path} result=ok"
                );
                false
            }
            Err(error) => {
                let message = error.to_string().replace(['\r', '\n'], " ");
                eprintln!(
                    "[rustshell:gpui:event] directory_open kind={kind} path={path} result=failed error={message}"
                );
                let Some(DirectoryState::Tree(tree)) = self.state.as_ref() else {
                    return false;
                };
                if tree.generation != generation {
                    return false;
                }
                self.action_error = Some(message);
                true
            }
        }
    }

    fn apply_result(&mut self, result: LoadResult) -> bool {
        let Some(DirectoryState::Tree(tree)) = self.state.as_mut() else {
            return false;
        };
        if result.generation != tree.generation {
            return false;
        }
        let summary = match &result.result {
            Ok(entries) => Ok((
                entries.len(),
                entries
                    .iter()
                    .filter(|entry| entry.kind == EntryKind::Directory)
                    .count(),
                entries
                    .iter()
                    .filter(|entry| entry.kind == EntryKind::File)
                    .count(),
            )),
            Err(error) => Err(compact_error(error)),
        };
        let pane_id = tree.pane_id;
        let node = result.node;
        let mut path = result.path;
        let resolved_root = result.resolved_root;
        if !tree.apply(result.generation, node, result.result) {
            return false;
        }
        if let Some(root) = resolved_root
            && node == 0
        {
            tree.root = root.clone();
            tree.nodes[0].path = root.clone();
            path = root;
        }
        match summary {
            Ok((count, directories, files)) => eprintln!(
                "[rustshell:gpui:event] directory_tree loaded pane={pane_id} node={node} path={} entries={count} dirs={directories} files={files}",
                path.display()
            ),
            Err(error) => eprintln!(
                "[rustshell:gpui:event] directory_tree load_failed pane={pane_id} node={node} path={} error={error}",
                path.display()
            ),
        }
        true
    }

    fn metrics(&self, viewport_width: f32, content_height: f32) -> (f32, f32) {
        let width = MENU_WIDTH.min((viewport_width - TOGGLE_RIGHT - 8.0).max(240.0));
        let available = (content_height - MENU_TOP - MENU_BOTTOM_GAP).max(140.0);
        let desired = match self.state {
            Some(DirectoryState::Error(_)) => MENU_ERROR_HEIGHT,
            _ => MENU_MAX_HEIGHT,
        };
        (width, desired.min(available))
    }

    /// Workspace-local hit test used to keep wheel input over the popover from
    /// scrolling the terminal underneath it.
    pub(crate) fn contains_point(
        &self,
        x: f32,
        y: f32,
        viewport_width: f32,
        content_height: f32,
    ) -> bool {
        if self.state.is_none() {
            return false;
        }
        let (width, height) = self.metrics(viewport_width, content_height);
        let right = viewport_width - TOGGLE_RIGHT;
        let over_panel =
            x >= right - width && x <= right && y >= MENU_TOP && y <= MENU_TOP + height;
        let over_context = self.context.as_ref().is_some_and(|context| {
            let context_width = context_width(viewport_width);
            x >= context.x
                && x <= context.x + context_width
                && y >= context.y
                && y <= context.y + CONTEXT_HEIGHT
        });
        over_panel || over_context
    }

    /// Shared circular control anchored directly below the command-library
    /// trigger. It keeps the folder mark while open; the popover is its
    /// expanded state and a second click dismisses it.
    pub(crate) fn render_trigger(&self, cx: &mut Context<Root>) -> AnyElement {
        let hint = TitlebarHint::directory_menu(self.is_open());
        chrome_control("directory-menu-trigger")
            .debug_selector(|| "directory-menu-trigger".into())
            .absolute()
            .top(px(TOGGLE_TOP + CHROME_CONTROL_SIZE + 8.0))
            .right(px(TOGGLE_RIGHT))
            .tooltip(move |_, cx| TitlebarHintView::into_any_view(hint.clone(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.toggle_directory_menu(cx);
                }),
            )
            .child(chrome_folder_glyph(ON_PRIMARY))
            .into_any_element()
    }

    pub(crate) fn render_menu(
        &self,
        viewport_width: f32,
        content_height: f32,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        let state = self.state.as_ref()?;
        let (width, height) = self.metrics(viewport_width, content_height);
        let panel = div()
            .id("directory-menu")
            .debug_selector(|| "directory-menu".into())
            .absolute()
            .top(px(MENU_TOP))
            .right(px(TOGGLE_RIGHT))
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(14.0))
            .border_1()
            .border_color(rgb(CONTROL_OUTLINE))
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.dismiss_directory_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.dismiss_directory_context_menu(cx);
                }),
            )
            .child(render_header());
        let mut panel = match state {
            DirectoryState::Tree(tree) => {
                let path = fit_middle(&tree.root.display().to_string(), path_units(width));
                panel
                    .child(
                        div()
                            .flex_none()
                            .px(px(12.0))
                            .py(px(10.0))
                            .border_b_1()
                            .border_color(rgb(HAIRLINE_ON_DARK))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(7.0))
                                    .w_full()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(rgb(HAIRLINE_ON_DARK))
                                    .bg(rgb(COMMAND_INPUT))
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(5.0))
                                            .h(px(5.0))
                                            .rounded(px(999.0))
                                            .bg(rgb(BRAND_ORANGE)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .font_family(FONT_MONO)
                                            .text_size(px(11.5))
                                            .line_height(px(16.0))
                                            .text_color(rgb(ON_PRIMARY_MUTE))
                                            .child(path),
                                    ),
                            ),
                    )
                    .child(render_tree(
                        tree,
                        width,
                        &self.scroll,
                        self.context.as_ref().map(|context| context.target.node),
                        cx,
                    ))
            }
            DirectoryState::Error(message) => panel.child(render_error(message, width)),
        };
        if let Some(error) = &self.action_error {
            panel = panel.child(render_action_error(error, width));
        }
        Some(panel.into_any_element())
    }

    /// The context popup is a sibling above the directory panel, so it can
    /// extend past the panel while still being clipped to the workspace.
    pub(crate) fn render_context(
        &self,
        viewport_width: f32,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        let context = self.context.as_ref()?;
        let width = context_width(viewport_width);
        let target = &context.target;
        let icon: AnyElement = match target.kind {
            EntryKind::Directory => chrome_folder_glyph(BRAND_ORANGE).into_any_element(),
            _ => file_glyph(ON_PRIMARY_MUTE).into_any_element(),
        };
        let name_budget = ((width - 12.0 - 16.0 - 28.0 - 9.0) / 6.8).floor().max(8.0) as usize;
        let label_color = match target.kind {
            EntryKind::Directory => BRAND_ORANGE,
            _ => TEXT_MUTED_ON_DARK,
        };
        Some(
            div()
                .id("directory-context-menu")
                .debug_selector(|| "directory-context-menu".into())
                .absolute()
                .left(px(context.x))
                .top(px(context.y))
                .w(px(width))
                .h(px(CONTEXT_HEIGHT))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .overflow_hidden()
                .p(px(6.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(CONTROL_OUTLINE))
                .bg(rgb(COMMAND_SURFACE))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_none()
                        .gap(px(9.0))
                        .h(px(50.0))
                        .px(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(7.0))
                                .border_1()
                                .border_color(rgb(HAIRLINE_ON_DARK))
                                .bg(rgb(COMMAND_INPUT))
                                .child(icon),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(1.0))
                                .child(
                                    div()
                                        .w_full()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .font_family(FONT_DISPLAY)
                                        .text_size(px(12.5))
                                        .line_height(px(18.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(ON_PRIMARY))
                                        .child(fit_name(&target.name, name_budget)),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .text_size(px(9.5))
                                        .line_height(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(label_color))
                                        .child(target.kind_label()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(1.0))
                        .bg(rgb(HAIRLINE_ON_DARK)),
                )
                .child(
                    div()
                        .id("directory-context-open")
                        .debug_selector(|| "directory-context-open".into())
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_none()
                        .gap(px(10.0))
                        .w_full()
                        .h(px(39.0))
                        .px(px(10.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
                        .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|root, _, _, cx| {
                                cx.stop_propagation();
                                root.open_directory_context(cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .w(px(16.0))
                                .h(px(16.0))
                                .font_family(FONT_DISPLAY)
                                .text_size(px(16.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(BRAND_ORANGE))
                                .child("↗"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(12.5))
                                .line_height(px(18.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ON_PRIMARY))
                                .child("用默认程序打开"),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn render_header() -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(10.0))
        .h(px(62.0))
        .px(px(14.0))
        .border_b_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .child(
            div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .justify_center()
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(BRAND_ORANGE))
                .bg(rgb(COMMAND_INPUT))
                .child(chrome_folder_glyph(BRAND_ORANGE)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .min_w(px(0.0))
                .flex_1()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(17.0))
                        .line_height(px(21.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ON_PRIMARY))
                        .child("文件目录"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(9.0))
                        .line_height(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .whitespace_nowrap()
                        .child("FILE TREE  /  SHELL CWD"),
                ),
        )
}

fn render_error(message: &str, width: f32) -> AnyElement {
    let message = fit_name(message, ((width - 56.0) / 6.2).max(12.0) as usize);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .px(px(20.0))
        .pb(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(BRAND_ORANGE))
                .font_family(FONT_MONO)
                .text_size(px(15.0))
                .line_height(px(18.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(BRAND_ORANGE))
                .child("!"),
        )
        .child(
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(15.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ON_PRIMARY))
                .child("目录暂不可用"),
        )
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_center()
                .font_family(FONT_DISPLAY)
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(rgb(TEXT_MUTED_ON_DARK))
                .child(message),
        )
        .child(
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(rgb(TEXT_MUTED_ON_DARK))
                .child("关闭后重新点击目录按钮重试"),
        )
        .into_any_element()
}

fn render_action_error(error: &str, width: f32) -> gpui::Div {
    let budget = ((width - 24.0 - 8.0 - 6.0 - 8.0) / 6.2).floor().max(12.0) as usize;
    let message = fit_name(&format!("打开失败 · {error}"), budget);
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(8.0))
        .h(px(42.0))
        .px(px(12.0))
        .border_t_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(COMMAND_INPUT))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(BRAND_ORANGE))
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(BRAND_ORANGE))
                .child("!"),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(FONT_DISPLAY)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(BRAND_ORANGE))
                .child(message),
        )
}

fn render_tree(
    tree: &TreeState,
    width: f32,
    scroll: &ScrollHandle,
    context_node: Option<usize>,
    cx: &mut Context<Root>,
) -> AnyElement {
    let mut list = div()
        .id("directory-tree-list")
        .debug_selector(|| "directory-tree-list".into())
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .gap(px(1.0))
        .px(px(8.0))
        .py(px(8.0));
    for (position, row) in tree.visible_rows().iter().enumerate() {
        let element = match row {
            TreeRow::Node(index) => {
                render_node(tree, *index, width, context_node == Some(*index), cx)
            }
            TreeRow::Status { depth, text, error } => {
                render_status(position, *depth, text, *error, width)
            }
        };
        list = list.child(element);
    }
    list.into_any_element()
}

fn render_node(
    tree: &TreeState,
    index: usize,
    width: f32,
    targeted: bool,
    cx: &mut Context<Root>,
) -> AnyElement {
    let Some(node) = tree.nodes.get(index) else {
        return div().into_any_element();
    };
    let is_root = index == 0;
    let is_directory = node.kind == EntryKind::Directory;
    let can_open = matches!(node.kind, EntryKind::Directory | EntryKind::File);
    let expand_mark = if is_directory {
        if node.expanded { "-" } else { "+" }
    } else {
        ""
    };
    let indent = 8.0 + node.depth as f32 * INDENT;
    let text_budget = ((width - 16.0 - 8.0 - 8.0 - node.depth as f32 * INDENT - 16.0 - 16.0 - 12.0)
        / 6.8)
        .floor()
        .max(8.0) as usize;
    let label = fit_name(&node.name, text_budget);
    let text_color = if is_root {
        ON_PRIMARY
    } else if is_directory {
        CANVAS_COOL
    } else if node.kind == EntryKind::File {
        ON_PRIMARY_MUTE
    } else {
        TEXT_MUTED_ON_DARK
    };
    let text_weight = if is_root {
        FontWeight::BOLD
    } else if is_directory {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    let icon: AnyElement = match node.kind {
        EntryKind::Directory => chrome_folder_glyph(if is_root {
            BRAND_ORANGE
        } else {
            ON_PRIMARY_MUTE
        })
        .into_any_element(),
        EntryKind::File => file_glyph(TEXT_MUTED_ON_DARK).into_any_element(),
        EntryKind::Other => other_glyph().into_any_element(),
    };
    div()
        .id(("directory-node", index))
        .debug_selector(move || format!("directory-node-{index}"))
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(6.0))
        .w_full()
        .h(px(28.0))
        .pl(px(indent))
        .pr(px(8.0))
        .rounded(px(6.0))
        .when(targeted, |row| row.bg(rgb(NIGHT_CONTROL_ACTIVE)))
        .when(is_root && !targeted, |row| {
            row.bg(rgb(COMMAND_SURFACE_HOVER))
        })
        .when(is_directory, |row| {
            let hover_bg = if targeted {
                NIGHT_CONTROL_ACTIVE
            } else {
                COMMAND_SURFACE_HOVER
            };
            row.cursor_pointer()
                .hover(move |style| style.bg(rgb(hover_bg)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |root, _, _, cx| {
                        cx.stop_propagation();
                        root.toggle_directory_node(index, cx);
                    }),
                )
        })
        .when(can_open, |row| {
            row.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let viewport = window.viewport_size();
                    let workspace_height = f32::from(viewport.height) - root.chrome_height();
                    root.show_directory_context_menu(
                        index,
                        f32::from(event.position.x),
                        f32::from(event.position.y) - root.chrome_height(),
                        f32::from(viewport.width),
                        workspace_height,
                        cx,
                    );
                }),
            )
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(16.0))
                .h(px(16.0))
                .font_family(FONT_MONO)
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(if is_directory {
                    if node.expanded {
                        BRAND_ORANGE
                    } else {
                        TEXT_MUTED_ON_DARK
                    }
                } else {
                    CONTROL_OUTLINE
                }))
                .child(expand_mark),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(16.0))
                .h(px(16.0))
                .child(icon),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(FONT_DISPLAY)
                .text_size(px(12.5))
                .line_height(px(18.0))
                .font_weight(text_weight)
                .text_color(rgb(text_color))
                .child(label),
        )
        .into_any_element()
}

fn render_status(position: usize, depth: usize, text: &str, error: bool, width: f32) -> AnyElement {
    let budget = ((width - 16.0 - 8.0 - depth as f32 * INDENT - 44.0) / 6.2)
        .floor()
        .max(8.0) as usize;
    div()
        .id(("directory-status", position))
        .debug_selector(move || format!("directory-status-{position}"))
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(6.0))
        .w_full()
        .h(px(26.0))
        .pl(px(8.0 + depth as f32 * INDENT + 16.0))
        .pr(px(8.0))
        .child(
            div()
                .flex_none()
                .w(px(4.0))
                .h(px(4.0))
                .rounded(px(999.0))
                .bg(rgb(if error { BRAND_ORANGE } else { CONTROL_OUTLINE })),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(FONT_DISPLAY)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(rgb(if error {
                    BRAND_ORANGE
                } else {
                    TEXT_MUTED_ON_DARK
                }))
                .child(fit_name(text, budget)),
        )
        .into_any_element()
}

fn file_glyph(color: u32) -> gpui::Div {
    div()
        .relative()
        .w(px(12.0))
        .h(px(14.0))
        .child(
            div()
                .absolute()
                .top(px(0.5))
                .left(px(1.0))
                .w(px(9.0))
                .h(px(12.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(4.0))
                .left(px(3.5))
                .w(px(4.0))
                .h(px(1.0))
                .rounded(px(0.5))
                .bg(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(7.0))
                .left(px(3.5))
                .w(px(3.0))
                .h(px(1.0))
                .rounded(px(0.5))
                .bg(rgb(color)),
        )
}

fn other_glyph() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(12.0))
        .h(px(14.0))
        .font_family(FONT_MONO)
        .text_size(px(10.0))
        .line_height(px(14.0))
        .text_color(rgb(CONTROL_OUTLINE))
        .child("•")
}

fn compact_error(error: &io::Error) -> String {
    error.to_string().replace(['\r', '\n'], " ")
}

fn directory_display_name(path: &Path) -> String {
    if let Some(name) = path.file_name().and_then(|name| name.to_str())
        && !name.is_empty()
    {
        return name.to_owned();
    }
    let rendered = path.display().to_string();
    if rendered.is_empty() {
        "当前目录".to_owned()
    } else {
        rendered
    }
}

fn same_directory(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    comparable_directory(left) == comparable_directory(right)
}

#[cfg(windows)]
fn comparable_directory(path: &Path) -> String {
    let mut normalized = path
        .to_string_lossy()
        .replace(['/', '\\'], "/")
        .to_lowercase();
    let root = normalized.len() == 3
        && normalized.as_bytes()[1] == b':'
        && normalized.as_bytes()[2] == b'/';
    while normalized.len() > 1 && normalized.ends_with('/') && !root {
        normalized.pop();
    }
    normalized
}

#[cfg(not(windows))]
fn comparable_directory(path: &Path) -> String {
    let mut normalized = path.to_string_lossy().into_owned();
    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    normalized
}

fn read_directory(path: &Path) -> io::Result<Vec<RawEntry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        let Ok(entry) = entry else {
            continue;
        };
        let entry_path = entry.path();
        let kind = match entry.file_type() {
            Ok(file_type) if file_type.is_dir() => EntryKind::Directory,
            Ok(file_type) if file_type.is_symlink() => {
                if entry_path.is_dir() {
                    EntryKind::Directory
                } else {
                    EntryKind::File
                }
            }
            Ok(file_type) if file_type.is_file() => EntryKind::File,
            Ok(_) => EntryKind::Other,
            Err(_) => EntryKind::Other,
        };
        entries.push(RawEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry_path,
            kind,
        });
    }
    entries.sort_by(|left, right| {
        let left_directory = left.kind == EntryKind::Directory;
        let right_directory = right.kind == EntryKind::Directory;
        right_directory
            .cmp(&left_directory)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(entries)
}

fn glyph_units(character: char) -> usize {
    // The truncation mark occupies one cell in the mono display face; wide
    // names and full-width punctuation remain budgeted as two cells.
    if character.is_ascii() || character == '…' {
        1
    } else {
        2
    }
}

fn text_units(text: &str) -> usize {
    text.chars().map(glyph_units).sum()
}

/// Fit a display name into a conservative column budget. CJK and other wide
/// characters count as two Latin columns so mixed names stay inside the row.
fn fit_name(name: &str, max_units: usize) -> String {
    if text_units(name) <= max_units {
        return name.to_owned();
    }
    if max_units <= 1 {
        return "…".to_owned();
    }
    let mut fitted = String::new();
    let mut used = 0;
    for character in name.chars() {
        let width = glyph_units(character);
        if used + width > max_units - 1 {
            break;
        }
        fitted.push(character);
        used += width;
    }
    fitted.push('…');
    fitted
}

/// Keep the beginning and (more importantly) the tail of a long path.
pub(crate) fn fit_middle(path: &str, max_units: usize) -> String {
    if text_units(path) <= max_units {
        return path.to_owned();
    }
    if max_units <= 2 {
        return "…".to_owned();
    }
    let content_budget = max_units - 1;
    let prefix_budget = (content_budget / 3).max(2);
    let suffix_budget = content_budget.saturating_sub(prefix_budget).max(2);
    let mut fitted = String::new();
    let mut used = 0;
    for character in path.chars() {
        let width = glyph_units(character);
        if used + width > prefix_budget {
            break;
        }
        fitted.push(character);
        used += width;
    }
    fitted.push('…');
    let mut tail = Vec::new();
    used = 0;
    for character in path.chars().rev() {
        let width = glyph_units(character);
        if used + width > suffix_budget {
            break;
        }
        tail.push(character);
        used += width;
    }
    tail.reverse();
    fitted.extend(tail);
    fitted
}

fn path_units(width: f32) -> usize {
    ((width - 24.0 - 20.0 - 14.0 - 7.0) / 6.8).floor().max(12.0) as usize
}

fn context_width(viewport_width: f32) -> f32 {
    CONTEXT_WIDTH.min((viewport_width - 2.0 * CONTEXT_MARGIN).max(160.0))
}

/// Keep the context action inside the workspace, flipping toward the cursor's
/// other side when it is close to the right or bottom edge.
fn context_origin(
    cursor_x: f32,
    cursor_y: f32,
    viewport_width: f32,
    content_height: f32,
) -> (f32, f32) {
    let width = context_width(viewport_width);
    let max_x = (viewport_width - width - CONTEXT_MARGIN).max(CONTEXT_MARGIN);
    let max_y = (content_height - CONTEXT_HEIGHT - CONTEXT_MARGIN).max(CONTEXT_MARGIN);
    (
        (cursor_x + CONTEXT_CURSOR_OFFSET).clamp(CONTEXT_MARGIN, max_x),
        (cursor_y + CONTEXT_CURSOR_OFFSET).clamp(CONTEXT_MARGIN, max_y),
    )
}

fn shell_execute_result(code: isize) -> io::Result<()> {
    if code > 32 {
        return Ok(());
    }
    let reason = match code {
        0 | 8 => "内存不足",
        2 => "找不到文件",
        3 => "找不到路径",
        5 => "访问被拒绝",
        11 => "文件格式无效",
        26 => "共享冲突",
        27 | 31 => "没有关联的默认程序",
        28 => "等待程序响应超时",
        29 => "程序通信失败",
        30 => "程序正忙",
        32 => "缺少所需的系统组件",
        _ => "系统未接受打开请求",
    };
    Err(io::Error::other(format!(
        "默认程序未能打开（{reason}，系统返回 {code}）"
    )))
}

/// Ask Windows Shell to perform the same `open` verb as a double-click:
/// folders appear in the user's file manager and files use their registered
/// default application. Passing the path as `lpFile` avoids command-line
/// quoting and shell interpretation; no console window is created.
#[cfg(windows)]
pub(crate) fn open_with_default_program(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let mut target: Vec<u16> = path.as_os_str().encode_wide().collect();
    if target.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "路径包含无效字符",
        ));
    }
    target.push(0);
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Both strings are live, NUL-terminated UTF-16 buffers and the
    // remaining ShellExecuteW arguments are explicitly optional/null.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    shell_execute_result(code)
}

#[cfg(not(windows))]
pub(crate) fn open_with_default_program(path: &Path) -> io::Result<()> {
    let launcher = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(launcher)
        .arg(path)
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    struct TempDirectory(PathBuf);

    impl TempDirectory {
        fn new(label: &str) -> Self {
            let unique = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rustshell-directory-tree-{label}-{}-{unique}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp fixture");
            Self(path)
        }
    }

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entry(name: &str, kind: EntryKind) -> RawEntry {
        let path = PathBuf::from(r"C:\work").join(name);
        RawEntry {
            name: name.to_owned(),
            path,
            kind,
        }
    }

    fn node_names(tree: &TreeState) -> Vec<&str> {
        tree.visible_rows()
            .into_iter()
            .filter_map(|row| match row {
                TreeRow::Node(index) => Some(tree.nodes[index].name.as_str()),
                TreeRow::Status { .. } => None,
            })
            .collect()
    }

    #[test]
    fn read_directory_sorts_directories_first_and_ignores_case() {
        let fixture = TempDirectory::new("sort");
        fs::create_dir(fixture.0.join("zeta")).unwrap();
        fs::create_dir(fixture.0.join("Alpha")).unwrap();
        fs::write(fixture.0.join("b.txt"), "b").unwrap();
        fs::write(fixture.0.join("A.txt"), "a").unwrap();

        let entries = read_directory(&fixture.0).expect("read fixture");
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "zeta", "A.txt", "b.txt"]);
        assert_eq!(entries[0].kind, EntryKind::Directory);
        assert_eq!(entries[2].kind, EntryKind::File);
        assert!(read_directory(&fixture.0.join("missing")).is_err());
    }

    #[test]
    fn tree_expands_lazily_and_preserves_visible_dfs_order() {
        let mut tree = TreeState::new(7, 11, PathBuf::from(r"C:\work"), DirectorySource::Local);
        assert_eq!(node_names(&tree), ["work"]);
        assert!(matches!(
            tree.visible_rows().last(),
            Some(TreeRow::Status { text, .. }) if text.contains("正在读取")
        ));

        assert!(tree.apply(
            11,
            0,
            Ok(vec![
                entry("src", EntryKind::Directory),
                entry("README.md", EntryKind::File),
            ])
        ));
        assert_eq!(node_names(&tree), ["work", "src", "README.md"]);
        assert_eq!(tree.toggle(2), (false, None));

        let (changed, load) = tree.toggle(1);
        assert!(changed);
        assert_eq!(load, Some(PathBuf::from(r"C:\work\src")));
        assert_eq!(node_names(&tree), ["work", "src", "README.md"]);
        assert!(tree.visible_rows().iter().any(|row| matches!(
            row,
            TreeRow::Status { depth: 2, text, .. } if text.contains("正在读取")
        )));

        // A stale generation cannot attach entries to the current tree.
        assert!(!tree.apply(12, 1, Ok(vec![entry("stale.rs", EntryKind::File)])));
        assert!(tree.apply(11, 1, Ok(vec![entry("main.rs", EntryKind::File)])));
        assert_eq!(node_names(&tree), ["work", "src", "main.rs", "README.md"]);

        assert_eq!(tree.toggle(1), (true, None));
        assert_eq!(node_names(&tree), ["work", "src", "README.md"]);
        assert_eq!(tree.toggle(1), (true, None));
        assert_eq!(node_names(&tree), ["work", "src", "main.rs", "README.md"]);

        assert_eq!(tree.toggle(0), (true, None));
        assert_eq!(node_names(&tree), ["work"]);
        assert_eq!(tree.toggle(0), (true, None));
        assert_eq!(node_names(&tree), ["work", "src", "main.rs", "README.md"]);
    }

    #[test]
    fn failed_directory_can_be_retried_after_collapse() {
        let mut tree = TreeState::new(7, 2, PathBuf::from(r"C:\denied"), DirectorySource::Local);
        assert!(tree.apply(
            2,
            0,
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "access denied"
            ))
        ));
        assert!(matches!(
            tree.visible_rows().last(),
            Some(TreeRow::Status { error: true, text, .. }) if text.contains("access denied")
        ));
        assert_eq!(tree.toggle(0), (true, None));
        let (changed, load) = tree.toggle(0);
        assert!(changed);
        assert_eq!(load, Some(PathBuf::from(r"C:\denied")));
        assert!(matches!(
            tree.visible_rows().last(),
            Some(TreeRow::Status { error: false, .. })
        ));
    }

    #[test]
    fn names_and_paths_fit_their_display_budget() {
        assert_eq!(fit_name("abcdefghij", 6), "abcde…");
        assert_eq!(fit_name("目录树菜单", 6), "目录…");
        assert_eq!(fit_name("短名", 6), "短名");
        assert!(text_units(&fit_name("混合名称-report.log", 9)) <= 9);

        let path = r"C:\Users\Administrator\Projects\RustShell\apps";
        let fitted = fit_middle(path, 20);
        assert!(text_units(&fitted) <= 20);
        assert!(fitted.starts_with("C:"));
        assert!(fitted.contains('…'));
        assert!(fitted.ends_with("apps"));
        assert_eq!(fit_middle(r"C:\work", 20), r"C:\work");
    }

    #[test]
    fn directory_menu_receives_worker_entries_and_ignores_old_results() {
        let fixture = TempDirectory::new("worker");
        fs::create_dir(fixture.0.join("child")).unwrap();
        fs::write(fixture.0.join("file.txt"), "x").unwrap();
        let mut menu = DirectoryMenu::new();
        let first = menu.open_tree(3, fixture.0.clone());
        let deadline = Instant::now() + Duration::from_secs(5);
        while menu.state.as_ref().is_some_and(
            |state| matches!(state, DirectoryState::Tree(tree) if tree.nodes[0].loading),
        ) {
            assert!(Instant::now() < deadline, "directory worker timed out");
            menu.poll();
            thread::sleep(Duration::from_millis(5));
        }
        match menu.state.as_ref() {
            Some(DirectoryState::Tree(tree)) => {
                assert_eq!(tree.generation, first);
                assert_eq!(tree.pane_id, 3);
                assert_eq!(node_names(tree)[1..], ["child", "file.txt"]);
            }
            _ => panic!("expected an open tree"),
        }

        assert!(menu.close());
        let second = menu.open_tree(4, fixture.0.join("child"));
        assert!(second > first);
        assert_eq!(menu.open_tree(5, fixture.0.clone()), second + 1);
        assert!(menu.close());
        assert!(!menu.close());
    }

    #[test]
    fn open_tree_follows_a_different_root_but_keeps_identical_location() {
        let root = PathBuf::from(if cfg!(windows) { r"C:\Work" } else { "/Work" });
        let equivalent = PathBuf::from(if cfg!(windows) { "c:/work/" } else { "/Work" });
        let other = PathBuf::from(if cfg!(windows) {
            r"C:\Work\apps"
        } else {
            "/Work/apps"
        });
        let mut menu = DirectoryMenu::new();
        assert_eq!(menu.refresh_tree(3, root.clone()), None);
        assert!(!menu.is_open());

        let first = menu.open_tree(3, root.clone());
        assert_eq!(menu.refresh_tree(3, equivalent), None);
        match menu.state.as_ref() {
            Some(DirectoryState::Tree(tree)) => {
                assert_eq!(tree.generation, first);
                assert_eq!(tree.root, root);
                assert!(tree.nodes[0].loading);
            }
            _ => panic!("expected the original tree to stay open"),
        }

        let second = menu
            .refresh_tree(3, other.clone())
            .expect("new root refreshes");
        assert!(second > first);
        match menu.state.as_ref() {
            Some(DirectoryState::Tree(tree)) => {
                assert_eq!(tree.generation, second);
                assert_eq!(tree.root, other);
                assert_eq!(tree.pane_id, 3);
                assert!(tree.nodes[0].loading);
                assert!(tree.nodes[0].expanded);
            }
            _ => panic!("expected the refreshed tree"),
        }

        let third = menu
            .refresh_tree(4, root.clone())
            .expect("new pane refreshes");
        assert!(third > second);
        match menu.state.as_ref() {
            Some(DirectoryState::Tree(tree)) => {
                assert_eq!(tree.pane_id, 4);
                assert_eq!(tree.root, root);
            }
            _ => panic!("expected the new pane's tree"),
        }
        assert!(menu.close());
        assert_eq!(menu.refresh_tree(4, other), None);
        assert!(!menu.is_open());
    }

    fn menu_with_entries() -> DirectoryMenu {
        let mut tree = TreeState::new(7, 1, PathBuf::from(r"C:\work"), DirectorySource::Local);
        assert!(tree.apply(
            1,
            0,
            Ok(vec![
                entry("src", EntryKind::Directory),
                entry("README.md", EntryKind::File),
                entry("pipe", EntryKind::Other),
            ])
        ));
        let mut menu = DirectoryMenu::new();
        menu.state = Some(DirectoryState::Tree(Box::new(tree)));
        menu
    }

    #[test]
    fn only_files_and_directories_get_a_default_program_action() {
        let mut menu = menu_with_entries();
        let folder = menu
            .open_context(1, 100.0, 100.0, 900.0, 600.0)
            .expect("folder action");
        assert_eq!(folder.kind_label(), "文件夹");
        assert_eq!(folder.path, PathBuf::from(r"C:\work\src"));
        let file = menu
            .open_context(2, 100.0, 100.0, 900.0, 600.0)
            .expect("file action");
        assert_eq!(file.kind_label(), "文件");
        assert_eq!(file.path, PathBuf::from(r"C:\work\README.md"));
        assert!(menu.has_context_menu());
        // Selecting another row never expands or collapses the underlying tree.
        let Some(DirectoryState::Tree(tree)) = menu.state.as_ref() else {
            panic!("tree should stay open");
        };
        assert_eq!(tree.nodes.len(), 4);
        assert!(!tree.nodes[0].loading && tree.nodes[0].expanded);
        assert!(
            tree.nodes[1..]
                .iter()
                .all(|node| node.depth == 1 && !node.expanded)
        );

        assert!(menu.open_context(3, 100.0, 100.0, 900.0, 600.0).is_none());
        assert!(!menu.has_context_menu());
        assert!(menu.open_context(99, 100.0, 100.0, 900.0, 600.0).is_none());
        let target = menu
            .open_context(2, 100.0, 100.0, 900.0, 600.0)
            .map(|target| (target.name.clone(), target.path.clone()));
        assert_eq!(
            target,
            Some(("README.md".into(), PathBuf::from(r"C:\work\README.md")))
        );
        let taken = menu.take_context_target().expect("action consumes target");
        assert_eq!(taken.kind, EntryKind::File);
        assert!(menu.take_context_target().is_none());
        assert!(!menu.close_context());
    }

    #[test]
    fn context_popup_clamps_to_workspace_and_captures_hover_area() {
        assert_eq!(context_origin(100.0, 100.0, 900.0, 600.0), (102.0, 102.0));
        assert_eq!(context_origin(890.0, 598.0, 900.0, 600.0), (632.0, 482.0));
        assert_eq!(context_origin(-5.0, -5.0, 900.0, 600.0), (8.0, 8.0));
        assert_eq!(context_width(900.0), CONTEXT_WIDTH);
        assert_eq!(context_width(200.0), 184.0);
        assert_eq!(context_origin(150.0, 100.0, 200.0, 500.0), (8.0, 102.0));

        let mut menu = menu_with_entries();
        assert!(menu.open_context(2, 100.0, 100.0, 900.0, 600.0).is_some());
        assert!(menu.contains_point(200.0, 150.0, 900.0, 600.0));
        assert!(!menu.contains_point(10.0, 10.0, 900.0, 600.0));
        menu.close_context();
        assert!(!menu.contains_point(200.0, 150.0, 900.0, 600.0));
    }

    #[test]
    fn open_results_only_report_errors_for_the_current_tree() {
        let mut menu = menu_with_entries();
        let target = menu
            .open_context(2, 100.0, 100.0, 900.0, 600.0)
            .expect("file action")
            .clone();
        assert!(!menu.apply_open_result(OpenOutcome {
            generation: 1,
            target: target.clone(),
            result: Ok(()),
        }));
        assert!(menu.action_error.is_none());

        // A late failure from an earlier tree must not label the new tree.
        assert!(!menu.apply_open_result(OpenOutcome {
            generation: 2,
            target: target.clone(),
            result: Err(io::Error::other("旧目录的结果")),
        }));
        assert!(menu.action_error.is_none());

        assert!(menu.apply_open_result(OpenOutcome {
            generation: 1,
            target,
            result: Err(io::Error::other("没有可用的默认程序")),
        }));
        assert_eq!(menu.action_error.as_deref(), Some("没有可用的默认程序"));
    }

    #[test]
    fn shell_execute_results_distinguish_success_missing_handler_and_denial() {
        assert!(shell_execute_result(33).is_ok());
        assert!(shell_execute_result(42).is_ok());
        let denied = shell_execute_result(5).expect_err("access denied");
        assert!(denied.to_string().contains("访问被拒绝"));
        let unassociated = shell_execute_result(31).expect_err("no handler");
        assert!(unassociated.to_string().contains("没有关联的默认程序"));
    }
}
