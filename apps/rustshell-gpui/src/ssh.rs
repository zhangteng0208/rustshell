//! SSH connection popover: saved endpoints, an editor for password/key login,
//! and a remote terminal attached to the active pane.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{
    AnyElement, Bounds, Context, EntityInputHandler, FontWeight, Keystroke, MouseButton, Pixels,
    ScrollHandle, UTF16Selection, Window, div, point, prelude::*, px, rgb,
};

use crate::{
    Root, TitlebarHint, TitlebarHintView,
    commands::{TOGGLE_RIGHT, TOGGLE_TOP, printable_command_text},
    design::{
        BRAND_ORANGE, CANVAS_NIGHT_SOFT, CHROME_CONTROL_SIZE, COMMAND_INPUT, COMMAND_SURFACE_HOVER,
        CONTROL_OUTLINE, FONT_DISPLAY, FONT_MONO, HAIRLINE_ON_DARK, NIGHT_CONTROL_ACTIVE,
        ON_PRIMARY, ON_PRIMARY_MUTE, TEXT_MUTED_ON_DARK, chrome_control, chrome_ssh_glyph,
    },
    remote::{self, SshCredential},
};

const SSH_TOP: f32 = TOGGLE_TOP + (CHROME_CONTROL_SIZE + 8.0) * 4.0;
const PANEL_WIDTH: f32 = 396.0;
const PANEL_MAX_HEIGHT: f32 = 548.0;
const PANEL_BOTTOM_GAP: f32 = 16.0;
const PASTE_MENU_WIDTH: f32 = 132.0;
const PASTE_MENU_HEIGHT: f32 = 36.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SshField {
    Name,
    Host,
    Port,
    Username,
    Password,
    KeyPath,
    Passphrase,
}

impl SshField {
    fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Host => "host",
            Self::Port => "port",
            Self::Username => "username",
            Self::Password => "password",
            Self::KeyPath => "key_path",
            Self::Passphrase => "passphrase",
        }
    }

    fn is_secret(self) -> bool {
        matches!(self, Self::Password | Self::Passphrase)
    }

    fn max_chars(self) -> usize {
        match self {
            Self::Name => 80,
            Self::Host => 255,
            Self::Port => 5,
            Self::Username => 128,
            Self::Password | Self::Passphrase => 4096,
            Self::KeyPath => 1024,
        }
    }
}

#[derive(Debug)]
struct SshComposition {
    field: SshField,
    original: String,
}

#[derive(Debug)]
struct SshForm {
    name: String,
    host: String,
    port: String,
    username: String,
    password: String,
    key_path: String,
    passphrase: String,
    key_mode: bool,
    focus: SshField,
    composition: Option<SshComposition>,
}

impl SshForm {
    fn new() -> Self {
        Self {
            name: String::new(),
            host: String::new(),
            port: "22".to_owned(),
            username: String::new(),
            password: String::new(),
            key_path: String::new(),
            passphrase: String::new(),
            key_mode: false,
            focus: SshField::Host,
            composition: None,
        }
    }

    fn value(&self, field: SshField) -> &str {
        match field {
            SshField::Name => &self.name,
            SshField::Host => &self.host,
            SshField::Port => &self.port,
            SshField::Username => &self.username,
            SshField::Password => &self.password,
            SshField::KeyPath => &self.key_path,
            SshField::Passphrase => &self.passphrase,
        }
    }

    fn value_mut(&mut self, field: SshField) -> &mut String {
        match field {
            SshField::Name => &mut self.name,
            SshField::Host => &mut self.host,
            SshField::Port => &mut self.port,
            SshField::Username => &mut self.username,
            SshField::Password => &mut self.password,
            SshField::KeyPath => &mut self.key_path,
            SshField::Passphrase => &mut self.passphrase,
        }
    }

    fn discard_composition(&mut self) {
        if let Some(composition) = self.composition.take() {
            *self.value_mut(composition.field) = composition.original;
        }
    }

    /// Keep provisional IME text separate from committed input so replacing,
    /// committing, or cancelling it never leaks romanization into a field.
    fn set_composition(&mut self, text: &str) -> bool {
        if text.is_empty() {
            self.discard_composition();
            return true;
        }
        if text.chars().any(char::is_control) {
            return false;
        }
        let field = self.focus;
        let original = match self.composition.take() {
            Some(composition) if composition.field == field => composition.original,
            Some(composition) => {
                *self.value_mut(composition.field) = composition.original;
                self.value(field).to_owned()
            }
            None => self.value(field).to_owned(),
        };
        if original.chars().count() + text.chars().count() > field.max_chars() {
            *self.value_mut(field) = original;
            return false;
        }
        let mut preview = original.clone();
        preview.push_str(text);
        *self.value_mut(field) = preview;
        self.composition = Some(SshComposition { field, original });
        true
    }

