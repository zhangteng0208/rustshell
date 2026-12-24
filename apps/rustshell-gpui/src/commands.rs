//! Floating command-library trigger and right-hand drawer.
//!
//! The model here is intentionally small: this is a single-line command
//! composer, not a terminal or a shell parser. A saved command is handed to
//! the active pane as terminal input exactly like a paste; it is never
//! submitted on the user's behalf and is never executed by this module.

use std::path::Path;

use gpui::{
    AnyElement, Context, FontWeight, Keystroke, MouseButton, ScrollHandle, Window, div, prelude::*,
    px, rgb,
};
use rustshell_settings::commands::{
    COMMAND_LIBRARY_FILE_NAME, CommandLibrary, CommandLibraryError, MAX_COMMAND_CHARS,
    SavedCommand, command_library_path,
};

use crate::{
    Root,
    design::{
        BRAND_ORANGE, BRAND_ORANGE_ACTIVE, BRAND_ORANGE_HOVER, CANVAS_COOL, CANVAS_NIGHT,
        CANVAS_NIGHT_SOFT, COMMAND_INPUT, COMMAND_SURFACE, COMMAND_SURFACE_HOVER, CONTROL_OUTLINE,
        FONT_DISPLAY, FONT_MONO, HAIRLINE_ON_DARK, NIGHT_CONTROL_ACTIVE, ON_PRIMARY,
        TEXT_MUTED_ON_DARK,
    },
    paste_bytes,
};

