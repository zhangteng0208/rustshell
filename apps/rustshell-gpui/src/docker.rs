//! Docker container popover for the active terminal.
//!
//! Availability and container queries run off the UI thread. A local pane uses
//! the local Docker CLI; an SSH pane uses the same saved credential and askpass
//! transport as its terminal and file tree. The trigger is only exposed while
//! Docker is detected on the active shell's host. Viewing logs writes an
//! ordinary `docker logs` command into that host's active shell, so output and
//! errors stay visible and the user keeps normal terminal control.

use std::{
    env,
    ffi::OsString,
    io,
    path::PathBuf,
    process::{Command, Output},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use gpui::{AnyElement, Context, FontWeight, MouseButton, ScrollHandle, div, prelude::*, px, rgb};
use serde_json::Value;

use crate::{
    Root, TitlebarHint, TitlebarHintView,
    commands::{TOGGLE_RIGHT, TOGGLE_TOP},
    design::{
        BRAND_ORANGE, CANVAS_NIGHT_SOFT, CHROME_CONTROL_SIZE, COMMAND_INPUT, COMMAND_SURFACE,
        COMMAND_SURFACE_HOVER, CONTROL_OUTLINE, FONT_DISPLAY, FONT_MONO, HAIRLINE_ON_DARK,
        ON_PRIMARY, ON_PRIMARY_MUTE, TEXT_MUTED_ON_DARK, chrome_control, chrome_docker_glyph,
    },
    directory::fit_middle,
    panes::PaneId,
    remote::{self, RemoteContext},
};

/// The fourth circular trigger, directly below SSH.
pub(crate) const DOCKER_TOP: f32 = TOGGLE_TOP + (CHROME_CONTROL_SIZE + 8.0) * 3.0;
const PANEL_TOP: f32 = TOGGLE_TOP + (CHROME_CONTROL_SIZE + 8.0) * 4.0;
const PANEL_WIDTH: f32 = 416.0;
const PANEL_MAX_HEIGHT: f32 = 520.0;
const PANEL_MIN_HEIGHT: f32 = 216.0;
const PANEL_BOTTOM_GAP: f32 = 16.0;
const HEADER_HEIGHT: f32 = 62.0;
const SOURCE_HEIGHT: f32 = 38.0;
const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const LIST_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

const REMOTE_VERSION: &str = "docker --version";
const REMOTE_CONTAINERS: &str = "docker ps -a --no-trunc --format \"{{json .}}\"";
const LOG_TAIL_LINES: usize = 200;

/// The host whose Docker daemon the button represents. A native local pane
/// shares `Local`; each managed SSH pane has its own saved connection context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DockerTarget {
    Local,
    Remote {
        pane: PaneId,
        context: RemoteContext,
    },
}

impl DockerTarget {
    fn log_fields(&self) -> String {
        match self {
            Self::Local => "source=local".to_owned(),
            Self::Remote { pane, context } => format!(
                "source=remote pane={pane} endpoint={}",
                context.credential.endpoint()
            ),
        }
    }

    fn display_label(&self) -> String {
        match self {
            Self::Local => "本机 Docker Engine".to_owned(),
            Self::Remote { context, .. } => {
                format!("SSH · {}", context.credential.endpoint())
            }
        }
    }

    fn header_subtitle(&self) -> &'static str {
        match self {
            Self::Local => "LOCAL ENGINE  /  CONTAINERS",
            Self::Remote { .. } => "SSH SERVER  /  CONTAINERS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DockerContainer {
    /// Full container ID as reported by `docker ps --no-trunc`.
    id: String,
    name: String,
    image: String,
    state: String,
}

impl DockerContainer {
    fn is_running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }

    fn status_label(&self) -> String {
        match self.state.to_ascii_lowercase().as_str() {
            "running" => "运行中".to_owned(),
            "exited" | "dead" => "已停止".to_owned(),
            "paused" => "已暂停".to_owned(),
            "restarting" => "重启中".to_owned(),
            "created" => "已创建".to_owned(),
            "removing" => "移除中".to_owned(),
            "" => "未知".to_owned(),
            _ => self.state.clone(),
        }
    }
}