    fn commit_composition(&mut self, text: &str) -> Result<usize, &'static str> {
        let field = self.focus;
        if let Some(composition) = self.composition.take() {
            *self.value_mut(composition.field) = composition.original;
            if composition.field != field {
                return Err("输入目标已改变");
            }
        }
        if text.is_empty() {
            return Ok(0);
        }
        if text.chars().any(char::is_control) {
            return Err("仅支持单行文本");
        }
        if self.value(field).chars().count() + text.chars().count() > field.max_chars() {
            return Err("已达到字符上限");
        }
        self.value_mut(field).push_str(text);
        Ok(text.chars().count())
    }

    fn composition_range_utf16(&self) -> Option<Range<usize>> {
        let composition = self.composition.as_ref()?;
        Some(
            composition.original.encode_utf16().count()
                ..self.value(self.focus).encode_utf16().count(),
        )
    }

    fn append(&mut self, text: &str) -> bool {
        self.discard_composition();
        if text.is_empty() || text.chars().any(char::is_control) {
            return false;
        }
        let field = self.focus;
        let current = self.value_mut(field);
        if current.chars().count() + text.chars().count() > field.max_chars() {
            return false;
        }
        current.push_str(text);
        true
    }

    /// Clipboard line endings are framing, not part of a single-line field.
    /// Keep all other characters (including spaces in a password) unchanged.
    fn paste(&mut self, text: &str) -> Result<usize, String> {
        self.discard_composition();
        let candidate = text.trim_matches(['\r', '\n']);
        if candidate.is_empty() {
            return Err("剪贴板中没有可粘贴的文本".to_owned());
        }
        if candidate.chars().any(char::is_control) {
            return Err("仅支持单行文本；多行内容未粘贴".to_owned());
        }
        let chars = candidate.chars().count();
        let limit = self.focus.max_chars();
        if self.value(self.focus).chars().count() + chars > limit {
            return Err(format!("内容过长，最多 {limit} 个字符"));
        }
        if !self.append(candidate) {
            return Err("粘贴内容无效".to_owned());
        }
        Ok(chars)
    }

    fn backspace(&mut self) -> bool {
        if let Some(composition) = self.composition.take() {
            *self.value_mut(composition.field) = composition.original;
            return true;
        }
        let field = self.focus;
        self.value_mut(field).pop().is_some()
    }

    fn set_key_mode(&mut self, key_mode: bool) {
        self.discard_composition();
        self.key_mode = key_mode;
        if key_mode && matches!(self.focus, SshField::Password) {
            self.focus = SshField::KeyPath;
        } else if !key_mode && matches!(self.focus, SshField::KeyPath | SshField::Passphrase) {
            self.focus = SshField::Password;
        }
    }

    fn next_field(&mut self, backward: bool) {
        self.discard_composition();
        let fields = if self.key_mode {
            &[
                SshField::Name,
                SshField::Host,
                SshField::Port,
                SshField::Username,
                SshField::KeyPath,
                SshField::Passphrase,
            ][..]
        } else {
            &[
                SshField::Name,
                SshField::Host,
                SshField::Port,
                SshField::Username,
                SshField::Password,
            ][..]
        };
        let current = fields
            .iter()
            .position(|field| *field == self.focus)
            .unwrap_or(0);
        let next = if backward {
            (current + fields.len() - 1) % fields.len()
        } else {
            (current + 1) % fields.len()
        };
        self.focus = fields[next];
    }
}

#[derive(Debug)]
struct SshNotice {
    text: String,
    error: bool,
}