/// The full drawer width at ordinary window sizes.
pub(crate) const COMMAND_SIDEBAR_WIDTH: f32 = 332.0;
/// Keep a usable terminal beside the drawer on narrower windows.
const MIN_WORKSPACE_WIDTH: f32 = 240.0;
const TOGGLE_TOP: f32 = 18.0;
const TOGGLE_RIGHT: f32 = 18.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Feedback {
    message: String,
    error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeleteAction {
    /// The first click only arms deletion; persisted data is unchanged.
    Armed,
    Deleted(SavedCommand),
}

/// View state for the drawer plus the last valid in-memory library snapshot.
pub(crate) struct CommandPanel {
    library: CommandLibrary,
    path: std::path::PathBuf,
    storage_error: Option<String>,
    open: bool,
    /// Keyboard text entry is active. It is distinct from `open`: after
    /// inserting a command the drawer stays open for browsing while the next
    /// Enter belongs to the terminal.
    editing: bool,
    draft: String,
    pending_delete: Option<u64>,
    feedback: Option<Feedback>,
    scroll: ScrollHandle,
}

impl CommandPanel {
    pub(crate) fn new(config_path: &Path) -> Self {
        let path = command_library_path(config_path);
        let (library, storage_error) = match CommandLibrary::load(&path) {
            Ok(library) => {
                eprintln!(
                    "[rustshell:gpui:event] command_library loaded path={} count={}",
                    path.display(),
                    library.commands().len()
                );
                (library, None)
            }
            Err(error) => {
                let message = error.to_string();
                eprintln!(
                    "[rustshell:gpui:event] command_library load_failed path={} error={}",
                    path.display(),
                    message.replace(['\r', '\n'], " ")
                );
                (CommandLibrary::default(), Some(message))
            }
        };
        Self::with_library(library, path, storage_error)
    }

    fn with_library(
        library: CommandLibrary,
        path: std::path::PathBuf,
        storage_error: Option<String>,
    ) -> Self {
        Self {
            library,
            path,
            storage_error,
            open: false,
            editing: false,
            draft: String::new(),
            pending_delete: None,
            feedback: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn is_editing(&self) -> bool {
        self.editing
    }

    pub(crate) fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.pending_delete = None;
        self.feedback = None;
        if self.open {
            // A damaged file leaves the composer visibly read-only. The
            // terminal shortcuts remain available while browsing the error.
            self.editing = self.storage_error.is_none();
        } else {
            self.editing = false;
            // Cancellation on close makes reopening predictable; browsing an
            // open drawer never clears a draft. Clicking the terminal only
            // blurs the editor and preserves it.
            self.draft.clear();
        }
        self.open
    }

    pub(crate) fn sidebar_width(&self, viewport_width: f32) -> f32 {
        if self.open {
            COMMAND_SIDEBAR_WIDTH.min((viewport_width - MIN_WORKSPACE_WIDTH).max(0.0))
        } else {
            0.0
        }
    }

    fn activate(&mut self) {
        if self.storage_error.is_none() {
            self.editing = true;
            self.pending_delete = None;
        }
    }

    /// Blur the composer without discarding what the user typed. Used when
    /// focus goes back to the terminal or to another window.
    pub(crate) fn leave_editor(&mut self) {
        self.editing = false;
        self.pending_delete = None;
    }

    pub(crate) fn append_typed(&mut self, text: &str) -> bool {
        if !self.editing || self.storage_error.is_some() {
            return false;
        }
        if text.is_empty() || text.chars().any(char::is_control) {
            self.feedback = Some(Feedback {
                message: "命令仅支持单行可见文本".into(),
                error: true,
            });
            return false;
        }
        if self.draft.chars().count() + text.chars().count() > MAX_COMMAND_CHARS {
            self.feedback = Some(Feedback {
                message: format!("单条命令最多 {MAX_COMMAND_CHARS} 个字符"),
                error: true,
            });
            return false;
        }
        self.draft.push_str(text);
        self.pending_delete = None;
        self.feedback = None;
        true
    }

    /// Paste into the draft, not into the PTY. One clipboard line often ends
    /// in CR/LF; those trailing terminators are outermost clipboard framing.
    /// Every control character inside the command itself is rejected.
    pub(crate) fn paste_text(&mut self, text: &str) -> Result<usize, String> {
        if !self.editing || self.storage_error.is_some() {
            return Err("命令库当前只读".into());
        }
        let candidate = text.trim_end_matches(['\r', '\n']);
        if candidate.is_empty() {
            return Err("剪贴板中没有可粘贴的命令".into());
        }
        if candidate.chars().any(char::is_control) {
            let message = "仅支持单行命令；多行或控制字符未粘贴".to_owned();
            self.feedback = Some(Feedback {
                message: message.clone(),
                error: true,
            });
            return Err(message);
        }
        if !self.append_typed(candidate) {
            return Err(self
                .feedback
                .as_ref()
                .map(|feedback| feedback.message.clone())
                .unwrap_or_else(|| "粘贴内容无效".into()));
        }
        Ok(candidate.chars().count())
    }

    pub(crate) fn backspace(&mut self) -> bool {
        if !self.editing || self.storage_error.is_some() {
            return false;
        }
        if self.draft.pop().is_some() {
            self.pending_delete = None;
            self.feedback = None;
            true
        } else {
            false
        }
    }

    /// Clear the unfinished draft and stop capturing text keys. Returns the
    /// number of discarded characters when an editor was actually open.
    pub(crate) fn cancel_draft(&mut self) -> Option<usize> {
        if !self.editing {
            return None;
        }
        let discarded = self.draft.chars().count();
        self.draft.clear();
        self.editing = false;
        self.pending_delete = None;
        self.feedback = None;
        Some(discarded)
    }

    /// Commit the draft to the library. Memory changes only after the file
    /// snapshot is safely replaced; a failed save restores the prior snapshot.
    pub(crate) fn add_draft(&mut self) -> Result<(SavedCommand, usize), CommandLibraryError> {
        if self.storage_error.is_some() {
            let message = "命令库当前只读：原文件读取失败".to_owned();
            self.feedback = Some(Feedback {
                message: message.clone(),
                error: true,
            });
            return Err(CommandLibraryError::Invalid(message));
        }
        let before = self.library.clone();
        let entry = match self.library.add(&self.draft) {
            Ok(entry) => entry,
            Err(error) => {
                self.feedback = Some(Feedback {
                    message: error.to_string(),
                    error: true,
                });
                return Err(error);
            }
        };
        let count = self.library.commands().len();
        if let Err(error) = self.library.save(&self.path) {
            self.library = before;
            eprintln!(
                "[rustshell:gpui:event] command_library save_failed operation=add error={}",
                error.to_string().replace(['\r', '\n'], " ")
            );
            self.feedback = Some(Feedback {
                message: "保存失败 · 原命令库未改动".into(),
                error: true,
            });
            return Err(error);
        }
        self.draft.clear();
        self.pending_delete = None;
        self.editing = true;
        self.feedback = Some(Feedback {
            message: format!("已添加 · 命令库共 {count} 条"),
            error: false,
        });
        // New commands are displayed first.
        self.scroll.scroll_to_top_of_item(0);
        Ok((entry, count))
    }

    /// Two clicks guard a destructive action. The first click is memory-only;
    /// only the confirmation writes a new snapshot.
    pub(crate) fn delete_clicked(&mut self, id: u64) -> Result<DeleteAction, CommandLibraryError> {
        if self.storage_error.is_some() {
            return Err(CommandLibraryError::Invalid(
                "命令库当前只读：原文件读取失败".into(),
            ));
        }
        if self.library.get(id).is_none() {
            self.pending_delete = None;
            return Err(CommandLibraryError::Invalid("这条命令已不存在".into()));
        }
        if self.pending_delete != Some(id) {
            self.pending_delete = Some(id);
            self.feedback = Some(Feedback {
                message: "再次点击“确认删除”以移除命令".into(),
                error: true,
            });
            return Ok(DeleteAction::Armed);
        }
        let before = self.library.clone();
        let Some(removed) = self.library.remove(id) else {
            self.pending_delete = None;
            return Err(CommandLibraryError::Invalid("这条命令已不存在".into()));
        };
        let count = self.library.commands().len();
        if let Err(error) = self.library.save(&self.path) {
            self.library = before;
            // Keep the confirmation armed so the user can retry once the
            // underlying file problem has been fixed.
            self.pending_delete = Some(id);
            eprintln!(
                "[rustshell:gpui:event] command_library save_failed operation=delete error={}",
                error.to_string().replace(['\r', '\n'], " ")
            );
            self.feedback = Some(Feedback {
                message: "保存失败 · 原命令库未改动".into(),
                error: true,
            });
            return Err(error);
        }
        self.pending_delete = None;
        self.feedback = Some(Feedback {
            message: format!("已删除 · 命令库共 {count} 条"),
            error: false,
        });
        Ok(DeleteAction::Deleted(removed))
    }

    /// Select a saved command for insertion. No bytes are written here and
    /// no newline is added. The drawer remains open, but stops capturing keys.
    pub(crate) fn prepare_insert(&mut self, id: u64) -> Option<String> {
        let command = self.library.get(id)?.command.clone();
        self.pending_delete = None;
        self.editing = false;
        self.feedback = None;
        Some(command)
    }

    fn set_feedback(&mut self, message: impl Into<String>, error: bool) {
        self.feedback = Some(Feedback {
            message: message.into(),
            error,
        });
    }

    /// A compact floating pill on the right edge of the terminal. When the
    /// drawer is open it sits over the drawer header and becomes its close
    /// control, so it never floats over the list or the composer.
    pub(crate) fn render_trigger(&self, cx: &mut Context<Root>) -> AnyElement {
        let open = self.open;
        let content: AnyElement = if open {
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(24.0))
                .line_height(px(26.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ON_PRIMARY))
                .child("×")
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(14.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(BRAND_ORANGE))
                        .child(">_"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(CANVAS_COOL))
                        .child("命令库"),
                )
                .into_any_element()
        };
        div()
            .id("command-library-trigger")
            .debug_selector(|| "command-library-trigger".into())
            .absolute()
            .top(px(TOGGLE_TOP))
            .right(px(TOGGLE_RIGHT))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .flex_none()
            .h(px(44.0))
            .when(open, |button| button.w(px(44.0)))
            .when(!open, |button| button.px(px(16.0)))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(if open { CONTROL_OUTLINE } else { ON_PRIMARY }))
            .bg(rgb(CANVAS_NIGHT))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(rgb(COMMAND_SURFACE_HOVER))
                    .border_color(rgb(CANVAS_COOL))
            })
            .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, window, cx| {
                    cx.stop_propagation();
                    root.toggle_command_panel(window, cx);
                }),
            )
            .child(content)
            .into_any_element()
    }

    fn render_entry(&self, entry: &SavedCommand, cx: &mut Context<Root>) -> AnyElement {
        let id = entry.id;
        let confirming = self.pending_delete == Some(id);
        let delete_label = if confirming { "确认删除" } else { "删除" };
        let delete_colors = if confirming {
            (BRAND_ORANGE, BRAND_ORANGE, CANVAS_NIGHT)
        } else {
            (CANVAS_NIGHT_SOFT, HAIRLINE_ON_DARK, TEXT_MUTED_ON_DARK)
        };
        div()
            .id(("command-card", id as usize))
            .debug_selector(move || format!("command-card-{id}"))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .p(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(COMMAND_SURFACE))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(rgb(COMMAND_SURFACE_HOVER))
                    .border_color(rgb(CONTROL_OUTLINE))
            })
            .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, _, _, cx| {
                    cx.stop_propagation();
                    root.insert_saved_command(id, cx);
                }),
            )
            .child(
                div()
                    .w_full()
                    .font_family(FONT_MONO)
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(rgb(CANVAS_COOL))
                    .child(entry.command.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .min_w(px(0.0))
                            .flex_1()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(5.0))
                                    .h(px(5.0))
                                    .rounded(px(999.0))
                                    .bg(rgb(BRAND_ORANGE)),
                            )
                            .child(format!("#{:02} · 点击填入", entry.id)),
                    )
                    .child(
                        div()
                            .id(("command-delete", id as usize))
                            .debug_selector(move || format!("command-delete-{id}"))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .h(px(44.0))
                            .px(px(14.0))
                            .rounded(px(999.0))
                            .border_1()
                            .border_color(rgb(delete_colors.1))
                            .bg(rgb(delete_colors.0))
                            .cursor_pointer()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(delete_colors.2))
                            .hover(|style| {
                                if confirming {
                                    style
                                        .bg(rgb(BRAND_ORANGE_HOVER))
                                        .border_color(rgb(BRAND_ORANGE_HOVER))
                                        .text_color(rgb(CANVAS_NIGHT))
                                } else {
                                    style
                                        .bg(rgb(COMMAND_SURFACE_HOVER))
                                        .border_color(rgb(BRAND_ORANGE))
                                        .text_color(rgb(BRAND_ORANGE))
                                }
                            })
                            .active(|style| {
                                if confirming {
                                    style
                                        .bg(rgb(BRAND_ORANGE_ACTIVE))
                                        .border_color(rgb(BRAND_ORANGE_ACTIVE))
                                } else {
                                    style.bg(rgb(NIGHT_CONTROL_ACTIVE))
                                }
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |root, _, _, cx| {
                                    cx.stop_propagation();
                                    root.delete_saved_command(id, cx);
                                }),
                            )
                            .child(delete_label),
                    ),
            )
            .into_any_element()
    }

    /// Draw the entire right-hand column. Terminal rows are resized by Root
    /// from the reduced workspace width, never hidden beneath this drawer.
    pub(crate) fn render_sidebar(&self, viewport_width: f32, cx: &mut Context<Root>) -> AnyElement {
        let count = self.library.commands().len();
        let width = self.sidebar_width(viewport_width);
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .h(px(76.0))
            .pl(px(20.0))
            .pr(px(68.0))
            .gap(px(12.0))
            .border_b_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .flex_none()
                    .w(px(36.0))
                    .h(px(36.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(rgb(BRAND_ORANGE))
                    .bg(rgb(COMMAND_INPUT))
                    .font_family(FONT_MONO)
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(BRAND_ORANGE))
                    .child(">_"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w(px(0.0))
                    .flex_1()
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(20.0))
                            .line_height(px(25.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .child("命令库"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(9.0))
                            .line_height(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .whitespace_nowrap()
                            .child(format!("COMMAND LIBRARY  /  {count:02}")),
                    ),
            );

        let mut list = div()
            .id("command-list")
            .debug_selector(|| "command-list".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(px(10.0))
            .p(px(20.0));
        if let Some(error) = &self.storage_error {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .py(px(12.0))
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(15.0))
                            .line_height(px(21.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(BRAND_ORANGE))
                            .child("命令文件需要处理"),
                    )
                    .child(
                        div()
                            .max_w(px(264.0))
                            .font_family(FONT_DISPLAY)
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .text_center()
                            .child(format!("{COMMAND_LIBRARY_FILE_NAME} 读取失败：{error}")),
                    )
                    .child(
                        div()
                            .max_w(px(264.0))
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .text_center()
                            .child("原文件保持原样。修正或备份该文件后，重新启动 RustShell。"),
                    ),
            );
        } else if count == 0 {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(9.0))
                    .py(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .w(px(50.0))
                            .h(px(50.0))
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(rgb(HAIRLINE_ON_DARK))
                            .bg(rgb(COMMAND_INPUT))
                            .font_family(FONT_MONO)
                            .text_size(px(17.0))
                            .line_height(px(22.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(BRAND_ORANGE))
                            .child(">_"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(15.0))
                            .line_height(px(21.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(CANVAS_COOL))
                            .child("还没有命令"),
                    )
                    .child(
                        div()
                            .max_w(px(220.0))
                            .font_family(FONT_DISPLAY)
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .text_center()
                            .child("在下方添加常用命令，点击即可填入当前终端。"),
                    ),
            );
        } else {
            // Commands are appended in creation order; the newest one is at
            // the top so adding while scrolled up is immediately visible.
            for entry in self.library.commands().iter().rev() {
                list = list.child(self.render_entry(entry, cx));
            }
        }

        let blocked = self.storage_error.is_some();
        let can_add = !blocked && !self.draft.trim().is_empty();
        let editing = self.editing && !blocked;
        let (input_text, input_color) = if self.draft.is_empty() {
            if editing {
                ("▌".to_owned(), BRAND_ORANGE)
            } else {
                (
                    "输入命令，例如 git status --short".to_owned(),
                    TEXT_MUTED_ON_DARK,
                )
            }
        } else if editing {
            (format!("{}▌", self.draft), CANVAS_COOL)
        } else {
            (self.draft.clone(), TEXT_MUTED_ON_DARK)
        };
        let (add_bg, add_border, add_text) = if can_add {
            (BRAND_ORANGE, BRAND_ORANGE, CANVAS_NIGHT)
        } else {
            (COMMAND_SURFACE_HOVER, HAIRLINE_ON_DARK, TEXT_MUTED_ON_DARK)
        };
        let (status, status_error) = if blocked {
            ("只读 · 请先处理原文件".to_owned(), true)
        } else if let Some(feedback) = &self.feedback {
            (feedback.message.clone(), feedback.error)
        } else {
            ("点击命令填入当前命令行".to_owned(), false)
        };
        let composer = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.0))
            .px(px(20.0))
            .pt(px(14.0))
            .pb(px(16.0))
            .border_t_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .child(div().w(px(5.0)).h(px(5.0)).rounded(px(999.0)).bg(rgb(
                                if blocked {
                                    CONTROL_OUTLINE
                                } else {
                                    BRAND_ORANGE
                                },
                            )))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(CANVAS_COOL))
                                    .child("添加命令"),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child(if blocked {
                                "原文件只读"
                            } else if editing {
                                "Enter 添加 · Esc 取消"
                            } else {
                                "点击输入框添加"
                            }),
                    ),
            )
            .child(
                div()
                    .id("command-draft")
                    .debug_selector(|| "command-draft".into())
                    .w_full()
                    .min_h(px(76.0))
                    .max_h(px(124.0))
                    .overflow_hidden()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(rgb(if editing {
                        BRAND_ORANGE
                    } else {
                        if blocked {
                            TEXT_MUTED_ON_DARK
                        } else {
                            HAIRLINE_ON_DARK
                        }
                    }))
                    .bg(rgb(COMMAND_INPUT))
                    .font_family(FONT_MONO)
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(rgb(input_color))
                    .when(!blocked, |input| input.cursor_pointer())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|root, _, window, cx| {
                            cx.stop_propagation();
                            root.activate_command_draft(window, cx);
                        }),
                    )
                    .child(input_text),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .max_h(px(34.0))
                            .overflow_hidden()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(rgb(if status_error {
                                BRAND_ORANGE
                            } else {
                                TEXT_MUTED_ON_DARK
                            }))
                            .child(status),
                    )
                    .child(
                        div()
                            .id("command-add")
                            .debug_selector(|| "command-add".into())
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .h(px(44.0))
                            .px(px(18.0))
                            .rounded(px(999.0))
                            .border_1()
                            .border_color(rgb(add_border))
                            .bg(rgb(add_bg))
                            .cursor_pointer()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(add_text))
                            .hover(|style| {
                                if can_add {
                                    style
                                        .bg(rgb(BRAND_ORANGE_HOVER))
                                        .border_color(rgb(BRAND_ORANGE_HOVER))
                                        .text_color(rgb(CANVAS_NIGHT))
                                } else {
                                    style.border_color(rgb(CONTROL_OUTLINE))
                                }
                            })
                            .active(|style| {
                                if can_add {
                                    style
                                        .bg(rgb(BRAND_ORANGE_ACTIVE))
                                        .border_color(rgb(BRAND_ORANGE_ACTIVE))
                                        .text_color(rgb(CANVAS_NIGHT))
                                } else {
                                    style.bg(rgb(NIGHT_CONTROL_ACTIVE))
                                }
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|root, _, window, cx| {
                                    cx.stop_propagation();
                                    root.submit_command_draft(window, cx);
                                }),
                            )
                            .child("+ 添加"),
                    ),
            );

        div()
            .id("command-sidebar")
            .debug_selector(|| "command-sidebar".into())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .overflow_hidden()
            .bg(rgb(CANVAS_NIGHT_SOFT))
            .border_l_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(header)
            .child(list)
            .child(composer)
            .into_any_element()
    }
}

