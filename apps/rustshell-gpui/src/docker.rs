//! Docker image popover for the active terminal.
//!
//! Availability and image queries run off the UI thread. A local pane uses the
//! local Docker CLI; an SSH pane uses the same saved credential and askpass
//! transport as its terminal and file tree. The trigger is only exposed while
//! Docker is detected on the active shell's host.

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
const REMOTE_IMAGES: &str = "docker images --no-trunc --format \"{{json .}}\"";
const REMOTE_RUNNING: &str = "docker ps --no-trunc --format \"{{json .}}\"";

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
            Self::Local => "LOCAL ENGINE  /  IMAGES",
            Self::Remote { .. } => "SSH SERVER  /  IMAGES",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DockerImage {
    repository: String,
    tag: String,
    digest: String,
    id: String,
    size: String,
    created: String,
    running: bool,
}

impl DockerImage {
    fn display_name(&self) -> String {
        match (self.repository.as_str(), self.tag.as_str()) {
            ("<none>", "<none>") => "<none>".to_owned(),
            (repository, "<none>") => repository.to_owned(),
            (repository, tag) => format!("{repository}:{tag}"),
        }
    }

    fn short_id(&self) -> String {
        self.id.chars().take(12).collect()
    }
}

enum DockerContent {
    Loading,
    Ready(Vec<DockerImage>),
    Error(String),
}

enum DockerEvent {
    Detection {
        request: u64,
        target: DockerTarget,
        result: Result<String, String>,
    },
    Images {
        request: u64,
        target: DockerTarget,
        result: Result<Vec<DockerImage>, String>,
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
            .name("rustshell-docker-images".to_owned())
            .spawn(move || {
                let result = fetch_images(&job_target);
                let _ = sender.send(DockerEvent::Images {
                    request,
                    target: job_target,
                    result,
                });
            });
        if let Err(error) = spawned {
            let message = format!("无法启动镜像查询：{error}");
            eprintln!(
                "[rustshell:gpui:event] docker_images failed {} error={message}",
                target.log_fields()
            );
            self.content = DockerContent::Error(message);
        }
    }