#[derive(Debug, Clone, Copy)]
struct SshPasteMenu {
    x: f32,
    y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SshKeyAction {
    /// The panel used this key and it must not reach the terminal or GPUI.
    Handled,
    /// The saved-connection list leaves terminal shortcuts available.
    Continue,
    /// A printable field key goes through WM_CHAR and the native IME handlers.
    Input,
}

/// Popover state. Credentials are loaded only in memory from the protected
/// file beside the active configuration; the plaintext secret is never kept
/// here after it has been encrypted for OpenSSH's askpass helper.
pub(crate) struct SshPanel {
    open: bool,
    credentials: Vec<SshCredential>,
    store_path: PathBuf,
    form: Option<SshForm>,
    notice: Option<SshNotice>,
    delete_confirm: Option<u64>,
    paste_menu: Option<SshPasteMenu>,
    scroll: ScrollHandle,
}

impl SshPanel {
    pub(crate) fn new(config_path: &Path) -> Self {
        Self {
            open: false,
            credentials: Vec::new(),
            store_path: remote::credential_store_path(config_path),
            form: None,
            notice: None,
            delete_confirm: None,
            paste_menu: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn close(&mut self) -> bool {
        self.form = None;
        self.delete_confirm = None;
        self.paste_menu = None;
        self.notice = None;
        if self.open {
            self.open = false;
            self.scroll = ScrollHandle::new();
            true
        } else {
            false
        }
    }

    fn open(&mut self) {
        self.open = true;
        self.form = None;
        self.delete_confirm = None;
        self.paste_menu = None;
        self.notice = None;
        self.scroll = ScrollHandle::new();
        match remote::load_credentials(&self.store_path) {
            Ok(credentials) => {
                let first_run = credentials.is_empty();
                self.credentials = credentials;
                if first_run {
                    self.form = Some(SshForm::new());
                }
            }
            Err(error) => {
                self.credentials.clear();
                self.set_error(format!("读取已保存连接失败：{error}"));
            }
        }
    }

    fn set_error(&mut self, text: String) {
        self.notice = Some(SshNotice { text, error: true });
    }

    fn set_notice(&mut self, text: String) {
        self.notice = Some(SshNotice { text, error: false });
    }

    fn start_new(&mut self) {
        self.form = Some(SshForm::new());
        self.notice = None;
        self.delete_confirm = None;
        self.paste_menu = None;
    }

    fn cancel_form(&mut self) {
        self.form = None;
        self.notice = None;
        self.delete_confirm = None;
        self.paste_menu = None;
    }

    fn submit(&mut self) -> Result<SshCredential, String> {
        let Some(form) = self.form.as_ref() else {
            return Err("没有正在编辑的连接".to_owned());
        };
        let next_id = self
            .credentials
            .iter()
            .map(|credential| credential.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| "连接编号已用尽".to_owned())?;
        let secret = if form.key_mode {
            &form.passphrase
        } else {
            &form.password
        };
        let credential = remote::make_credential(
            next_id,
            &form.name,
            &form.host,
            &form.port,
            &form.username,
            if form.key_mode { &form.key_path } else { "" },
            secret,
        )
        .map_err(|error| error.to_string())?;
        self.credentials.push(credential.clone());
        if let Err(error) = remote::save_credentials(&self.store_path, &self.credentials) {
            self.credentials.pop();
            return Err(format!("保存连接失败：{error}"));
        }
        self.form = None;
        self.notice = None;
        self.paste_menu = None;
        Ok(credential)
    }

    fn find(&self, id: u64) -> Option<SshCredential> {
        self.credentials
            .iter()
            .find(|credential| credential.id == id)
            .cloned()
    }

    fn paste_text(&mut self, text: Option<&str>) -> Result<usize, String> {
        self.paste_menu = None;
        let Some(form) = self.form.as_mut() else {
            return Err("没有正在编辑的连接".to_owned());
        };
        let field = form.focus;
        let result = match text {
            Some(text) => form.paste(text),
            None => Err("剪贴板中没有可粘贴的文本".to_owned()),
        };
        match &result {
            Ok(chars) => {
                self.notice = None;
                eprintln!(
                    "[rustshell:gpui:event] ssh_form pasted field={} chars={chars}",
                    field.name()
                );
            }
            Err(error) => {
                self.set_error(format!("粘贴失败 · {error}"));
                eprintln!(
                    "[rustshell:gpui:event] ssh_form paste_rejected field={} error={error}",
                    field.name()
                );
            }
        }
        result
    }

    fn show_paste_menu(
        &mut self,
        field: SshField,
        cursor_x: f32,
        cursor_y: f32,
        panel_width: f32,
        panel_height: f32,
        viewport_width: f32,
    ) -> bool {
        let Some(form) = self.form.as_mut() else {
            return false;
        };
        form.focus = field;
        let panel_left = viewport_width - TOGGLE_RIGHT - panel_width;
        let x = (cursor_x - panel_left + 2.0)
            .clamp(8.0, (panel_width - PASTE_MENU_WIDTH - 8.0).max(8.0));
        let y = (cursor_y - SSH_TOP + 2.0)
            .clamp(8.0, (panel_height - PASTE_MENU_HEIGHT - 8.0).max(8.0));
        self.paste_menu = Some(SshPasteMenu { x, y });
        true
    }

    fn dismiss_paste_menu(&mut self) -> bool {
        self.paste_menu.take().is_some()
    }

    fn arm_delete(&mut self, id: u64) -> bool {
        if self.delete_confirm == Some(id) {
            self.delete_confirm = None;
            true
        } else {
            self.delete_confirm = Some(id);
            false
        }
    }

    fn remove(&mut self, id: u64) -> Result<Option<SshCredential>, String> {
        let Some(index) = self
            .credentials
            .iter()
            .position(|credential| credential.id == id)
        else {
            return Ok(None);
        };
        let removed = self.credentials.remove(index);
        if let Err(error) = remote::save_credentials(&self.store_path, &self.credentials) {
            self.credentials.insert(index, removed);
            return Err(format!("移除连接失败：{error}"));
        }
        Ok(Some(removed))
    }

    fn metrics(&self, viewport_width: f32, content_height: f32) -> (f32, f32) {
        let width = PANEL_WIDTH.min((viewport_width - TOGGLE_RIGHT - 8.0).max(264.0));
        let available = (content_height - SSH_TOP - PANEL_BOTTOM_GAP).max(180.0);
        (width, PANEL_MAX_HEIGHT.min(available))
    }

    pub(crate) fn contains_point(
        &self,
        x: f32,
        y: f32,
        viewport_width: f32,
        content_height: f32,
    ) -> bool {
        if !self.open {
            return false;
        }
        let (width, height) = self.metrics(viewport_width, content_height);
        let right = viewport_width - TOGGLE_RIGHT;
        x >= right - width && x <= right && y >= SSH_TOP && y <= SSH_TOP + height
    }

    /// Same circular outline/hover/pressed treatment as the command and
    /// directory triggers. The menu below is this button's expanded state.
    pub(crate) fn render_trigger(&self, cx: &mut Context<Root>) -> AnyElement {
        let hint = TitlebarHint::ssh_menu(self.open);
        chrome_control("ssh-menu-trigger")
            .debug_selector(|| "ssh-menu-trigger".into())
            .absolute()
            .top(px(TOGGLE_TOP
                + CHROME_CONTROL_SIZE
                + 8.0
                + CHROME_CONTROL_SIZE
                + 8.0))
            .right(px(TOGGLE_RIGHT))
            .tooltip(move |_, cx| TitlebarHintView::into_any_view(hint.clone(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.toggle_ssh_panel(cx);
                }),
            )
            .child(chrome_ssh_glyph())
            .into_any_element()
    }

    pub(crate) fn render_panel(
        &self,
        viewport_width: f32,
        content_height: f32,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        if !self.open {
            return None;
        }
        let (width, height) = self.metrics(viewport_width, content_height);
        let panel = div()
            .id("ssh-menu")
            .debug_selector(|| "ssh-menu".into())
            .absolute()
            .top(px(SSH_TOP))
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
                    root.dismiss_ssh_paste_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.dismiss_ssh_paste_menu(cx);
                }),
            )
            .child(render_header(self.form.is_some()));
        let panel = if let Some(form) = &self.form {
            panel.child(self.render_form(form, width, cx))
        } else {
            panel.child(self.render_list(cx))
        };
        let panel = if let Some(notice) = &self.notice {
            panel.child(render_notice(&notice.text, notice.error))
        } else {
            panel
        };
        let panel = if let Some(menu) = self.paste_menu {
            panel.child(render_paste_menu(menu, cx))
        } else {
            panel
        };
        Some(panel.into_any_element())
    }