enum DockerContent {
    Loading,
    Ready(Vec<DockerContainer>),
    Error(String),
}

enum DockerEvent {
    Detection {
        request: u64,
        target: DockerTarget,
        result: Result<String, String>,
    },
    Containers {
        request: u64,
        target: DockerTarget,
        result: Result<Vec<DockerContainer>, String>,
    },
}

pub(crate) struct DockerPanel {
    open: bool,
    available: bool,
    tracked: Option<DockerTarget>,
    content: DockerContent,
    scroll: ScrollHandle,
    sender: mpsc::Sender<DockerEvent>,
    receiver: Receiver<DockerEvent>,
    detection_request: u64,
    listing_request: u64,
}

impl DockerPanel {
    pub(crate) fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            open: false,
            available: false,
            tracked: None,
            content: DockerContent::Loading,
            scroll: ScrollHandle::new(),
            sender,
            receiver,
            detection_request: 0,
            listing_request: 0,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    fn is_available(&self) -> bool {
        self.available && self.tracked.is_some()
    }

    pub(crate) fn close(&mut self) -> bool {
        self.listing_request = self.listing_request.wrapping_add(1);
        self.content = DockerContent::Loading;
        self.scroll = ScrollHandle::new();
        if self.open {
            self.open = false;
            true
        } else {
            false
        }
    }

    /// Keep the trigger anchored to the active terminal host. A context change
    /// hides the old button immediately and starts a fresh non-blocking probe.
    pub(crate) fn sync_target(&mut self, next: Option<DockerTarget>) -> bool {
        if next == self.tracked {
            return false;
        }
        if self.close() {
            eprintln!(
                "[rustshell:gpui:event] docker_menu toggled open=false reason=context_changed"
            );
        }
        self.available = false;
        self.tracked = next.clone();
        self.detection_request = self.detection_request.wrapping_add(1);
        if let Some(target) = next {
            self.start_detection(target, self.detection_request);
        }
        true
    }

    fn start_detection(&self, target: DockerTarget, request: u64) {
        let sender = self.sender.clone();
        let job_target = target.clone();
        let spawned = thread::Builder::new()
            .name("rustshell-docker-probe".to_owned())
            .spawn(move || {
                let result = docker_version(&job_target);
                let _ = sender.send(DockerEvent::Detection {
                    request,
                    target: job_target,
                    result,
                });
            });
        if let Err(error) = spawned {
            eprintln!(
                "[rustshell:gpui:event] docker_probe {} available=false error=worker_spawn_failed:{error}",
                target.log_fields()
            );
        }
    }

    fn start_listing(&mut self) {
        self.listing_request = self.listing_request.wrapping_add(1);
        let request = self.listing_request;
        self.content = DockerContent::Loading;
        self.scroll = ScrollHandle::new();
        let Some(target) = self.tracked.clone() else {
            return;
        };
        let sender = self.sender.clone();
        let job_target = target.clone();
        let spawned = thread::Builder::new()
            .name("rustshell-docker-containers".to_owned())
            .spawn(move || {
                let result = fetch_containers(&job_target);
                let _ = sender.send(DockerEvent::Containers {
                    request,
                    target: job_target,
                    result,
                });
            });
        if let Err(error) = spawned {
            let message = format!("启动容器查询失败：{error}");
            eprintln!(
                "[rustshell:gpui:event] docker_containers failed {} error={message}",
                target.log_fields()
            );
            self.content = DockerContent::Error(message);
        }
    }

    /// Open or dismiss the container panel. The caller has already enforced
    /// mutual exclusion with the other command-area popovers.
    pub(crate) fn toggle(&mut self) -> bool {
        if !self.is_available() {
            return false;
        }
        let Some(target) = self.tracked.clone() else {
            return false;
        };
        if self.open {
            self.close();
            eprintln!(
                "[rustshell:gpui:event] docker_menu toggled open=false {}",
                target.log_fields()
            );
            return true;
        }
        self.open = true;
        self.start_listing();
        eprintln!(
            "[rustshell:gpui:event] docker_menu toggled open=true {}",
            target.log_fields()
        );
        true
    }