    /// Open or dismiss the image panel. The caller has already enforced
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
                DockerEvent::Images {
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
                        Ok(images) => {
                            let running = images.iter().filter(|image| image.running).count();
                            eprintln!(
                                "[rustshell:gpui:event] docker_images loaded {} count={} running={running}",
                                target.log_fields(),
                                images.len()
                            );
                            self.content = DockerContent::Ready(images);
                        }
                        Err(error) => {
                            eprintln!(
                                "[rustshell:gpui:event] docker_images failed {} error={}",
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
            DockerContent::Ready(images) => {
                let rows = images.len() as f32;
                (HEADER_HEIGHT + SOURCE_HEIGHT + 20.0 + rows * 66.0)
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
                .child(self.render_content())
                .into_any_element(),
        )
    }

    fn render_source(&self, target: &DockerTarget) -> AnyElement {
        let count = match &self.content {
            DockerContent::Ready(images) => {
                let running = images.iter().filter(|image| image.running).count();
                Some(format!("{} 镜像 · {} 运行中", images.len(), running))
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

    fn render_content(&self) -> AnyElement {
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
                        .child("正在读取 Docker 镜像…"),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("docker images"),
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
                        .child("读取镜像失败"),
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
            DockerContent::Ready(images) if images.is_empty() => div()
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
                        .child("没有可显示的镜像"),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(11.0))
                        .text_color(rgb(TEXT_MUTED_ON_DARK))
                        .child("Docker 已就绪，镜像列表为空"),
                )
                .into_any_element(),
            DockerContent::Ready(images) => {
                let mut list = div()
                    .id("docker-images-list")
                    .debug_selector(|| "docker-images-list".into())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .gap(px(6.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(10.0));
                for (index, image) in images.iter().enumerate() {
                    list = list.child(render_image_row(index, image));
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
                        .child("Docker 镜像"),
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

fn render_image_row(index: usize, image: &DockerImage) -> AnyElement {
    let name = fit_middle(&image.display_name(), if image.running { 31 } else { 43 });
    let mut metadata = Vec::with_capacity(3);
    let id = image.short_id();
    if !id.is_empty() {
        metadata.push(id);
    }
    if !image.size.is_empty() && image.size != "<none>" {
        metadata.push(image.size.clone());
    }
    if !image.created.is_empty() {
        metadata.push(image.created.clone());
    }
    let metadata = fit_middle(&metadata.join("  ·  "), 52);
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
    if image.running {
        title = title.child(
            div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .justify_center()
                .h(px(20.0))
                .px(px(7.0))
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(BRAND_ORANGE))
                .bg(rgb(COMMAND_SURFACE_HOVER))
                .font_family(FONT_DISPLAY)
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(BRAND_ORANGE))
                .child("运行中"),
        );
    }
    div()
        .id(("docker-image", index))
        .debug_selector(move || format!("docker-image-{index}"))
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
                .child(chrome_docker_glyph(if image.running {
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
                        .child(metadata),
                ),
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

fn fetch_images(target: &DockerTarget) -> Result<Vec<DockerImage>, String> {
    let images = run_docker_command(
        target,
        &["images", "--no-trunc", "--format", "{{json .}}"],
        REMOTE_IMAGES,
        LIST_TIMEOUT,
    )
    .map_err(|error| format!("执行 docker images 失败：{error}"))?;
    let images = successful_text(images, "读取镜像列表")?;

    let running = run_docker_command(
        target,
        &["ps", "--no-trunc", "--format", "{{json .}}"],
        REMOTE_RUNNING,
        LIST_TIMEOUT,
    )
    .map_err(|error| format!("执行 docker ps 失败：{error}"))?;
    let running = successful_text(running, "读取运行状态")?;
    let references = parse_running_references(&running)?;
    parse_images(&images, &references)
}

fn json_string(object: &serde_json::Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned()
}

fn parse_images(text: &str, running_references: &[String]) -> Result<Vec<DockerImage>, String> {
    let mut images = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|_| format!("无法识别 Docker 镜像列表（第 {} 行）", index + 1))?;
        let Some(object) = value.as_object() else {
            return Err(format!("无法识别 Docker 镜像列表（第 {} 行）", index + 1));
        };
        let repository = json_string(object, "Repository");
        let raw_id = json_string(object, "ID");
        if repository.is_empty() && raw_id.is_empty() && !object.contains_key("Repository") {
            return Err(format!("镜像记录缺少标识（第 {} 行）", index + 1));
        }
        let tag = json_string(object, "Tag");
        let raw_digest = json_string(object, "Digest");
        let raw_id = raw_id
            .trim()
            .strip_prefix("sha256:")
            .unwrap_or(raw_id.trim());
        images.push(DockerImage {
            repository: if repository.is_empty() {
                "<none>".to_owned()
            } else {
                repository
            },
            tag: if tag.is_empty() {
                "<none>".to_owned()
            } else {
                tag
            },
            digest: if raw_digest.is_empty() || raw_digest == "<none>" {
                String::new()
            } else {
                raw_digest
            },
            id: raw_id.to_owned(),
            size: json_string(object, "Size"),
            created: json_string(object, "CreatedSince"),
            running: false,
        });
    }
    for image in &mut images {
        image.running = running_references
            .iter()
            .any(|reference| reference_matches(image, reference));
    }
    Ok(images)
}

fn parse_running_references(text: &str) -> Result<Vec<String>, String> {
    let mut references = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|_| format!("无法识别 Docker 运行状态（第 {} 行）", index + 1))?;
        let Some(object) = value.as_object() else {
            return Err(format!("无法识别 Docker 运行状态（第 {} 行）", index + 1));
        };
        let image = json_string(object, "Image");
        if image.is_empty() {
            return Err(format!("容器记录缺少镜像引用（第 {} 行）", index + 1));
        }
        references.push(image);
    }
    Ok(references)
}

fn reference_matches(image: &DockerImage, reference: &str) -> bool {
    let reference = reference.trim();
    if reference.is_empty() {
        return false;
    }
    let normalized_id = reference.strip_prefix("sha256:").unwrap_or(reference);
    if !image.id.is_empty()
        && (normalized_id == image.id
            || (normalized_id.len() >= 12 && image.id.starts_with(normalized_id)))
    {
        return true;
    }
    if image.repository == "<none>" {
        return false;
    }
    if !image.digest.is_empty()
        && reference.starts_with(&format!("{}@", image.repository))
        && reference.ends_with(&image.digest)
    {
        return true;
    }
    if image.tag == "<none>" {
        return reference == image.repository;
    }
    if reference == format!("{}:{}", image.repository, image.tag) {
        return true;
    }
    image.tag == "latest" && reference == image.repository
}

fn compact_display_message(error: &str, max_chars: usize) -> String {
    compact_message(error, max_chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(repository: &str, tag: &str, id: &str) -> DockerImage {
        DockerImage {
            repository: repository.to_owned(),
            tag: tag.to_owned(),
            digest: String::new(),
            id: id.to_owned(),
            size: String::new(),
            created: String::new(),
            running: false,
        }
    }

    #[test]
    fn parses_docker_json_rows_and_marks_running_images() {
        let images = concat!(
            "{\"Containers\":\"1\",\"CreatedAt\":\"2026-01-02T00:00:00Z\",\"CreatedSince\":\"2 weeks ago\",\"Digest\":\"<none>\",\"ID\":\"sha256:abcdef0123456789\",\"Repository\":\"redis\",\"SharedSize\":\"N/A\",\"Size\":\"117MB\",\"Tag\":\"7-alpine\",\"UniqueSize\":\"N/A\"}\n",
            "{\"Containers\":\"N/A\",\"Digest\":\"sha256:feedface1234\",\"ID\":\"abc1234567890000\",\"Repository\":\"registry:5000/team/app\",\"Size\":\"48MB\",\"Tag\":\"latest\"}\n",
            "{\"ID\":\"deadbeefcafebabe\",\"Repository\":\"<none>\",\"Size\":\"12MB\",\"Tag\":\"<none>\"}\n",
        );
        let running = concat!(
            "{\"Image\":\"redis:7-alpine\",\"Names\":\"cache\"}\n",
            "{\"Image\":\"registry:5000/team/app\",\"Names\":\"api\"}\n",
            "{\"Image\":\"sha256:deadbeefcafebabe\",\"Names\":\"dangling\"}\n",
        );
        let images = parse_images(images, &parse_running_references(running).unwrap()).unwrap();
        assert_eq!(images.len(), 3);
        assert_eq!(images[0].display_name(), "redis:7-alpine");
        assert_eq!(images[0].short_id(), "abcdef012345");
        assert_eq!(images[0].size, "117MB");
        assert_eq!(images[0].created, "2 weeks ago");
        assert_eq!(images[1].display_name(), "registry:5000/team/app:latest");
        assert_eq!(images[2].display_name(), "<none>");
        assert_eq!(images[2].short_id(), "deadbeefcafe");
        assert!(images.iter().all(|image| image.running));
    }

    #[test]
    fn only_references_that_identify_an_image_mark_it_running() {
        let full_id = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
        let latest = image("nginx", "latest", full_id);
        assert!(reference_matches(&latest, "nginx"));
        assert!(reference_matches(&latest, "nginx:latest"));
        assert!(reference_matches(&latest, &format!("sha256:{full_id}")));
        assert!(reference_matches(&latest, "abcdef012345"));
        assert!(!reference_matches(&latest, "abc"));
        assert!(!reference_matches(&latest, "nginx:alpine"));
        assert!(!reference_matches(&latest, "my-nginx:latest"));

        let tagged = image("nginx", "1.27", "1234567890abcdef");
        assert!(reference_matches(&tagged, "nginx:1.27"));
        assert!(!reference_matches(&tagged, "nginx"));
        assert!(!reference_matches(&tagged, "nginx:latest"));

        let mut by_digest = image("registry:5000/team/app", "latest", "9999999999999999");
        by_digest.digest = "sha256:feedface1234".to_owned();
        assert!(reference_matches(
            &by_digest,
            "registry:5000/team/app@sha256:feedface1234"
        ));
    }

    #[test]
    fn rejects_malformed_or_identity_free_rows() {
        assert!(parse_images("not json", &[]).is_err());
        assert!(parse_images("[]", &[]).is_err());
        assert!(parse_images("{}", &[]).is_err());
        assert!(parse_images("{\"Repository\":\"\",\"ID\":\"\"}", &[]).is_ok());
        assert!(parse_images("", &[]).unwrap().is_empty());
        assert!(parse_running_references("[]").is_err());
        assert!(parse_running_references("{\"Image\":\"\"}").is_err());
        assert!(parse_running_references("{\"Names\":\"missing-image\"}").is_err());
        assert!(parse_running_references("").unwrap().is_empty());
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

        panel.content = DockerContent::Ready(
            (0..12)
                .map(|_| image("redis", "7", "abcdef012345"))
                .collect(),
        );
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