    fn render_list(&self, cx: &mut Context<Root>) -> AnyElement {
        let mut list = div()
            .id("ssh-saved-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(10.0));
        if self.credentials.is_empty() {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .w_full()
                    .py(px(24.0))
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .child("还没有保存的连接"),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(11.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child("使用密码或私钥添加一个 SSH 主机"),
                    ),
            );
        }
        for credential in &self.credentials {
            list = list.child(self.render_saved_row(credential, cx));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(list)
            .child(render_footer_button(
                "新建连接",
                "＋",
                "ssh-new-connection",
                cx,
                |root, cx| root.start_new_ssh_form(cx),
            ))
            .into_any_element()
    }

    fn render_saved_row(&self, credential: &SshCredential, cx: &mut Context<Root>) -> AnyElement {
        let id = credential.id;
        let confirming = self.delete_confirm == Some(id);
        let endpoint = format!(
            "{}@{}:{}",
            credential.username, credential.host, credential.port
        );
        div()
            .id(("ssh-saved-", id))
            .debug_selector(move || format!("ssh-saved-{id}"))
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(9.0))
            .w_full()
            .min_h(px(56.0))
            .px(px(10.0))
            .py(px(8.0))
            .mt(px(2.0))
            .rounded(px(9.0))
            .border_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(COMMAND_INPUT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
            .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, _, _, cx| {
                    cx.stop_propagation();
                    root.login_saved_ssh(id, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(32.0))
                    .h(px(32.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rgb(BRAND_ORANGE))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(BRAND_ORANGE))
                    .child("SSH"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(12.5))
                            .line_height(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .child(credential.name.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .line_height(px(15.0))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child(endpoint),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgb(HAIRLINE_ON_DARK))
                    .font_family(FONT_DISPLAY)
                    .text_size(px(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ON_PRIMARY_MUTE))
                    .child(credential.auth_label()),
            )
            .child(
                div()
                    .id(("ssh-delete-", id))
                    .debug_selector(move || format!("ssh-delete-{id}"))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
                    .active(|style| style.bg(rgb(BRAND_ORANGE)))
                    .font_family(FONT_DISPLAY)
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if confirming {
                        BRAND_ORANGE
                    } else {
                        TEXT_MUTED_ON_DARK
                    }))
                    .child(if confirming { "确认移除" } else { "移除" })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |root, _, _, cx| {
                            cx.stop_propagation();
                            root.delete_ssh_credential(id, cx);
                        }),
                    ),
            )
            .into_any_element()
    }

    fn render_form(&self, form: &SshForm, width: f32, cx: &mut Context<Root>) -> AnyElement {
        let body = div()
            .id("ssh-form")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(9.0))
            .px(px(14.0))
            .py(px(12.0))
            .overflow_y_scroll()
            .child(render_labeled_input(
                "连接名称（可选）",
                form,
                SshField::Name,
                "例如：生产服务器",
                width,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .w_full()
                    .child(div().flex_1().min_w(px(0.0)).child(render_labeled_input(
                        "主机",
                        form,
                        SshField::Host,
                        "主机名或 IP",
                        width,
                        cx,
                    )))
                    .child(div().w(px(68.0)).flex_none().child(render_labeled_input(
                        "端口",
                        form,
                        SshField::Port,
                        "22",
                        width,
                        cx,
                    ))),
            )
            .child(render_labeled_input(
                "用户名",
                form,
                SshField::Username,
                "登录用户",
                width,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(4.0))
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .child("认证方式"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .w_full()
                            .h(px(34.0))
                            .child(render_auth_choice("密码", !form.key_mode, false, cx))
                            .child(render_auth_choice("密钥", form.key_mode, true, cx)),
                    ),
            );
        let body = if form.key_mode {
            body.child(render_labeled_input(
                "私钥文件",
                form,
                SshField::KeyPath,
                "例如 C:\\Users\\you\\.ssh\\id_ed25519",
                width,
                cx,
            ))
            .child(render_labeled_input(
                "私钥口令（可留空）",
                form,
                SshField::Passphrase,
                "没有口令时留空",
                width,
                cx,
            ))
        } else {
            body.child(render_labeled_input(
                "密码",
                form,
                SshField::Password,
                "输入登录密码",
                width,
                cx,
            ))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .h(px(58.0))
                    .px(px(14.0))
                    .border_t_1()
                    .border_color(rgb(HAIRLINE_ON_DARK))
                    .child(
                        div()
                            .flex_none()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(9.5))
                            .text_color(rgb(TEXT_MUTED_ON_DARK))
                            .whitespace_nowrap()
                            .child(if width >= 320.0 {
                                "Ctrl+V / 右键粘贴"
                            } else {
                                "Ctrl+V 粘贴"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(8.0))
                            .child(render_text_button(
                                if self.credentials.is_empty() {
                                    "取消"
                                } else {
                                    "返回"
                                },
                                "ssh-form-cancel",
                                cx,
                                |root, cx| root.cancel_ssh_form(cx),
                            ))
                            .child(render_primary_button(
                                "保存并登录",
                                "ssh-form-save",
                                cx,
                                |root, cx| root.save_and_login_ssh(cx),
                            )),
                    ),
            )
            .into_any_element()
    }
}

fn render_paste_menu(menu: SshPasteMenu, cx: &mut Context<Root>) -> AnyElement {
    div()
        .id("ssh-paste-menu")
        .debug_selector(|| "ssh-paste-menu".into())
        .absolute()
        .left(px(menu.x))
        .top(px(menu.y))
        .w(px(PASTE_MENU_WIDTH))
        .h(px(PASTE_MENU_HEIGHT))
        .p(px(3.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(rgb(CONTROL_OUTLINE))
        .bg(rgb(COMMAND_SURFACE_HOVER))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("ssh-paste-action")
                .debug_selector(|| "ssh-paste-action".into())
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px(px(8.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
                .active(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
                .font_family(FONT_DISPLAY)
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ON_PRIMARY))
                .child("粘贴")
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("Ctrl+V"),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|root, _, _, cx| {
                        cx.stop_propagation();
                        root.paste_ssh_clipboard(cx);
                    }),
                ),
        )
        .into_any_element()
}

fn render_header(editing: bool) -> gpui::Div {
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
                .font_family(FONT_MONO)
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(BRAND_ORANGE))
                .child("SSH"),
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
                        .child("SSH 连接"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(9.0))
                        .line_height(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .whitespace_nowrap()
                        .child(if editing {
                            "NEW CONNECTION  /  PASSWORD OR KEY"
                        } else {
                            "SAVED CONNECTIONS  /  OPENSSH"
                        }),
                ),
        )
}

