//! SSH connection popover: saved endpoints, an editor for password/key login,
//! and a remote terminal attached to the active pane.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, FontWeight, Keystroke, MouseButton, ScrollHandle, div, prelude::*, px, rgb,
};

use crate::{
    Root, TitlebarHint, TitlebarHintView,
    commands::{TOGGLE_RIGHT, TOGGLE_TOP, printable_command_text},
    design::{
        BRAND_ORANGE, CANVAS_NIGHT_SOFT, CHROME_CONTROL_SIZE, COMMAND_INPUT, COMMAND_SURFACE_HOVER,
        CONTROL_OUTLINE, FONT_DISPLAY, FONT_MONO, HAIRLINE_ON_DARK, NIGHT_CONTROL_ACTIVE,
        ON_PRIMARY, ON_PRIMARY_MUTE, TEXT_MUTED_ON_DARK, chrome_control,
    },
    remote::{self, SshCredential},
};

const SSH_TOP: f32 = TOGGLE_TOP + (CHROME_CONTROL_SIZE + 8.0) * 3.0;
const PANEL_WIDTH: f32 = 396.0;
const PANEL_MAX_HEIGHT: f32 = 548.0;
const PANEL_BOTTOM_GAP: f32 = 16.0;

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

    fn append(&mut self, text: &str) -> bool {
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

    fn backspace(&mut self) -> bool {
        let field = self.focus;
        self.value_mut(field).pop().is_some()
    }

    fn set_key_mode(&mut self, key_mode: bool) {
        self.key_mode = key_mode;
        if key_mode && matches!(self.focus, SshField::Password) {
            self.focus = SshField::KeyPath;
        } else if !key_mode && matches!(self.focus, SshField::KeyPath | SshField::Passphrase) {
            self.focus = SshField::Password;
        }
    }

    fn next_field(&mut self, backward: bool) {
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
            scroll: ScrollHandle::new(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn close(&mut self) -> bool {
        self.form = None;
        self.delete_confirm = None;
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
    }

    fn cancel_form(&mut self) {
        self.form = None;
        self.notice = None;
        self.delete_confirm = None;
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
        Ok(credential)
    }

    fn find(&self, id: u64) -> Option<SshCredential> {
        self.credentials
            .iter()
            .find(|credential| credential.id == id)
            .cloned()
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
            .child(
                div()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ON_PRIMARY))
                    .child("SSH"),
            )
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
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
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
                    .justify_end()
                    .gap(px(8.0))
                    .h(px(58.0))
                    .px(px(14.0))
                    .border_t_1()
                    .border_color(rgb(HAIRLINE_ON_DARK))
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
            )
            .into_any_element()
    }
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
        if self.ssh_panel.close() {
            eprintln!("[rustshell:gpui:event] ssh_menu toggled open=false");
        } else {
            self.close_directory_menu();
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
        self.ssh_panel.start_new();
        cx.notify();
    }

    pub(crate) fn cancel_ssh_form(&mut self, cx: &mut Context<Self>) {
        self.ssh_panel.cancel_form();
        cx.notify();
    }

    pub(crate) fn focus_ssh_field(&mut self, field: SshField, cx: &mut Context<Self>) {
        if let Some(form) = self.ssh_panel.form.as_mut() {
            form.focus = field;
            cx.notify();
        }
    }

    pub(crate) fn set_ssh_key_mode(&mut self, key_mode: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.ssh_panel.form.as_mut() {
            form.set_key_mode(key_mode);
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
        match self.spawn_ssh_pane(credential.clone()) {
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
        match self.spawn_ssh_pane(credential.clone()) {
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
    ) -> bool {
        if !self.ssh_panel.is_open() {
            return false;
        }
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control;
        let alt = keystroke.modifiers.alt;
        let platform = keystroke.modifiers.platform;
        let plain_escape = key == "escape" && !ctrl && !alt && !platform;
        if self.ssh_panel.form.is_none() {
            if plain_escape {
                self.close_ssh_panel();
                cx.notify();
                return true;
            }
            return false;
        }
        if plain_escape {
            self.cancel_ssh_form(cx);
            return true;
        }
        if (key == "enter" || key == "return") && !ctrl && !alt && !platform {
            self.save_and_login_ssh(cx);
            return true;
        }
        if key == "tab" && !ctrl && !alt && !platform {
            if let Some(form) = self.ssh_panel.form.as_mut() {
                form.next_field(keystroke.modifiers.shift);
                cx.notify();
            }
            return true;
        }
        if key == "backspace" && !ctrl && !alt && !platform {
            if let Some(form) = self.ssh_panel.form.as_mut()
                && form.backspace()
            {
                cx.notify();
            }
            return true;
        }
        let primary_shortcut = (ctrl || platform) && !alt;
        if primary_shortcut && key == "v" {
            if let Some(form) = self.ssh_panel.form.as_mut() {
                let paste = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .and_then(|text| text.lines().next().map(str::to_owned));
                if let Some(text) = paste
                    && form.append(text.trim_end_matches('\r'))
                {
                    cx.notify();
                }
            }
            return true;
        }
        if primary_shortcut || (alt && !ctrl) {
            return true;
        }
        if let Some(text) = printable_command_text(&key, keystroke.key_char.as_deref())
            && let Some(form) = self.ssh_panel.form.as_mut()
            && form.append(&text)
        {
            cx.notify();
        }
        true
    }
}