    pub(crate) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                DockerEvent::Detection {
                    request,
                    target,
                    result,
                } => {
                    if request != self.detection_request || self.tracked.as_ref() != Some(&target) {
                        continue;
                    }
                    self.available = result.is_ok();
                    match result {
                        Ok(version) => eprintln!(
                            "[rustshell:gpui:event] docker_probe {} available=true version={}",
                            target.log_fields(),
                            compact_message(&version, 120)
                        ),
                        Err(error) => eprintln!(
                            "[rustshell:gpui:event] docker_probe {} available=false error={}",
                            target.log_fields(),
                            compact_message(&error, 180)
                        ),
                    }
                    changed = true;
                }
                DockerEvent::Containers {
                    request,
                    target,
                    result,
                } => {
                    if request != self.listing_request
                        || !self.open
                        || self.tracked.as_ref() != Some(&target)
                    {
                        continue;
                    }
                    self.scroll = ScrollHandle::new();
                    match result {
                        Ok(containers) => {
                            let running = containers
                                .iter()
                                .filter(|container| container.is_running())
                                .count();
                            eprintln!(
                                "[rustshell:gpui:event] docker_containers loaded {} count={} running={running}",
                                target.log_fields(),
                                containers.len()
                            );
                            self.content = DockerContent::Ready(containers);
                        }
                        Err(error) => {
                            eprintln!(
                                "[rustshell:gpui:event] docker_containers failed {} error={}",
                                target.log_fields(),
                                compact_message(&error, 220)
                            );
                            self.content = DockerContent::Error(error);
                        }
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    fn desired_height(&self) -> f32 {
        match &self.content {
            DockerContent::Loading => PANEL_MIN_HEIGHT,
            DockerContent::Error(_) => 264.0,
            DockerContent::Ready(containers) => {
                let rows = containers.len() as f32;
                (HEADER_HEIGHT + SOURCE_HEIGHT + 20.0 + rows * 64.0)
                    .clamp(PANEL_MIN_HEIGHT, PANEL_MAX_HEIGHT)
            }
        }
    }

    fn metrics(&self, viewport_width: f32, content_height: f32) -> (f32, f32) {
        let width = PANEL_WIDTH.min((viewport_width - TOGGLE_RIGHT - 8.0).max(284.0));
        let available = (content_height - PANEL_TOP - PANEL_BOTTOM_GAP).max(180.0);
        (width, self.desired_height().min(available))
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
        x >= right - width && x <= right && y >= PANEL_TOP && y <= PANEL_TOP + height
    }

    pub(crate) fn render_trigger(&self, cx: &mut Context<Root>) -> Option<AnyElement> {
        if !self.is_available() {
            return None;
        }
        let hint = TitlebarHint::docker_menu(self.open);
        Some(
            chrome_control("docker-menu-trigger")
                .debug_selector(|| "docker-menu-trigger".into())
                .absolute()
                .top(px(DOCKER_TOP))
                .right(px(TOGGLE_RIGHT))
                .tooltip(move |_, cx| TitlebarHintView::into_any_view(hint.clone(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|root, _, _, cx| {
                        cx.stop_propagation();
                        root.toggle_docker_panel(cx);
                    }),
                )
                .child(chrome_docker_glyph(ON_PRIMARY))
                .into_any_element(),
        )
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
        let target = self.tracked.as_ref()?;
        let (width, height) = self.metrics(viewport_width, content_height);
        Some(
            div()
                .id("docker-menu")
                .debug_selector(|| "docker-menu".into())
                .absolute()
                .top(px(PANEL_TOP))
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
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .child(render_header(target.header_subtitle()))
                .child(self.render_source(target))
                .child(self.render_content(cx))
                .into_any_element(),
        )
    }

    fn render_source(&self, target: &DockerTarget) -> AnyElement {
        let count = match &self.content {
            DockerContent::Ready(containers) => {
                let running = containers
                    .iter()
                    .filter(|container| container.is_running())
                    .count();
                Some(format!("{} 容器 · {} 运行中", containers.len(), running))
            }
            _ => None,
        };
        let label = fit_middle(
            &target.display_label(),
            if count.is_some() { 34 } else { 50 },
        );
        let mut bar = div()
            .id("docker-source")
            .debug_selector(|| "docker-source".into())
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(8.0))
            .h(px(SOURCE_HEIGHT))
            .px(px(14.0))
            .border_b_1()
            .border_color(rgb(HAIRLINE_ON_DARK))
            .bg(rgb(COMMAND_INPUT))
            .child(
                div()
                    .flex_none()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(999.0))
                    .bg(rgb(BRAND_ORANGE)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .font_family(FONT_MONO)
                    .text_size(px(11.5))
                    .line_height(px(16.0))
                    .text_color(rgb(ON_PRIMARY_MUTE))
                    .whitespace_nowrap()
                    .child(label),
            );
        if let Some(count) = count {
            bar = bar.child(
                div()
                    .flex_none()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(10.5))
                    .text_color(rgb(TEXT_MUTED_ON_DARK))
                    .whitespace_nowrap()
                    .child(count),
            );
        }
        bar.into_any_element()
    }

    fn render_content(&self, cx: &mut Context<Root>) -> AnyElement {
        match &self.content {
            DockerContent::Loading => div()
                .id("docker-status")
                .debug_selector(|| "docker-status".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .items_center()
                .justify_center()
                .gap(px(9.0))
                .child(chrome_docker_glyph(BRAND_ORANGE))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ON_PRIMARY))
                        .child("正在读取 Docker 容器…"),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("docker ps -a"),
                )
                .into_any_element(),
            DockerContent::Error(error) => div()
                .id("docker-error")
                .debug_selector(|| "docker-error".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .justify_center()
                .gap(px(8.0))
                .px(px(20.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(BRAND_ORANGE))
                        .child("读取容器失败"),
                )
                .child(
                    div()
                        .w_full()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(rgb(ON_PRIMARY_MUTE))
                        .child(compact_display_message(error, 260)),
                )
                .child(
                    div()
                        .w_full()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(10.5))
                        .line_height(px(16.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("请检查 Docker 服务或当前用户的访问权限；关闭后重新打开可重试。"),
                )
                .into_any_element(),
            DockerContent::Ready(containers) if containers.is_empty() => div()
                .id("docker-empty")
                .debug_selector(|| "docker-empty".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(chrome_docker_glyph(TEXT_MUTED_ON_DARK))
                .child(
                    div()
                        .mt(px(3.0))
                        .font_family(FONT_DISPLAY)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ON_PRIMARY))
                        .child("没有可显示的容器"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(11.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("Docker 已就绪，容器列表为空"),
                )
                .into_any_element(),
            DockerContent::Ready(containers) => {
                let mut list = div()
                    .id("docker-containers-list")
                    .debug_selector(|| "docker-containers-list".into())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .gap(px(6.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(10.0));
                for (index, container) in containers.iter().enumerate() {
                    list = list.child(render_container_row(index, container, cx));
                }
                list.into_any_element()
            }
        }
    }
}

impl Root {
    fn active_docker_target(&self) -> Option<DockerTarget> {
        let pane = self.active_pane();
        if pane.exit_status.is_some() || pane.pty.is_none() {
            return None;
        }
        Some(match &pane.remote {
            Some(context) => DockerTarget::Remote {
                pane: pane.id,
                context: context.clone(),
            },
            None => DockerTarget::Local,
        })
    }

    /// Track the focused pane's host and drain async probe/image results.
    pub(crate) fn poll_docker_menu(&mut self) -> bool {
        let target = self.active_docker_target();
        let mut changed = self.docker_panel.sync_target(target);
        changed |= self.docker_panel.poll();
        changed
    }

    pub(crate) fn toggle_docker_panel(&mut self, cx: &mut Context<Self>) {
        self.cancel_terminal_composition("docker_menu");
        if self.docker_panel.is_open() {
            self.close_docker_panel();
            cx.notify();
            return;
        }
        if !self.docker_panel.is_available() {
            return;
        }
        self.close_directory_menu();
        self.close_ssh_panel();
        self.command_panel.leave_editor();
        if self.docker_panel.toggle() {
            cx.notify();
        }
    }

    pub(crate) fn close_docker_panel(&mut self) {
        if self.docker_panel.close() {
            eprintln!("[rustshell:gpui:event] docker_menu toggled open=false");
        }
    }

    /// Send the log viewer to the same local or SSH shell that supplied the
    /// list. The row only carries a validated Docker ID; nothing from the
    /// remote output is interpreted as shell syntax.
    pub(crate) fn view_docker_container_logs(
        &mut self,
        container_id: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.docker_panel.tracked.clone() else {
            return;
        };
        if !self.docker_panel.is_open() || self.active_docker_target().as_ref() != Some(&target) {
            eprintln!(
                "[rustshell:gpui:event] docker_logs ignored reason=context_changed {}",
                target.log_fields()
            );
            self.close_docker_panel();
            cx.notify();
            return;
        }
        let Some(command) = container_logs_command(container_id) else {
            eprintln!(
                "[rustshell:gpui:event] docker_logs ignored reason=invalid_container_id {}",
                target.log_fields()
            );
            return;
        };
        let pane = self.active_pane().id;
        self.cancel_terminal_composition("docker_logs");
        let written = self.write_pty(command.as_bytes());
        self.close_docker_panel();
        eprintln!(
            "[rustshell:gpui:event] docker_logs requested {} pane={pane} container={container_id} command=docker logs --tail {LOG_TAIL_LINES} written={written}",
            target.log_fields()
        );
        cx.notify();
    }
}

fn valid_container_id(id: &str) -> bool {
    (12..=64).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// A portable command for the active shell, including its terminating CR.
fn container_logs_command(container_id: &str) -> Option<String> {
    valid_container_id(container_id)
        .then(|| format!("docker logs --tail {LOG_TAIL_LINES} {container_id}\r"))
}

fn render_header(subtitle: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(10.0))
        .h(px(HEADER_HEIGHT))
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
                .child(chrome_docker_glyph(BRAND_ORANGE)),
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
                        .child("Docker 容器"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(9.0))
                        .line_height(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .whitespace_nowrap()
                        .child(subtitle),
                ),
        )
}

fn render_container_row(
    index: usize,
    container: &DockerContainer,
    cx: &mut Context<Root>,
) -> AnyElement {
    let name = fit_middle(
        &container.name,
        if container.is_running() { 24 } else { 26 },
    );
    let image = fit_middle(
        if container.image.is_empty() {
            "<unknown>"
        } else {
            &container.image
        },
        46,
    );
    let running = container.is_running();
    let status = fit_middle(&container.status_label(), 10);
    let clicked_id = container.id.clone();
    let mut title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_w(px(0.0))
        .w_full()
        .child(
            div()
                .min_w(px(0.0))
                .font_family(FONT_MONO)
                .text_size(px(12.5))
                .line_height(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ON_PRIMARY))
                .whitespace_nowrap()
                .child(name),
        );
    let badge = div()
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(20.0))
        .px(px(7.0))
        .rounded(px(999.0))
        .border_1()
        .border_color(rgb(if running {
            BRAND_ORANGE
        } else {
            CONTROL_OUTLINE
        }))
        .bg(rgb(if running {
            COMMAND_SURFACE_HOVER
        } else {
            COMMAND_INPUT
        }))
        .font_family(FONT_DISPLAY)
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if running {
            BRAND_ORANGE
        } else {
            ON_PRIMARY_MUTE
        }))
        .child(status);
    title = title.child(badge);
    div()
        .id(("docker-container", index))
        .debug_selector(move || format!("docker-container-{index}"))
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(10.0))
        .w_full()
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(COMMAND_SURFACE))
        .hover(|style| style.bg(rgb(COMMAND_SURFACE_HOVER)))
        .active(|style| style.bg(rgb(COMMAND_INPUT)))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                root.view_docker_container_logs(&clicked_id, cx);
            }),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .justify_center()
                .w(px(30.0))
                .h(px(30.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(rgb(HAIRLINE_ON_DARK))
                .bg(rgb(COMMAND_INPUT))
                .child(chrome_docker_glyph(if running {
                    BRAND_ORANGE
                } else {
                    ON_PRIMARY_MUTE
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(title)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .line_height(px(14.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .whitespace_nowrap()
                        .child(image),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .justify_center()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(BRAND_ORANGE))
                .bg(rgb(COMMAND_INPUT))
                .font_family(FONT_DISPLAY)
                .text_size(px(10.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(BRAND_ORANGE))
                .whitespace_nowrap()
                .child("查看日志"),
        )
        .into_any_element()
}

fn local_docker_program() -> OsString {
    if let Some(program) = env::var_os("RUSTSHELL_DOCKER_PROGRAM")
        && !program.is_empty()
    {
        return program;
    }
    #[cfg(windows)]
    if let Some(program_files) = env::var_os("ProgramFiles") {
        let bundled = PathBuf::from(program_files)
            .join("Docker")
            .join("Docker")
            .join("resources")
            .join("bin")
            .join("docker.exe");
        if bundled.is_file() {
            return bundled.into_os_string();
        }
    }
    OsString::from("docker")
}

fn run_local_docker(args: &[&str], timeout: Duration) -> io::Result<Output> {
    let mut command = Command::new(local_docker_program());
    command.args(args);
    remote::capture_command(command, timeout, MAX_OUTPUT)
}

fn run_docker_command(
    target: &DockerTarget,
    local_args: &[&str],
    remote_command: &str,
    timeout: Duration,
) -> io::Result<Output> {
    match target {
        DockerTarget::Local => run_local_docker(local_args, timeout),
        DockerTarget::Remote { context, .. } => {
            remote::run_remote_command(context, remote_command, timeout, MAX_OUTPUT)
        }
    }
}

fn successful_text(output: Output, action: &str) -> Result<String, String> {
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.as_ref()
    } else if !stdout.trim().is_empty() {
        stdout.as_ref()
    } else {
        ""
    };
    if detail.is_empty() {
        let code = output
            .status
            .code()
            .map_or_else(|| "未知".to_owned(), |code| code.to_string());
        Err(format!("{action}失败（退出码 {code}）"))
    } else {
        Err(format!("{action}失败：{}", compact_message(detail, 260)))
    }
}

fn compact_message(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let mut fitted: String = collapsed
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        fitted.push('…');
        fitted
    }
}

/// Detect a usable Docker CLI without requiring the daemon to be running.
/// Daemon/authorization failures happen on open and stay visible in the panel.
fn docker_version(target: &DockerTarget) -> Result<String, String> {
    let output = run_docker_command(target, &["--version"], REMOTE_VERSION, PROBE_TIMEOUT)
        .map_err(|error| format!("检测 Docker 失败：{error}"))?;
    let text = successful_text(output, "检测 Docker")?;
    let version = text.trim().lines().next().unwrap_or("").trim();
    if version.is_empty() {
        Err("检测 Docker 失败：没有版本信息".to_owned())
    } else {
        Ok(version.to_owned())
    }
}

fn fetch_containers(target: &DockerTarget) -> Result<Vec<DockerContainer>, String> {
    let output = run_docker_command(
        target,
        &["ps", "-a", "--no-trunc", "--format", "{{json .}}"],
        REMOTE_CONTAINERS,
        LIST_TIMEOUT,
    )
    .map_err(|error| format!("执行 docker ps 失败：{error}"))?;
    let containers = successful_text(output, "读取容器列表")?;
    parse_containers(&containers)
}

fn json_string(object: &serde_json::Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned()
}

fn parse_containers(text: &str) -> Result<Vec<DockerContainer>, String> {
    let mut containers = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|_| format!("无法识别 Docker 容器列表（第 {} 行）", index + 1))?;
        let Some(object) = value.as_object() else {
            return Err(format!("无法识别 Docker 容器列表（第 {} 行）", index + 1));
        };
        let id = json_string(object, "ID");
        if !valid_container_id(&id) {
            return Err(format!("容器记录缺少有效 ID（第 {} 行）", index + 1));
        }
        let names = json_string(object, "Names");
        let name = names
            .split(',')
            .map(|name| name.trim().trim_start_matches('/'))
            .find(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| id.chars().take(12).collect());
        let image = json_string(object, "Image");
        containers.push(DockerContainer {
            id,
            name,
            image: if image.is_empty() {
                "<unknown>".to_owned()
            } else {
                image
            },
            state: json_string(object, "State"),
        });
    }
    Ok(containers)
}

fn compact_display_message(error: &str, max_chars: usize) -> String {
    compact_message(error, max_chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(seed: &str) -> String {
        let mut id = seed.to_owned();
        while id.len() < 64 {
            id.push('0');
        }
        id
    }

    fn container(state: &str) -> DockerContainer {
        DockerContainer {
            id: id("abcdef012345"),
            name: "cache".to_owned(),
            image: "redis:8".to_owned(),
            state: state.to_owned(),
        }
    }

    #[test]
    fn parses_running_and_stopped_containers_from_one_ps_output() {
        let rows = [
            serde_json::json!({
                "ID": id("111111111111"),
                "Names": "ai-platform",
                "Image": "ai-platform:prod",
                "State": "running",
                "Status": "Up 2 hours",
            })
            .to_string(),
            serde_json::json!({
                "ID": id("222222222222"),
                "Names": "/old-job,old-job-alias",
                "Image": "busybox:latest",
                "State": "exited",
                "Status": "Exited (0) 3 hours ago",
            })
            .to_string(),
            serde_json::json!({
                "ID": id("333333333333"),
                "Names": "paused-job",
                "Image": "postgres:16",
                "State": "paused",
            })
            .to_string(),
        ]
        .join("\r\n");
        let containers = parse_containers(&rows).unwrap();
        assert_eq!(containers.len(), 3);
        assert_eq!(containers[0].id, id("111111111111"));
        assert_eq!(containers[0].name, "ai-platform");
        assert_eq!(containers[0].image, "ai-platform:prod");
        assert!(containers[0].is_running());
        assert_eq!(containers[0].status_label(), "运行中");
        assert_eq!(containers[1].name, "old-job");
        assert_eq!(containers[1].image, "busybox:latest");
        assert!(!containers[1].is_running());
        assert_eq!(containers[1].status_label(), "已停止");
        assert_eq!(containers[2].status_label(), "已暂停");

        let fallback = parse_containers(
            &serde_json::json!({"ID": id("abcd1234"), "Names": "", "State": "created"}).to_string(),
        )
        .unwrap();
        assert_eq!(fallback[0].name, "abcd12340000");
        assert_eq!(fallback[0].image, "<unknown>");
        assert_eq!(fallback[0].status_label(), "已创建");
        assert!(parse_containers(" \r\n").unwrap().is_empty());
    }

    #[test]
    fn rejects_malformed_rows_and_ids_that_are_not_plain_hex() {
        assert!(parse_containers("not json").is_err());
        assert!(parse_containers("[]").is_err());
        assert!(parse_containers("{}").is_err());
        for bad in [
            "hex".to_owned(),
            "abcdef01234".to_owned(),
            format!("{};id", id("abcdef012345")),
            format!("{} --help", id("abcdef012345")),
            format!("sha256:{}", id("abcdef012345")),
            "g".repeat(64),
            "a".repeat(65),
        ] {
            let row = serde_json::json!({"ID": bad, "Names": "bad", "State": "running"});
            assert!(parse_containers(&row.to_string()).is_err());
        }
        let valid = serde_json::json!({
            "ID": id("ABCDEF012345"),
            "Names": "upper",
            "Image": "redis:8",
            "State": "RUNNING",
        });
        assert!(parse_containers(&valid.to_string()).unwrap()[0].is_running());
    }

    #[test]
    fn logs_command_only_interpolates_a_validated_id_and_ends_with_carriage_return() {
        let full_id = id("abcdef012345");
        let expected = format!("docker logs --tail 200 {full_id}\r");
        assert_eq!(
            container_logs_command(&full_id).as_deref(),
            Some(expected.as_str())
        );
        assert!(container_logs_command(&full_id.to_ascii_uppercase()).is_some());

        for bad in [
            String::new(),
            "abcdef012345".chars().take(11).collect(),
            format!("{full_id};id"),
            format!("{full_id}\nwhoami"),
            format!("{full_id} | id"),
            format!("--name {full_id}"),
            "$(id)".to_owned(),
            "g".repeat(64),
            "a".repeat(65),
        ] {
            assert_eq!(
                container_logs_command(&bad),
                None,
                "unexpected command for {bad:?}"
            );
        }
    }

    #[test]
    fn status_labels_distinguish_non_running_states() {
        for (state, label) in [
            ("running", "运行中"),
            ("exited", "已停止"),
            ("dead", "已停止"),
            ("paused", "已暂停"),
            ("restarting", "重启中"),
            ("created", "已创建"),
            ("removing", "移除中"),
            ("", "未知"),
            ("custom", "custom"),
        ] {
            assert_eq!(container(state).status_label(), label);
        }
        assert!(!container("exited").is_running());
    }

    #[test]
    fn messages_are_compacted_to_one_bounded_line() {
        let message = "line one\r\n\tline two   line three";
        assert_eq!(compact_message(message, 80), "line one line two line three");
        let shortened = compact_message("abcdefghij", 6);
        assert_eq!(shortened, "abcde…");
        assert_eq!(shortened.chars().count(), 6);
    }

    #[test]
    fn visibility_and_layout_follow_the_active_host_and_open_state() {
        let mut panel = DockerPanel::new();
        assert!(!panel.is_available());
        assert!(!panel.contains_point(1000.0, 300.0, 1120.0, 650.0));

        panel.tracked = Some(DockerTarget::Local);
        panel.available = true;
        assert!(panel.is_available());
        panel.open = true;
        panel.content = DockerContent::Ready(Vec::new());
        assert!(panel.is_open());
        let (width, height) = panel.metrics(1120.0, 650.0);
        assert!(width <= PANEL_WIDTH);
        assert!((PANEL_MIN_HEIGHT..=PANEL_MAX_HEIGHT).contains(&height));
        assert!(panel.contains_point(1120.0 - TOGGLE_RIGHT - 2.0, PANEL_TOP + 2.0, 1120.0, 650.0));
        assert!(!panel.contains_point(
            1120.0 - TOGGLE_RIGHT - width - 2.0,
            PANEL_TOP + 2.0,
            1120.0,
            650.0
        ));

        panel.content = DockerContent::Ready((0..12).map(|_| container("running")).collect());
        let (_, tall) = panel.metrics(1120.0, 650.0);
        assert!(tall > height && tall <= PANEL_MAX_HEIGHT);
        let (_, short) = panel.metrics(1120.0, PANEL_TOP + 160.0);
        assert_eq!(short, 180.0);
        assert_eq!(panel.metrics(320.0, 650.0).0, 288.0);

        assert!(panel.sync_target(None));
        assert!(!panel.is_open());
        assert!(!panel.is_available());
        assert!(panel.tracked.is_none());
        assert!(!panel.sync_target(None));
    }
}