fn render_labeled_input(
    label: &'static str,
    form: &SshForm,
    field: SshField,
    placeholder: &'static str,
    panel_width: f32,
    cx: &mut Context<Root>,
) -> AnyElement {
    let focused = form.focus == field;
    let value = form.value(field);
    let shown = if value.is_empty() {
        placeholder.to_owned()
    } else if field.is_secret() {
        "•".repeat(value.chars().count().min((panel_width / 7.0) as usize))
    } else {
        value.to_owned()
    };
    let value_color = if value.is_empty() {
        TEXT_MUTED_ON_DARK
    } else {
        ON_PRIMARY_MUTE
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT_MUTED_ON_DARK))
                .child(label),
        )
        .child(
            div()
                .id(match field {
                    SshField::Name => "ssh-input-name",
                    SshField::Host => "ssh-input-host",
                    SshField::Port => "ssh-input-port",
                    SshField::Username => "ssh-input-username",
                    SshField::Password => "ssh-input-password",
                    SshField::KeyPath => "ssh-input-key-path",
                    SshField::Passphrase => "ssh-input-passphrase",
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .w_full()
                .h(px(34.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(if focused {
                    BRAND_ORANGE
                } else {
                    HAIRLINE_ON_DARK
                }))
                .bg(rgb(COMMAND_INPUT))
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |root, _, _, cx| {
                        cx.stop_propagation();
                        root.focus_ssh_field(field, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |root, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let viewport = window.viewport_size();
                        let workspace_height = f32::from(viewport.height) - root.chrome_height();
                        let local_y = f32::from(event.position.y) - root.chrome_height();
                        root.show_ssh_paste_menu(
                            field,
                            f32::from(event.position.x),
                            local_y,
                            f32::from(viewport.width),
                            workspace_height,
                            cx,
                        );
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(rgb(value_color))
                        .child(shown),
                )
                .when(focused, |element| {
                    element.child(
                        div()
                            .flex_none()
                            .w(px(1.0))
                            .h(px(14.0))
                            .bg(rgb(BRAND_ORANGE)),
                    )
                }),
        )
        .into_any_element()
}

fn render_auth_choice(
    label: &'static str,
    selected: bool,
    key_mode: bool,
    cx: &mut Context<Root>,
) -> AnyElement {
    div()
        .id(if key_mode {
            "ssh-auth-key"
        } else {
            "ssh-auth-password"
        })
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h_full()
        .rounded(px(7.0))
        .border_1()
        .border_color(rgb(if selected {
            BRAND_ORANGE
        } else {
            HAIRLINE_ON_DARK
        }))
        .bg(rgb(if selected {
            NIGHT_CONTROL_ACTIVE
        } else {
            COMMAND_INPUT
        }))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
        .font_family(FONT_DISPLAY)
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if selected {
            ON_PRIMARY
        } else {
            TEXT_MUTED_ON_DARK
        }))
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                root.set_ssh_key_mode(key_mode, cx);
            }),
        )
        .into_any_element()
}

fn render_notice(text: &str, error: bool) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w_full()
        .min_h(px(36.0))
        .px(px(14.0))
        .py(px(7.0))
        .border_t_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(COMMAND_INPUT))
        .font_family(FONT_DISPLAY)
        .text_size(px(10.5))
        .line_height(px(15.0))
        .text_color(rgb(if error { BRAND_ORANGE } else { ON_PRIMARY_MUTE }))
        .child(text.to_owned())
}

fn render_text_button(
    label: &'static str,
    id: &'static str,
    cx: &mut Context<Root>,
    action: impl Fn(&mut Root, &mut Context<Root>) + 'static,
) -> AnyElement {
    let action = std::rc::Rc::new(action);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(14.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(COMMAND_INPUT))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
        .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
        .font_family(FONT_DISPLAY)
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ON_PRIMARY_MUTE))
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                action(root, cx);
            }),
        )
        .into_any_element()
}

fn render_primary_button(
    label: &'static str,
    id: &'static str,
    cx: &mut Context<Root>,
    action: impl Fn(&mut Root, &mut Context<Root>) + 'static,
) -> AnyElement {
    let action = std::rc::Rc::new(action);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(16.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(BRAND_ORANGE))
        .bg(rgb(BRAND_ORANGE))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0xff8a36)))
        .active(|style| style.bg(rgb(0xd9620d)))
        .font_family(FONT_DISPLAY)
        .text_size(px(11.5))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(CANVAS_NIGHT_SOFT))
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                action(root, cx);
            }),
        )
        .into_any_element()
}

fn render_footer_button(
    label: &'static str,
    glyph: &'static str,
    id: &'static str,
    cx: &mut Context<Root>,
    action: impl Fn(&mut Root, &mut Context<Root>) + 'static,
) -> AnyElement {
    let action = std::rc::Rc::new(action);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .gap(px(8.0))
        .w_full()
        .h(px(42.0))
        .border_t_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(COMMAND_INPUT))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
        .active(|style| style.bg(rgb(NIGHT_CONTROL_ACTIVE)))
        .font_family(FONT_DISPLAY)
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(BRAND_ORANGE))
        .child(glyph)
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                action(root, cx);
            }),
        )
        .into_any_element()
}

impl Root {
    pub(crate) fn toggle_ssh_panel(&mut self, cx: &mut Context<Self>) {
        self.cancel_terminal_composition("ssh_menu");
        if self.ssh_panel.close() {
            eprintln!("[rustshell:gpui:event] ssh_menu toggled open=false");
        } else {
            self.close_directory_menu();
            self.close_docker_panel();
            self.command_panel.leave_editor();
            self.ssh_panel.open();
            eprintln!("[rustshell:gpui:event] ssh_menu toggled open=true");
        }
        cx.notify();
    }

    pub(crate) fn close_ssh_panel(&mut self) {
        if self.ssh_panel.close() {
            eprintln!("[rustshell:gpui:event] ssh_menu toggled open=false");
        }
    }

    pub(crate) fn start_new_ssh_form(&mut self, cx: &mut Context<Self>) {
        self.cancel_terminal_composition("ssh_form");
        self.ssh_panel.start_new();
        cx.notify();
    }