/// Text produced by a plain key or an AltGr character. Named editing keys and
/// Ctrl/Alt shortcuts are handled before this helper is called.
fn printable_command_text(key: &str, character: Option<&str>) -> Option<String> {
    let text = character
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if key == "space" {
                Some(" ".to_owned())
            } else if key.chars().count() == 1
                && key
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
            {
                Some(key.to_owned())
            } else {
                None
            }
        })?;
    if text.chars().any(char::is_control) {
        None
    } else {
        Some(text)
    }
}

impl Root {
    pub(crate) fn workspace_width(&self, viewport_width: f32) -> f32 {
        (viewport_width - self.command_panel.sidebar_width(viewport_width)).max(1.0)
    }

    pub(crate) fn toggle_command_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.command_panel.toggle();
        self.focus_handle.focus(window);
        eprintln!(
            "[rustshell:gpui:event] command_panel toggled open={open} count={} editing={}",
            self.command_panel.library.commands().len(),
            self.command_panel.editing
        );
        cx.notify();
    }

    pub(crate) fn activate_command_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.command_panel.storage_error.is_some() {
            return;
        }
        self.command_panel.activate();
        self.focus_handle.focus(window);
        cx.notify();
    }

    fn submit_command_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window);
        match self.command_panel.add_draft() {
            Ok((entry, count)) => {
                eprintln!(
                    "[rustshell:gpui:event] command_library added id={} chars={} count={count}",
                    entry.id,
                    entry.command.chars().count()
                );
            }
            Err(error) => {
                eprintln!(
                    "[rustshell:gpui:event] command_library add_rejected error={}",
                    error.to_string().replace(['\r', '\n'], " ")
                );
            }
        }
        cx.notify();
    }

    fn delete_saved_command(&mut self, id: u64, cx: &mut Context<Self>) {
        match self.command_panel.delete_clicked(id) {
            Ok(DeleteAction::Armed) => {
                eprintln!("[rustshell:gpui:event] command_library delete_armed id={id}");
            }
            Ok(DeleteAction::Deleted(entry)) => {
                eprintln!(
                    "[rustshell:gpui:event] command_library deleted id={} count={}",
                    entry.id,
                    self.command_panel.library.commands().len()
                );
            }
            Err(error) => {
                eprintln!(
                    "[rustshell:gpui:event] command_library delete_failed id={id} error={}",
                    error.to_string().replace(['\r', '\n'], " ")
                );
            }
        }
        cx.notify();
    }

    /// Copy a saved command to the active PTY's current input line. This is
    /// plain terminal input (bracketed mode is respected), with no implicit
    /// Enter/CR/LF. The next physical Enter arrives through the normal key path.
    fn insert_saved_command(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(command) = self.command_panel.prepare_insert(id) else {
            self.command_panel.set_feedback("这条命令已不存在", true);
            cx.notify();
            return;
        };
        let chars = command.chars().count();
        let index = self.active_index();
        let pane_id = self.panes[index].id;
        let bracketed = self.panes[index].terminal.bracketed_paste();
        let input = paste_bytes(&command, bracketed);
        let written = self.write_pty(&input);
        if written {
            self.command_panel
                .set_feedback("已填入 · 按 Enter 执行", false);
        } else {
            self.command_panel.set_feedback(
                if self.panes[index].exit_status.is_some() {
                    "当前终端已结束 · 未填入"
                } else {
                    "未填入 · 当前终端未接受输入"
                },
                true,
            );
        }
        eprintln!(
            "[rustshell:gpui:event] command_inserted id={id} chars={chars} bytes={} bracketed={bracketed} pane={pane_id} written={written}",
            input.len()
        );
        cx.notify();
    }

    fn paste_command_draft(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let chars = text.chars().count();
        let outcome = self.command_panel.paste_text(&text);
        if let Err(error) = &outcome {
            eprintln!(
                "[rustshell:gpui:event] command_draft paste_rejected chars={chars} error={}",
                error.replace(['\r', '\n'], " ")
            );
        } else {
            eprintln!("[rustshell:gpui:event] command_draft pasted chars={chars} accepted=true");
        }
        cx.notify();
    }

    /// Intercept keys while the command composer owns text entry. Returns
    /// true for every key consumed, so no draft text or shortcuts reach PTY.
    pub(crate) fn on_command_editor_key(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control;
        let alt = keystroke.modifiers.alt;
        let platform = keystroke.modifiers.platform;
        if key == "escape" && !ctrl && !alt && !platform {
            let discarded = self.command_panel.cancel_draft().unwrap_or(0);
            eprintln!("[rustshell:gpui:event] command_panel draft_canceled chars={discarded}");
            cx.notify();
            return true;
        }
        // Shift+Enter is treated like Enter in a single-line field. Enter
        // here only commits the library entry; it never writes to the PTY.
        if (key == "enter" || key == "return") && !ctrl && !alt && !platform {
            self.submit_command_draft_for_key(cx);
            return true;
        }
        if key == "backspace" && !ctrl && !alt && !platform {
            if self.command_panel.backspace() {
                cx.notify();
            }
            return true;
        }
        let primary_shortcut = (ctrl || platform) && !alt;
        if primary_shortcut && key == "v" {
            self.paste_command_draft(cx);
            return true;
        }
        // Ctrl/Alt/Win shortcuts belong neither to the PTY nor to the draft.
        // On Windows AltGr arrives as Ctrl+Alt and may carry a printable char.
        if primary_shortcut || (alt && !ctrl) {
            return true;
        }
        let text = printable_command_text(&key, keystroke.key_char.as_deref());
        if let Some(text) = text {
            if self.command_panel.append_typed(&text) {
                cx.notify();
            } else {
                eprintln!(
                    "[rustshell:gpui:event] command_draft input_rejected errors={}",
                    self.command_panel
                        .feedback
                        .as_ref()
                        .is_some_and(|f| f.error)
                );
                cx.notify();
            }
        }
        true
    }

    fn submit_command_draft_for_key(&mut self, cx: &mut Context<Self>) {
        match self.command_panel.add_draft() {
            Ok((entry, count)) => eprintln!(
                "[rustshell:gpui:event] command_library added id={} chars={} count={count} source=keyboard",
                entry.id,
                entry.command.chars().count()
            ),
            Err(error) => eprintln!(
                "[rustshell:gpui:event] command_library add_rejected error={}",
                error.to_string().replace(['\r', '\n'], " ")
            ),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn panel_at(directory: &tempfile::TempDir) -> CommandPanel {
        let path = directory.path().join("commands.json");
        let library = CommandLibrary::load(&path).unwrap();
        CommandPanel::with_library(library, path, None)
    }

    #[test]
    fn typing_paste_cancel_and_blur_are_local_to_the_draft() {
        let directory = tempfile::tempdir().unwrap();
        let mut panel = panel_at(&directory);
        assert!(!panel.append_typed("x"));
        // Opening an empty library starts in the composer.
        assert!(panel.toggle());
        assert!(panel.editing);
        assert!(panel.append_typed("git "));
        assert!(panel.append_typed("状态"));
        assert!(!panel.append_typed("bad\nline"));
        assert_eq!(panel.draft, "git 状态");
        assert!(panel.feedback.as_ref().is_some_and(|f| f.error));
        assert!(panel.paste_text(" status\r\n").is_ok());
        assert_eq!(panel.draft, "git 状态 status");
        assert!(panel.paste_text("one\ntwo").is_err());
        assert!(panel.paste_text("one\x1btwo").is_err());
        assert_eq!(panel.draft, "git 状态 status");
        assert!(panel.backspace());
        assert_eq!(panel.draft, "git 状态 statu");
        // Clicking the terminal keeps the unfinished text for later.
        panel.leave_editor();
        assert!(!panel.editing);
        assert!(!panel.append_typed("!"));
        assert_eq!(panel.draft, "git 状态 statu");
        panel.activate();
        assert!(panel.editing);
        assert_eq!(panel.cancel_draft(), Some(12));
        assert!(panel.draft.is_empty());
        assert!(!panel.editing);
        assert!(panel.open);
        assert_eq!(panel.cancel_draft(), None);
        // Escape with an untouched composer is consumed but harmless.
        panel.activate();
        assert_eq!(panel.cancel_draft(), Some(0));
        // Reopening starts a new composer; closing discards unfinished text.
        panel.activate();
        panel.append_typed("git status");
        assert!(!panel.toggle());
        assert!(!panel.open && panel.draft.is_empty() && !panel.editing);
        assert!(panel.toggle());
        assert!(panel.draft.is_empty() && panel.editing);
        assert!(!directory.path().join(COMMAND_LIBRARY_FILE_NAME).exists());
    }

    #[test]
    fn add_commits_trimmed_command_and_selection_returns_it_without_newline() {
        let directory = tempfile::tempdir().unwrap();
        let mut panel = panel_at(&directory);
        panel.toggle();
        assert!(panel.append_typed("  git status --short  "));
        let (entry, count) = panel.add_draft().unwrap();
        assert_eq!(
            (entry.id, entry.command.as_str(), count),
            (1, "git status --short", 1)
        );
        assert!(
            panel.draft.is_empty(),
            "successful add clears only the composer"
        );
        assert!(panel.editing, "the next command can be typed immediately");
        assert!(panel.feedback.as_ref().is_some_and(|f| !f.error));
        let on_disk = CommandLibrary::load(&panel.path).unwrap();
        assert_eq!(on_disk.commands(), panel.library.commands());
        assert_eq!(
            panel.prepare_insert(1).as_deref(),
            Some("git status --short")
        );
        assert!(!panel.prepare_insert(1).unwrap().ends_with(['\r', '\n']));
        assert!(panel.open);
        assert!(
            !panel.editing,
            "browsing after insertion returns Enter to the PTY"
        );
        assert!(panel.feedback.is_none());
        assert!(panel.prepare_insert(999).is_none());
        // Attempted duplicate leaves draft for editing, without writing file.
        panel.activate();
        assert!(panel.append_typed("git status --short"));
        let before = fs::read(&panel.path).unwrap();
        assert!(panel.add_draft().is_err());
        assert_eq!(panel.draft, "git status --short");
        assert_eq!(fs::read(&panel.path).unwrap(), before);
        assert_eq!(panel.library.commands().len(), 1);
    }

    #[test]
    fn delete_requires_confirmation_and_rolls_back_if_atomic_save_fails() {
        let directory = tempfile::tempdir().unwrap();
        let mut panel = panel_at(&directory);
        panel.toggle();
        assert!(panel.append_typed("Get-Location"));
        panel.add_draft().unwrap();
        let before = fs::read(&panel.path).unwrap();
        assert!(matches!(panel.delete_clicked(1), Ok(DeleteAction::Armed)));
        assert_eq!(panel.pending_delete, Some(1));
        assert_eq!(fs::read(&panel.path).unwrap(), before);
        assert_eq!(panel.library.commands().len(), 1);
        // A failed rename restores memory and leaves the confirmed deletion armed.
        let blocker = directory.path().join("not-a-directory");
        fs::write(&blocker, "occupied").unwrap();
        let original_path = panel.path.clone();
        panel.path = blocker.join("commands.json");
        assert!(panel.delete_clicked(1).is_err());
        assert_eq!(panel.library.commands().len(), 1);
        assert_eq!(panel.pending_delete, Some(1));
        assert!(panel.feedback.as_ref().is_some_and(|f| f.error));
        assert_eq!(fs::read(&original_path).unwrap(), before);
        panel.path = original_path;
        assert!(
            matches!(panel.delete_clicked(1), Ok(DeleteAction::Deleted(entry)) if entry.command == "Get-Location")
        );
        assert_eq!(panel.pending_delete, None);
        assert!(panel.library.commands().is_empty());
        assert!(
            CommandLibrary::load(&panel.path)
                .unwrap()
                .commands()
                .is_empty()
        );
        assert!(panel.feedback.as_ref().is_some_and(|f| !f.error));
    }

    #[test]
    fn malformed_file_stays_read_only_and_is_never_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let config_path = directory.path().join("config.toml");
        let commands_path = directory.path().join("commands.json");
        let original = "{\"version\": 1, \"commands\": [ not valid";
        fs::write(&commands_path, original).unwrap();
        let mut panel = CommandPanel::new(&config_path);
        assert!(panel.storage_error.is_some());
        assert!(panel.toggle());
        assert!(panel.open && !panel.editing);
        assert!(!panel.append_typed("git status"));
        assert!(panel.paste_text("git status").is_err());
        assert!(!panel.backspace());
        assert_eq!(panel.cancel_draft(), None);
        assert!(panel.add_draft().is_err());
        assert!(panel.delete_clicked(1).is_err());
        assert_eq!(fs::read_to_string(&commands_path).unwrap(), original);
    }

    #[test]
    fn draft_limit_counts_characters_and_key_text_excludes_controls() {
        let directory = tempfile::tempdir().unwrap();
        let mut panel = panel_at(&directory);
        panel.toggle();
        let max = "命".repeat(MAX_COMMAND_CHARS);
        assert!(panel.paste_text(&max).is_ok());
        assert!(!panel.append_typed("x"));
        assert_eq!(panel.draft.chars().count(), MAX_COMMAND_CHARS);
        assert_eq!(printable_command_text("space", None).as_deref(), Some(" "));
        assert_eq!(
            printable_command_text("a", Some("你")).as_deref(),
            Some("你")
        );
        assert_eq!(printable_command_text("enter", None), None);
        assert_eq!(printable_command_text("a", Some("\r")), None);
    }
}