    pub(crate) fn cancel_ssh_form(&mut self, cx: &mut Context<Self>) {
        self.ssh_panel.cancel_form();
        cx.notify();
    }

    pub(crate) fn focus_ssh_field(&mut self, field: SshField, cx: &mut Context<Self>) {
        self.ssh_panel.paste_menu = None;
        if let Some(form) = self.ssh_panel.form.as_mut() {
            form.discard_composition();
            form.focus = field;
            cx.notify();
        }
    }

    pub(crate) fn set_ssh_key_mode(&mut self, key_mode: bool, cx: &mut Context<Self>) {
        self.ssh_panel.paste_menu = None;
        if let Some(form) = self.ssh_panel.form.as_mut() {
            form.set_key_mode(key_mode);
            cx.notify();
        }
    }

    pub(crate) fn paste_ssh_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.ssh_panel.form.is_none() {
            return;
        }
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        let _ = self.ssh_panel.paste_text(text.as_deref());
        cx.notify();
    }

    pub(crate) fn show_ssh_paste_menu(
        &mut self,
        field: SshField,
        cursor_x: f32,
        cursor_y: f32,
        viewport_width: f32,
        content_height: f32,
        cx: &mut Context<Self>,
    ) {
        let (width, height) = self.ssh_panel.metrics(viewport_width, content_height);
        self.cancel_terminal_composition("ssh_form");
        if self
            .ssh_panel
            .show_paste_menu(field, cursor_x, cursor_y, width, height, viewport_width)
        {
            eprintln!(
                "[rustshell:gpui:event] ssh_form paste_menu opened field={}",
                field.name()
            );
            cx.notify();
        }
    }

    pub(crate) fn dismiss_ssh_paste_menu(&mut self, cx: &mut Context<Self>) {
        if self.ssh_panel.dismiss_paste_menu() {
            eprintln!("[rustshell:gpui:event] ssh_form paste_menu opened=false");
            cx.notify();
        }
    }

    fn ssh_credential_spawn_error(&mut self, credential: &SshCredential, error: String) {
        let message = format!("{} · {error}", credential.endpoint());
        self.ssh_panel.set_error(message.clone());
        eprintln!(
            "[rustshell:gpui:event] ssh_login endpoint={} ok=false error={}",
            credential.endpoint(),
            error.replace(['\r', '\n'], " ")
        );
    }

    pub(crate) fn login_saved_ssh(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(credential) = self.ssh_panel.find(id) else {
            self.ssh_panel.set_error("这条连接已不存在".to_owned());
            cx.notify();
            return;
        };
        match self.spawn_ssh_pane(credential.clone(), cx) {
            Ok(pane) => {
                self.close_ssh_panel();
                eprintln!(
                    "[rustshell:gpui:event] ssh_login pane={pane} endpoint={} ok=true",
                    credential.endpoint()
                );
            }
            Err(error) => self.ssh_credential_spawn_error(&credential, error),
        }
        cx.notify();
    }

    pub(crate) fn save_and_login_ssh(&mut self, cx: &mut Context<Self>) {
        let credential = match self.ssh_panel.submit() {
            Ok(credential) => credential,
            Err(error) => {
                self.ssh_panel.set_error(error.clone());
                eprintln!(
                    "[rustshell:gpui:event] ssh_credential save_ok=false error={}",
                    error.replace(['\r', '\n'], " ")
                );
                cx.notify();
                return;
            }
        };
        eprintln!(
            "[rustshell:gpui:event] ssh_credential saved id={} auth={}",
            credential.id,
            credential.auth_label()
        );
        match self.spawn_ssh_pane(credential.clone(), cx) {
            Ok(pane) => {
                self.close_ssh_panel();
                eprintln!(
                    "[rustshell:gpui:event] ssh_login pane={pane} endpoint={} ok=true",
                    credential.endpoint()
                );
            }
            Err(error) => self.ssh_credential_spawn_error(&credential, error),
        }
        cx.notify();
    }

    pub(crate) fn delete_ssh_credential(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.ssh_panel.arm_delete(id) {
            eprintln!("[rustshell:gpui:event] ssh_credential delete_armed id={id}");
            cx.notify();
            return;
        }
        match self.ssh_panel.remove(id) {
            Ok(Some(removed)) => {
                self.ssh_panel
                    .set_notice(format!("已移除 {}", removed.name));
                eprintln!(
                    "[rustshell:gpui:event] ssh_credential removed id={id} remaining={}",
                    self.ssh_panel.credentials.len()
                );
            }
            Ok(None) => {}
            Err(error) => {
                self.ssh_panel.set_error(error.clone());
                eprintln!(
                    "[rustshell:gpui:event] ssh_credential remove_ok=false id={id} error={}",
                    error.replace(['\r', '\n'], " ")
                );
            }
        }
        cx.notify();
    }

    /// Returns true while the SSH popover owns the keyboard. List mode only
    /// consumes Escape so terminal shortcuts remain usable until an editor or
    /// a saved connection is selected.
    pub(crate) fn on_ssh_panel_key(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<Self>,
    ) -> SshKeyAction {
        if !self.ssh_panel.is_open() {
            return SshKeyAction::Continue;
        }
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control;
        let alt = keystroke.modifiers.alt;
        let platform = keystroke.modifiers.platform;
        let plain_escape = key == "escape" && !ctrl && !alt && !platform;
        if plain_escape && self.ssh_panel.dismiss_paste_menu() {
            eprintln!("[rustshell:gpui:event] ssh_form paste_menu opened=false");
            cx.notify();
            return SshKeyAction::Handled;
        }
        if self.ssh_panel.form.is_none() {
            if plain_escape {
                self.close_ssh_panel();
                cx.notify();
                return SshKeyAction::Handled;
            }
            return SshKeyAction::Continue;
        }
        self.ssh_panel.paste_menu = None;
        if plain_escape {
            self.cancel_ssh_form(cx);
            return SshKeyAction::Handled;
        }
        if (key == "enter" || key == "return") && !ctrl && !alt && !platform {
            self.save_and_login_ssh(cx);
            return SshKeyAction::Handled;
        }
        if key == "tab" && !ctrl && !alt && !platform {
            if let Some(form) = self.ssh_panel.form.as_mut() {
                form.next_field(keystroke.modifiers.shift);
                cx.notify();
            }
            return SshKeyAction::Handled;
        }
        if key == "backspace" && !ctrl && !alt && !platform {
            let changed = self.ssh_panel.form.as_mut().is_some_and(SshForm::backspace);
            if changed {
                self.ssh_panel.notice = None;
                cx.notify();
            }
            return SshKeyAction::Handled;
        }
        let primary_shortcut = (ctrl || platform) && !alt;
        if primary_shortcut && key == "v" {
            self.paste_ssh_clipboard(cx);
            return SshKeyAction::Handled;
        }
        if key == "insert" && keystroke.modifiers.shift && !ctrl && !alt && !platform {
            self.paste_ssh_clipboard(cx);
            return SshKeyAction::Handled;
        }
        if primary_shortcut || (alt && !ctrl) {
            return SshKeyAction::Handled;
        }
        if printable_command_text(&key, keystroke.key_char.as_deref()).is_some() {
            return SshKeyAction::Input;
        }
        SshKeyAction::Handled
    }
}

impl EntityInputHandler for Root {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let Some(form) = self.ssh_panel.form.as_ref() else {
            return self.terminal_ime.text_for_range(range, adjusted_range);
        };
        let units: Vec<u16> = form.value(form.focus).encode_utf16().collect();
        if range.start > range.end || range.end > units.len() {
            return None;
        }
        adjusted_range.replace(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if let Some(form) = self.ssh_panel.form.as_ref() {
            let end = form.value(form.focus).encode_utf16().count();
            return Some(UTF16Selection {
                range: end..end,
                reversed: false,
            });
        }
        self.active_pane().pty.as_ref()?;
        let end = self
            .terminal_ime
            .marked_range_utf16()
            .map_or(0, |range| range.end);
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if let Some(form) = self.ssh_panel.form.as_ref() {
            form.composition_range_utf16()
        } else {
            self.terminal_ime.marked_range_utf16()
        }
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.ssh_panel.form.is_some() {
            if let Some(form) = self.ssh_panel.form.as_mut()
                && form.composition.take().is_some()
            {
                cx.notify();
            }
        } else if self.cancel_terminal_composition("unmark") {
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.ssh_panel.form.as_mut() else {
            let pane = self.tabs.active().workspace.active();
            let (text, from_composition) = self.terminal_ime.finish(pane, text);
            if text.is_empty() {
                if from_composition {
                    eprintln!(
                        "[rustshell:gpui:event] terminal_ime cancelled pane={pane} reason=empty_commit"
                    );
                }
                cx.notify();
                return;
            }
            let chars = text.chars().count();
            let bytes = text.len();
            let written = self.write_pty(text.as_bytes());
            eprintln!(
                "[rustshell:gpui:event] terminal_text committed pane={pane} chars={chars} bytes={bytes} from_composition={from_composition} written={written}"
            );
            cx.notify();
            return;
        };
        let field = form.focus;
        match form.commit_composition(text) {
            Ok(chars) => {
                if chars > 0 {
                    self.ssh_panel.notice = None;
                    eprintln!(
                        "[rustshell:gpui:event] ssh_form text_input field={} chars={chars}",
                        field.name()
                    );
                }
            }
            Err(error) => {
                self.ssh_panel.set_error(format!("输入失败 · {error}"));
                eprintln!(
                    "[rustshell:gpui:event] ssh_form text_rejected field={} error={error}",
                    field.name()
                );
            }
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.ssh_panel.form.as_mut() else {
            let pane = self.tabs.active().workspace.active();
            if let Some(chars) = self.terminal_ime.set_composition(pane, new_text) {
                eprintln!(
                    "[rustshell:gpui:event] terminal_ime composition pane={pane} chars={chars} utf16={}",
                    new_text.encode_utf16().count()
                );
            } else {
                eprintln!(
                    "[rustshell:gpui:event] terminal_ime cancelled pane={pane} reason=empty_preedit"
                );
            }
            cx.notify();
            return;
        };
        let field = form.focus;
        if form.set_composition(new_text) {
            self.ssh_panel.notice = None;
        } else {
            self.ssh_panel
                .set_error("输入失败 · 已达到字符上限".to_string());
        }
        eprintln!(
            "[rustshell:gpui:event] ssh_form composition field={} chars={}",
            field.name(),
            new_text.chars().count()
        );
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(form) = self.ssh_panel.form.as_ref() {
            let row = match form.focus {
                SshField::Name => 0.0,
                SshField::Host | SshField::Port => 1.0,
                SshField::Username => 2.0,
                SshField::Password | SshField::KeyPath => 4.0,
                SshField::Passphrase => 5.0,
            };
            let viewport_width = f32::from(window.viewport_size().width);
            let panel_left = viewport_width - TOGGLE_RIGHT - PANEL_WIDTH;
            let prefix = form
                .value(form.focus)
                .encode_utf16()
                .take(range_utf16.start)
                .count()
                .min(44) as f32;
            let x = element_bounds.left() + px(panel_left + 24.0 + prefix * 6.8);
            let y = element_bounds.top()
                + px(self.chrome_height() + SSH_TOP + 62.0 + 12.0 + row * 61.0 + 18.0);
            Some(Bounds::from_corners(
                point(x, y),
                point(x + px(1.0), y + px(16.0)),
            ))
        } else {
            let caret = self.terminal_ime.caret()?;
            let x = element_bounds.left() + px(caret.x);
            let y = element_bounds.top() + px(caret.y);
            Some(Bounds::from_corners(
                point(x, y),
                point(x + px(1.0), y + px(caret.height)),
            ))
        }
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_mode_moves_focus_into_visible_fields_and_tab_wraps() {
        let mut form = SshForm::new();
        assert_eq!(form.focus, SshField::Host);
        form.focus = SshField::Password;
        form.set_key_mode(true);
        assert_eq!(form.focus, SshField::KeyPath);
        form.next_field(false);
        assert_eq!(form.focus, SshField::Passphrase);
        form.next_field(false);
        assert_eq!(form.focus, SshField::Name);
        form.next_field(true);
        assert_eq!(form.focus, SshField::Passphrase);
        form.set_key_mode(false);
        assert_eq!(form.focus, SshField::Password);
    }

    #[test]
    fn form_rejects_control_text_without_changing_entered_value() {
        let mut form = SshForm::new();
        form.focus = SshField::Name;
        assert!(form.append("本地"));
        assert!(!form.append("line\r\nbreak"));
        assert!(!form.append(""));
        assert_eq!(form.value(SshField::Name), "本地");
        assert!(form.backspace());
        assert_eq!(form.value(SshField::Name), "本");
        assert!(form.backspace());
        assert_eq!(form.value(SshField::Name), "");
        assert!(!form.backspace());
    }

    #[test]
    fn composition_previews_and_commits_unicode_without_leaking_pending_input() {
        let mut form = SshForm::new();
        form.focus = SshField::Name;
        assert!(form.append("现有"));
        assert!(form.set_composition("sheng'chan"));
        assert_eq!(form.value(SshField::Name), "现有sheng'chan");
        assert_eq!(form.composition_range_utf16(), Some(2..12));

        assert!(form.set_composition("生产"));
        assert_eq!(form.value(SshField::Name), "现有生产");
        assert_eq!(form.composition_range_utf16(), Some(2..4));
        assert_eq!(form.commit_composition("生产"), Ok(2));
        assert_eq!(form.value(SshField::Name), "现有生产");
        assert_eq!(form.composition_range_utf16(), None);

        assert!(form.set_composition("huan"));
        assert_eq!(form.commit_composition(""), Ok(0));
        assert_eq!(form.value(SshField::Name), "现有生产");

        assert!(form.set_composition("ce'shi"));
        form.discard_composition();
        assert_eq!(form.value(SshField::Name), "现有生产");

        assert!(form.set_composition("ce'shi"));
        form.set_key_mode(true);
        assert_eq!(form.value(SshField::Name), "现有生产");
        assert_eq!(form.composition_range_utf16(), None);
    }

    #[test]
    fn composition_never_publishes_invalid_text_or_exceeds_field_limit() {
        let mut form = SshForm::new();
        form.focus = SshField::Name;
        assert!(form.append("ab"));
        assert!(!form.set_composition("bad\nime"));
        assert_eq!(form.value(SshField::Name), "ab");
        let excess = "字".repeat(SshField::Name.max_chars());
        assert!(!form.set_composition(&excess));
        assert_eq!(form.value(SshField::Name), "ab");
        assert_eq!(form.composition_range_utf16(), None);
        assert!(form.commit_composition("字").is_ok());
        assert_eq!(form.value(SshField::Name), "ab字");
        assert!(form.commit_composition("\r\n").is_err());
        assert_eq!(form.value(SshField::Name), "ab字");
    }

    #[test]
    fn paste_accepts_trailing_line_endings_and_preserves_spaces() {
        let mut form = SshForm::new();
        form.focus = SshField::Name;
        assert_eq!(form.paste("生产服务器\r\n"), Ok(5));
        assert_eq!(form.value(SshField::Name), "生产服务器");

        form.focus = SshField::Password;
        let password = " p@ss word!# ";
        assert_eq!(form.paste(&format!("{password}\r\n")), Ok(password.len()));
        assert_eq!(form.value(SshField::Password), password);
    }

    #[test]
    fn paste_rejects_empty_multiline_and_oversized_text_without_changes() {
        let mut form = SshForm::new();
        form.paste("example.com").unwrap();
        let original = form.value(SshField::Host).to_owned();
        for invalid in [
            "",
            "\r\n",
            "example.com\nother",
            "example.com\t",
            "bad\0host",
        ] {
            assert!(form.paste(invalid).is_err());
            assert_eq!(form.value(SshField::Host), original);
        }
        assert!(form.paste(&"a".repeat(SshField::Host.max_chars())).is_err());
        assert_eq!(form.value(SshField::Host), original);
        form.focus = SshField::Port;
        assert_eq!(form.paste("22\r\n"), Ok(2));
        assert!(form.paste("222").is_err());
        assert_eq!(form.value(SshField::Port), "2222");
    }

    #[test]
    fn paste_menu_follows_the_field_and_stays_inside_the_panel() {
        let mut panel = SshPanel::new(Path::new("unused.toml"));
        assert!(!panel.show_paste_menu(SshField::Host, 850.0, 390.0, 396.0, 548.0, 1136.0));

        panel.start_new();
        assert!(panel.show_paste_menu(SshField::Password, 100.0, -500.0, 396.0, 548.0, 1136.0));
        let menu = panel.paste_menu.as_ref().unwrap();
        assert_eq!((menu.x, menu.y), (8.0, 8.0));
        assert_eq!(panel.form.as_ref().unwrap().focus, SshField::Password);

        assert!(panel.show_paste_menu(SshField::Host, 5000.0, 5000.0, 396.0, 548.0, 1136.0));
        let menu = panel.paste_menu.as_ref().unwrap();
        assert_eq!((menu.x, menu.y), (256.0, 504.0));
        assert_eq!(panel.form.as_ref().unwrap().focus, SshField::Host);

        assert!(panel.dismiss_paste_menu());
        assert!(!panel.dismiss_paste_menu());
        assert!(panel.show_paste_menu(SshField::KeyPath, 850.0, 390.0, 396.0, 548.0, 1136.0));
        panel.cancel_form();
        assert!(panel.paste_menu.is_none());
    }
}
