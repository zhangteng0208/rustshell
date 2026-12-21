//! GPU presentation for the terminal grid.
//!
//! The renderer owns no terminal state. Every frame starts from an immutable
//! `FrameSnapshot`, which keeps VT semantics, text shaping and swapchain
//! lifetime in separate layers.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;

use glyphon::{
    Attrs, Buffer, Color as TextColor, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use rustshell_settings::{Appearance, Profile, Settings, ThemeConfig};
use rustshell_term_core::{
    CellAttributes, CursorShape, CursorView, FrameSnapshot, RgbColor, SearchHighlight,
    TerminalTheme, UnderlineStyle,
};
use unicode_width::UnicodeWidthChar;
use winit::dpi::PhysicalSize;
use winit::raw_window_handle::HasDisplayHandle;
use winit::window::Window;

use crate::profile_picker::PROFILE_PICKER_VISIBLE_ROWS;
use crate::settings_ui::{settings_row_label, settings_row_value, SETTINGS_ROW_COUNT};
use crate::theme_editor::{
    color_label, theme_color, ThemeColorEditor, THEME_COLOR_COUNT, THEME_EDITOR_VISIBLE_ROWS,
};
use crate::wt_import_ui::WT_IMPORT_PANEL_HEIGHT;

const SEARCH_MATCH_BG: RgbColor = RgbColor::new(0x7a, 0x5f, 0x24);
const SEARCH_CURRENT_BG: RgbColor = RgbColor::new(0xff, 0xc8, 0x57);
const SEARCH_CURRENT_FG: RgbColor = RgbColor::new(0x16, 0x12, 0x0a);
const SEARCH_BAR_BG: RgbColor = RgbColor::new(0x16, 0x16, 0x1e);
const SEARCH_BAR_TEXT: RgbColor = RgbColor::new(0xf0, 0xf0, 0xf6);
const SEARCH_BAR_ACCENT: RgbColor = RgbColor::new(0xf5, 0xc2, 0x6b);
const SEARCH_BAR_MUTED: RgbColor = RgbColor::new(0x9a, 0xa0, 0xae);
const TAB_STRIP_LOGICAL_HEIGHT: f32 = 32.0;
const TAB_WIDTH_LOGICAL: f32 = 196.0;
const TAB_OVERFLOW_BUTTON_LOGICAL_WIDTH: f32 = 28.0;
const TAB_BAR_BG: RgbColor = RgbColor::new(0x08, 0x08, 0x0c);
const TAB_ACTIVE_BG: RgbColor = RgbColor::new(0x18, 0x18, 0x1e);
const TAB_DIVIDER: RgbColor = RgbColor::new(0x2a, 0x2a, 0x31);
const TAB_OVERFLOW_BG: RgbColor = RgbColor::new(0x24, 0x24, 0x2c);
const TAB_TEXT_ACTIVE: RgbColor = RgbColor::new(0xf0, 0xf0, 0xf6);
const TAB_TEXT_INACTIVE: RgbColor = RgbColor::new(0x93, 0x93, 0x9d);
const TAB_TEXT_EXITED: RgbColor = RgbColor::new(0x6f, 0x6f, 0x78);
const SETTINGS_PANEL_HEIGHT: usize = SETTINGS_ROW_COUNT + 3;
const SETTINGS_PANEL_BG: RgbColor = RgbColor::new(0x0e, 0x0e, 0x13);
const SETTINGS_SELECTED_BG: RgbColor = RgbColor::new(0x25, 0x25, 0x2d);
const SETTINGS_BORDER: RgbColor = RgbColor::new(0x38, 0x38, 0x42);
const SETTINGS_TEXT: RgbColor = RgbColor::new(0xf0, 0xf0, 0xf6);
const SETTINGS_MUTED: RgbColor = RgbColor::new(0x9a, 0x9a, 0xa6);
const SETTINGS_ERROR: RgbColor = RgbColor::new(0xff, 0x9b, 0x9b);

/// One entry in the in-window tab strip. The renderer only receives a view;
/// tab ordering and process ownership stay in the application layer.
pub struct TabView {
    pub label: String,
    pub active: bool,
    pub exited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabOverflowButton {
    Previous,
    Next,
}

fn fixed_tab_width(scale: f64) -> f32 {
    (TAB_WIDTH_LOGICAL * scale as f32).round().max(1.0)
}

fn tab_capacity_for_width(width: u32, scale: f64) -> usize {
    ((width as f32 / fixed_tab_width(scale)).floor() as usize).max(1)
}

fn overflow_button_width(scale: f64) -> f32 {
    (TAB_OVERFLOW_BUTTON_LOGICAL_WIDTH * scale as f32)
        .round()
        .max(1.0)
}

fn overflow_button_at(
    width: u32,
    strip_height: f32,
    scale: f64,
    x: f32,
    y: f32,
) -> Option<TabOverflowButton> {
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || x >= width as f32
        || y >= strip_height
    {
        return None;
    }
    let button_w = overflow_button_width(scale);
    if x < button_w {
        Some(TabOverflowButton::Previous)
    } else if x >= width as f32 - button_w {
        Some(TabOverflowButton::Next)
    } else {
        None
    }
}

fn tab_hit_at(width: u32, strip_height: f32, scale: f64, x: f32, y: f32) -> Option<usize> {
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || x >= width as f32
        || y >= strip_height
    {
        return None;
    }
    let tab_w = fixed_tab_width(scale);
    let slot = (x / tab_w).floor() as usize;
    (slot < tab_capacity_for_width(width, scale)).then_some(slot)
}

fn tab_slot_at(width: u32, scale: f64, x: f32) -> Option<usize> {
    if !x.is_finite() {
        return None;
    }
    let tab_w = fixed_tab_width(scale);
    let slot = (x.max(0.0) / tab_w).floor() as usize;
    Some(slot.min(tab_capacity_for_width(width, scale) - 1))
}

/// Borrowed values for the settings sheet. It is a transient overlay: the
/// terminal model and the saved document are changed only by the application.
pub struct SettingsView<'a> {
    pub settings: &'a Settings,
    pub selected: usize,
    pub status: &'a str,
    pub failed: bool,
}

/// Live palette-role editor drawn above the settings sheet. Color changes are
/// already persisted and applied by the time this borrowed state is rendered.
pub struct ThemeEditorView<'a> {
    pub editor: &'a ThemeColorEditor,
    pub theme: &'a ThemeConfig,
    pub status: &'a str,
    pub failed: bool,
}

/// Borrowed entries for the new-tab profile menu. Selecting an entry creates
/// a new session in `App`; this view never mutates the loaded settings.
pub struct ProfilePickerView<'a> {
    pub entries: &'a [Profile],
    pub selected: usize,
}

/// Transient rows from an unsaved Windows Terminal import report. The app
/// owns the candidate and controls scrolling; this overlay only presents it.
pub struct WtImportView<'a> {
    pub lines: &'a [String],
    pub applied: usize,
    pub unsupported: usize,
    pub warnings: usize,
    pub saved: bool,
    pub error: Option<&'a str>,
    pub has_previous: bool,
    pub has_next: bool,
}

#[derive(Debug)]
pub enum RenderError {
    CreateSurface(String),
    RequestAdapter(String),
    RequestDevice(String),
    NoSurfaceFormat,
    Surface(String),
    Font(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateSurface(e) => write!(f, "创建窗口表面失败：{e}"),
            Self::RequestAdapter(e) => write!(f, "获取图形适配器失败：{e}"),
            Self::RequestDevice(e) => write!(f, "创建图形设备失败：{e}"),
            Self::NoSurfaceFormat => write!(f, "交换链没有可用的 sRGB 格式"),
            Self::Surface(e) => write!(f, "呈现终端画面失败：{e}"),
            Self::Font(e) => write!(f, "排版终端文字失败：{e}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Whether `render` actually queued a swapchain image or skipped this frame
/// because the surface was unavailable, occluded, or stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderOutcome {
    Presented,
    Skipped,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct QuadVertex {
    position: [f32; 2],
    color: [f32; 4],
}

const QUAD_SHADER: &str = r#"
struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.color = input.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
"#;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    text: String,
    bold: bool,
    italic: bool,
}

struct QuadRenderer {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    capacity_bytes: u64,
    vertex_count: u32,
}

impl QuadRenderer {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rustshell cell quad shader"),
            source: wgpu::ShaderSource::Wgsl(QUAD_SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rustshell cell quad layout"),
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rustshell cell quad pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<QuadVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 8,
                            shader_location: 1,
                        },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let capacity_bytes = 1024 * std::mem::size_of::<QuadVertex>() as u64;
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rustshell cell quad vertices"),
            size: capacity_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            vertices,
            capacity_bytes,
            vertex_count: 0,
        }
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[QuadVertex]) {
        self.vertex_count = data.len() as u32;
        if data.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(data);
        if bytes.len() as u64 > self.capacity_bytes {
            let next = (bytes.len() as u64).next_power_of_two();
            self.vertices = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rustshell cell quad vertices"),
                size: next,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_bytes = next;
        }
        queue.write_buffer(&self.vertices, 0, bytes);
    }

    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if self.vertex_count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.vertex_count, 0..1);
    }
}

struct FontState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas: TextAtlas,
    renderer: TextRenderer,
    viewport: Viewport,
    buffers: HashMap<GlyphKey, Buffer>,
    metrics: Metrics,
    font_family: String,
    cell_width: f32,
    cell_height: f32,
    padding: f32,
}

impl FontState {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        appearance: &Appearance,
        scale: f64,
    ) -> Result<Self, RenderError> {
        let mut font_system = FontSystem::new();
        let family = appearance.font_family.clone();
        let font_size = appearance.font_size * scale as f32;
        let line_height = (font_size * appearance.line_height)
            .round()
            .max(font_size + 2.0);
        let metrics = Metrics::new(font_size, line_height);
        let attrs = base_attrs(&family);
        let mut probe = Buffer::new(&mut font_system, metrics);
        probe.set_size(None, None);
        probe.set_text("MMMMMMMMMM", &attrs, Shaping::Advanced, None);
        probe.shape_until_scroll(&mut font_system, false);
        let cell_width = probe
            .layout_runs()
            .next()
            .map(|run| run.line_w.max(1.0) / 10.0)
            .ok_or_else(|| RenderError::Font("字体没有产生任何布局行".into()))?;
        let mut swash_cache = SwashCache::new();
        let cache = glyphon::Cache::new(device);
        let mut viewport = Viewport::new(device, &cache);
        viewport.update(
            queue,
            Resolution {
                width: 1,
                height: 1,
            },
        );
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let renderer =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);
        let _ = &mut swash_cache;
        Ok(Self {
            font_system,
            swash_cache,
            atlas,
            renderer,
            viewport,
            buffers: HashMap::new(),
            metrics,
            font_family: family,
            cell_width,
            cell_height: line_height,
            padding: (appearance.padding * scale as f32).round().max(0.0),
        })
    }

    fn buffer_for(&mut self, key: &GlyphKey) {
        if self.buffers.contains_key(key) {
            return;
        }
        let attrs = base_attrs(&self.font_family)
            .weight(if key.bold {
                glyphon::Weight::BOLD
            } else {
                glyphon::Weight::NORMAL
            })
            .style(if key.italic {
                glyphon::Style::Italic
            } else {
                glyphon::Style::Normal
            });
        let mut buffer = Buffer::new(&mut self.font_system, self.metrics);
        buffer.set_size(None, None);
        buffer.set_text(&key.text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);
        self.buffers.insert(key.clone(), buffer);
    }
}

fn base_attrs(family: &str) -> Attrs<'_> {
    Attrs::new().family(glyphon::Family::Name(family))
}

pub struct Renderer {
    _instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    quads: QuadRenderer,
    fonts: FontState,
    scale: f64,
    tab_strip_visible: bool,
    window: Arc<Window>,
}

impl Renderer {
    pub async fn new<T>(
        window: Arc<Window>,
        display_handle: T,
        appearance: &Appearance,
    ) -> Result<Self, RenderError>
    where
        T: HasDisplayHandle + fmt::Debug + Send + Sync + 'static,
    {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(display_handle),
        ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| RenderError::CreateSurface(e.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| RenderError::RequestAdapter(e.to_string()))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| RenderError::RequestDevice(e.to_string()))?;

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
            .or_else(|| caps.formats.iter().copied().find(|f| f.is_srgb()))
            .ok_or(RenderError::NoSurfaceFormat)?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                .unwrap_or(caps.alpha_modes[0]),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        let quads = QuadRenderer::new(&device, format);
        let fonts = FontState::new(&device, &queue, format, appearance, window.scale_factor())?;
        Ok(Self {
            _instance: instance,
            surface,
            device,
            queue,
            config,
            format,
            quads,
            fonts,
            scale: window.scale_factor(),
            tab_strip_visible: false,
            window,
        })
    }

    pub fn cell_size(&self) -> (f32, f32) {
        (self.fonts.cell_width, self.fonts.cell_height)
    }

    /// A stable, de-duplicated snapshot of canonical family names for
    /// monospaced faces known to the font database that shapes terminal text.
    /// fontdb puts the face's preferred (English, when present) family name
    /// first, so localized aliases of the same face do not create extra stops
    /// in the picker.
    pub fn monospace_families(&self) -> Vec<String> {
        self.fonts
            .font_system
            .db()
            .faces()
            .filter(|face| face.monospaced)
            .filter_map(|face| face.families.first().map(|(family, _)| family.clone()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn tab_strip_height(&self) -> f32 {
        if self.tab_strip_visible {
            (TAB_STRIP_LOGICAL_HEIGHT * self.scale as f32)
                .round()
                .max(1.0)
        } else {
            0.0
        }
    }

    /// Physical pixel origin of the terminal grid. In multi-tab mode this is
    /// below the strip; single-tab geometry stays identical to the original
    /// edge-to-edge layout.
    pub fn terminal_origin(&self) -> (f32, f32) {
        (
            self.fonts.padding,
            self.fonts.padding + self.tab_strip_height(),
        )
    }

    pub fn tab_strip_visible(&self) -> bool {
        self.tab_strip_visible
    }

    pub fn set_tab_strip_visible(&mut self, visible: bool) {
        self.tab_strip_visible = visible;
    }

    /// Number of whole fixed-width tabs that fit across the physical window.
    /// The final partial gap stays blank rather than exposing an unreachable
    /// sliver of another tab. One slot is always retained for narrow windows.
    pub fn tab_capacity(&self) -> usize {
        tab_capacity_for_width(self.config.width, self.scale)
    }

    fn tab_overflow_button_width(&self) -> f32 {
        overflow_button_width(self.scale)
    }

    /// Edge regions used as previous/next buttons when tabs are hidden on the
    /// corresponding side. The caller checks the window's hidden-side flags.
    pub fn tab_overflow_hit(&self, x: f32, y: f32) -> Option<TabOverflowButton> {
        if !self.tab_strip_visible {
            return None;
        }
        overflow_button_at(self.config.width, self.tab_strip_height(), self.scale, x, y)
    }

    /// Visible slot under a client-space point, or `None` outside the strip or
    /// in the unused gap after the last whole slot.
    pub fn tab_hit(&self, x: f32, y: f32) -> Option<usize> {
        if !self.tab_strip_visible {
            return None;
        }
        tab_hit_at(self.config.width, self.tab_strip_height(), self.scale, x, y)
    }

    /// Horizontal tab slot under the pointer during a drag. Unlike `tab_hit`,
    /// vertical position is deliberately ignored so the dragged tab keeps
    /// following horizontal motion even when the pointer leaves the strip.
    pub fn tab_slot_at_x(&self, x: f32) -> Option<usize> {
        if !self.tab_strip_visible {
            return None;
        }
        tab_slot_at(self.config.width, self.scale, x)
    }

    pub fn grid_size(&self) -> (usize, usize) {
        let width = self.config.width as f32;
        let height = self.config.height as f32;
        let usable_w = (width - self.fonts.padding * 2.0).max(0.0);
        let usable_h = (height - self.fonts.padding * 2.0 - self.tab_strip_height()).max(0.0);
        let cols = (usable_w / self.fonts.cell_width).floor() as usize;
        let rows = (usable_h / self.fonts.cell_height).floor() as usize;
        (cols.max(1), rows.max(1))
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.window.request_redraw();
    }

    /// Rebuild layout resources for new font metrics. The previous resources
    /// remain active when constructing the replacement fails.
    pub fn set_appearance(&mut self, appearance: &Appearance) -> Result<(), RenderError> {
        let scale = self.window.scale_factor();
        let fonts = FontState::new(&self.device, &self.queue, self.format, appearance, scale)?;
        self.scale = scale;
        self.fonts = fonts;
        Ok(())
    }

    pub fn render(
        &mut self,
        snapshot: &FrameSnapshot,
        theme: &TerminalTheme,
        tabs: &[TabView],
        tab_window_start: usize,
    ) -> Result<RenderOutcome, RenderError> {
        let width = self.config.width;
        let height = self.config.height;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(RenderOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Ok(RenderOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RenderError::Surface("交换链校验失败".into()));
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut quads: Vec<QuadVertex> = Vec::with_capacity(snapshot.columns * snapshot.rows * 6);
        let pad = self.fonts.padding;
        let cw = self.fonts.cell_width;
        let ch = self.fonts.cell_height;
        let cursor = snapshot.cursor;
        let content_top = pad + self.tab_strip_height();

        for (index, cell) in snapshot.cells.iter().enumerate() {
            let col = index % snapshot.columns;
            let row = index / snapshot.columns;
            let x = pad + col as f32 * cw;
            let y = content_top + row as f32 * ch;
            let mut bg = cell.bg;
            let mut fg = cell.fg;
            if cell.selected {
                bg = mix(bg, theme.selection, 0.72);
            }
            match cell.search {
                Some(SearchHighlight::Match) => {
                    bg = mix(bg, SEARCH_MATCH_BG, 0.82);
                }
                Some(SearchHighlight::Current) => {
                    bg = SEARCH_CURRENT_BG;
                    fg = SEARCH_CURRENT_FG;
                }
                None => {}
            }
            if bg != theme.background {
                push_rect(&mut quads, width, height, x, y, x + cw, y + ch, bg);
            }
            let is_cursor = cursor.is_some_and(|c| c.column == col && c.row == row);
            let underline_color =
                if is_cursor && cursor.is_some_and(|c| c.shape == CursorShape::Block) {
                    theme.background
                } else {
                    fg
                };
            match cell.attrs.underline {
                UnderlineStyle::None => {}
                UnderlineStyle::Single
                | UnderlineStyle::Curly
                | UnderlineStyle::Dotted
                | UnderlineStyle::Dashed => {
                    let thickness = (ch * 0.065).max(1.0);
                    let span = if cell.attrs.wide { cw * 2.0 } else { cw };
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        x,
                        y + ch - thickness - (ch * 0.08),
                        x + span,
                        y + ch - ch * 0.08,
                        underline_color,
                    );
                }
                UnderlineStyle::Double => {
                    let thickness = (ch * 0.055).max(1.0);
                    let span = if cell.attrs.wide { cw * 2.0 } else { cw };
                    for lift in [0.10_f32, 0.22] {
                        push_rect(
                            &mut quads,
                            width,
                            height,
                            x,
                            y + ch - thickness - ch * lift,
                            x + span,
                            y + ch - ch * lift,
                            underline_color,
                        );
                    }
                }
            }
            if cell.attrs.strikethrough {
                let thickness = (ch * 0.06).max(1.0);
                let span = if cell.attrs.wide { cw * 2.0 } else { cw };
                let mid = y + ch * 0.52;
                push_rect(
                    &mut quads,
                    width,
                    height,
                    x,
                    mid - thickness * 0.5,
                    x + span,
                    mid + thickness * 0.5,
                    underline_color,
                );
            }
        }

        if let Some(cursor) = cursor {
            let x = pad + cursor.column as f32 * cw;
            let y = content_top + cursor.row as f32 * ch;
            let color = theme.cursor;
            match cursor.shape {
                CursorShape::Block => {
                    push_rect(&mut quads, width, height, x, y, x + cw, y + ch, color);
                }
                CursorShape::Beam => {
                    let thickness = (cw * 0.16).max(2.0).min(cw);
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        x,
                        y,
                        x + thickness,
                        y + ch,
                        color,
                    );
                }
                CursorShape::Underline => {
                    let thickness = (ch * 0.09).max(2.0).min(ch);
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        x,
                        y + ch - thickness,
                        x + cw,
                        y + ch,
                        color,
                    );
                }
                CursorShape::HollowBlock => {
                    let t = (cw * 0.10).max(1.0);
                    push_rect(&mut quads, width, height, x, y, x + cw, y + t, color);
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        x,
                        y + ch - t,
                        x + cw,
                        y + ch,
                        color,
                    );
                    push_rect(&mut quads, width, height, x, y, x + t, y + ch, color);
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        x + cw - t,
                        y,
                        x + cw,
                        y + ch,
                        color,
                    );
                }
                CursorShape::Hidden => {}
            }
        }

        let mut tab_areas: Vec<(GlyphKey, f32, f32, RgbColor)> = Vec::new();
        if self.tab_strip_visible && !tabs.is_empty() {
            let strip_h = self.tab_strip_height();
            let tab_w = (TAB_WIDTH_LOGICAL * self.scale as f32).round().max(1.0);
            let divider = (self.scale as f32).round().max(1.0);
            let arrow_w = self.tab_overflow_button_width();
            let window_start = tab_window_start.min(tabs.len() - 1);
            let window_end = window_start
                .saturating_add(self.tab_capacity())
                .min(tabs.len());
            let has_previous = window_start > 0;
            let has_next = window_end < tabs.len();
            push_rect(
                &mut quads,
                width,
                height,
                0.0,
                0.0,
                width as f32,
                strip_h,
                TAB_BAR_BG,
            );
            push_rect(
                &mut quads,
                width,
                height,
                0.0,
                strip_h - divider,
                width as f32,
                strip_h,
                TAB_DIVIDER,
            );
            for (slot, tab) in tabs[window_start..window_end].iter().enumerate() {
                let left = slot as f32 * tab_w;
                let right = (left + tab_w).min(width as f32);
                if tab.active {
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        left,
                        0.0,
                        right,
                        strip_h - divider,
                        TAB_ACTIVE_BG,
                    );
                    push_rect(
                        &mut quads,
                        width,
                        height,
                        left,
                        strip_h - divider * 2.0,
                        right,
                        strip_h - divider,
                        TAB_TEXT_ACTIVE,
                    );
                }
                let raw = if tab.exited {
                    format!("× {}", tab.label)
                } else {
                    tab.label.clone()
                };
                let label = tab_label(&raw, 16);
                let key = GlyphKey {
                    text: label,
                    bold: tab.active,
                    italic: false,
                };
                let color = if tab.active {
                    TAB_TEXT_ACTIVE
                } else if tab.exited {
                    TAB_TEXT_EXITED
                } else {
                    TAB_TEXT_INACTIVE
                };
                let text_left = if slot == 0 && has_previous {
                    arrow_w + 6.0 * self.scale as f32
                } else {
                    left + 12.0 * self.scale as f32
                };
                let text_top = ((strip_h - divider - ch) * 0.5).max(0.0);
                tab_areas.push((key, text_left, text_top, color));
            }
            let text_top = ((strip_h - divider - ch) * 0.5).max(0.0);
            for (show, label, left) in [
                (has_previous, "<", 0.0),
                (has_next, ">", width as f32 - arrow_w),
            ] {
                if !show {
                    continue;
                }
                push_rect(
                    &mut quads,
                    width,
                    height,
                    left,
                    0.0,
                    left + arrow_w,
                    strip_h - divider,
                    TAB_OVERFLOW_BG,
                );
                let key = GlyphKey {
                    text: label.to_owned(),
                    bold: true,
                    italic: false,
                };
                let text_left = left + ((arrow_w - cw) * 0.5).max(0.0);
                tab_areas.push((key, text_left, text_top, TAB_TEXT_ACTIVE));
            }
        }

        self.quads.upload(&self.device, &self.queue, &quads);

        // Shape or reuse one buffer per distinct styled glyph, then borrow the
        // cache for the duration of glyphon's prepare call.
        let mut areas_meta: Vec<(GlyphKey, f32, f32, RgbColor)> = tab_areas;
        for (index, cell) in snapshot.cells.iter().enumerate() {
            if cell.attrs.hidden
                || cell.attrs.wide_spacer
                || cell.text.is_empty()
                || cell.text == " "
            {
                continue;
            }
            let col = index % snapshot.columns;
            let row = index / snapshot.columns;
            let key = GlyphKey {
                text: cell.text.clone(),
                bold: cell.attrs.bold,
                italic: cell.attrs.italic,
            };
            let mut fg = cell.fg;
            if cell.search == Some(SearchHighlight::Current) {
                fg = SEARCH_CURRENT_FG;
            }
            if cursor
                .is_some_and(|c| c.row == row && c.column == col && c.shape == CursorShape::Block)
            {
                fg = theme.background;
            }
            areas_meta.push((
                key,
                pad + col as f32 * cw,
                content_top + row as f32 * ch,
                fg,
            ));
        }
        for (key, _, _, _) in &areas_meta {
            self.fonts.buffer_for(key);
        }
        self.fonts
            .viewport
            .update(&self.queue, Resolution { width, height });
        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        let FontState {
            font_system,
            swash_cache,
            atlas,
            renderer: text_renderer,
            viewport,
            buffers,
            ..
        } = &mut self.fonts;
        let areas: Vec<TextArea<'_>> = areas_meta
            .iter()
            .map(|(key, left, top, fg)| TextArea {
                buffer: &buffers[key],
                left: *left,
                top: *top,
                scale: 1.0,
                bounds,
                default_color: TextColor::rgb(fg.r, fg.g, fg.b),
                custom_glyphs: &[],
            })
            .collect();
        text_renderer
            .prepare(
                &self.device,
                &self.queue,
                font_system,
                atlas,
                viewport,
                areas,
                swash_cache,
            )
            .map_err(|e| RenderError::Font(e.to_string()))?;

        let clear = linear_rgba(theme.background);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rustshell terminal frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rustshell terminal pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.quads.draw(&mut pass);
            text_renderer
                .render(atlas, viewport, &mut pass)
                .map_err(|e| RenderError::Font(e.to_string()))?;
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        self.fonts.atlas.trim();
        Ok(RenderOutcome::Presented)
    }
}

/// Draw an IME composition inline without mutating the terminal grid. The
/// synthetic cells are discarded with the frame; commit still goes through the
/// PTY exactly once as ordinary UTF-8 text.
pub fn overlay_ime(
    snapshot: &mut FrameSnapshot,
    text: &str,
    cursor_bytes: Option<(usize, usize)>,
    theme: &TerminalTheme,
) {
    let Some(anchor) = snapshot.cursor else {
        return;
    };
    if text.is_empty() || snapshot.columns == 0 || snapshot.rows == 0 {
        return;
    }
    let row = anchor.row.min(snapshot.rows - 1);
    let start_col = anchor.column.min(snapshot.columns - 1);
    let caret_byte = cursor_bytes.map(|(start, _)| start).unwrap_or(text.len());
    let mut col = start_col;
    let mut caret_col = start_col;

    for (byte_index, ch) in text.char_indices() {
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            if col > start_col {
                let index = row * snapshot.columns + col - 1;
                snapshot.cells[index].text.push(ch);
            }
            continue;
        }
        if col + width > snapshot.columns {
            break;
        }
        let index = row * snapshot.columns + col;
        let cell = &mut snapshot.cells[index];
        cell.text.clear();
        cell.text.push(ch);
        cell.fg = theme.foreground;
        cell.attrs.hidden = false;
        cell.attrs.bold = false;
        cell.attrs.italic = false;
        cell.attrs.strikethrough = false;
        cell.attrs.wide_spacer = false;
        cell.attrs.wide = width == 2;
        cell.attrs.underline = UnderlineStyle::Single;
        // Keep the preedit readable even when it extends past a selected or
        // inverted terminal cursor cell.
        cell.selected = false;
        if width == 2 {
            let spacer = &mut snapshot.cells[index + 1];
            spacer.text.clear();
            spacer.attrs.wide_spacer = true;
            spacer.attrs.wide = false;
            spacer.attrs.underline = UnderlineStyle::None;
            spacer.selected = false;
        }
        col += width;
        if byte_index + ch.len_utf8() <= caret_byte {
            caret_col = col.min(snapshot.columns - 1);
        }
    }

    snapshot.cursor = Some(CursorView {
        column: caret_col,
        row,
        shape: CursorShape::Beam,
    });
}

/// Draw the modal search bar into synthetic bottom-row cells. Terminal state is
/// untouched; the returned viewport cell is where the IME candidate window and
/// the block caret should anchor.
pub fn overlay_search_bar(
    snapshot: &mut FrameSnapshot,
    input: &str,
    status: &str,
    theme: &TerminalTheme,
) -> Option<(usize, usize)> {
    let columns = snapshot.columns;
    let rows = snapshot.rows;
    if columns == 0 || rows == 0 {
        return None;
    }
    let row = rows - 1;
    let bar_bg = mix(theme.background, SEARCH_BAR_BG, 0.94);
    for column in 0..columns {
        let cell = &mut snapshot.cells[row * columns + column];
        cell.text.clear();
        cell.text.push(' ');
        cell.fg = SEARCH_BAR_TEXT;
        cell.bg = bar_bg;
        cell.attrs = CellAttributes::default();
        cell.selected = false;
        cell.search = None;
    }

    let label = " 查找 ";
    let hint = "Enter ↓  Shift+Enter ↑  Esc 关闭";
    let label_width = display_width(label);
    let hint_width = display_width(hint);
    let status_width = display_width(status).min(columns);
    let show_hint = columns >= 72 && hint_width + status_width + 8 < columns;
    let status_start = columns.saturating_sub(status_width);
    let hint_start = if show_hint {
        status_start.saturating_sub(hint_width + 2)
    } else {
        status_start
    };
    let input_start = label_width;
    let available = hint_start.saturating_sub(input_start + 1);
    let (visible_input, visible_width) = tail_to_width(input, available);
    let status_color = if status.contains('/') {
        SEARCH_BAR_ACCENT
    } else {
        SEARCH_BAR_MUTED
    };

    put_bar_text(snapshot, row, 0, label, SEARCH_BAR_ACCENT, bar_bg);
    put_bar_text(
        snapshot,
        row,
        input_start,
        &visible_input,
        SEARCH_BAR_TEXT,
        bar_bg,
    );
    if show_hint {
        put_bar_text(snapshot, row, hint_start, hint, SEARCH_BAR_MUTED, bar_bg);
    }
    put_bar_text(snapshot, row, status_start, status, status_color, bar_bg);

    let caret_column = (input_start + visible_width).min(columns - 1);
    snapshot.cursor = Some(CursorView {
        column: caret_column,
        row,
        shape: CursorShape::Beam,
    });
    Some((caret_column, row))
}

/// Draw the modal settings sheet into synthetic bottom rows. The affected
/// snapshot is discarded after presentation; the shell's own screen, cursor
/// and selection are never edited by this function. Returns the first row of
/// the sheet for layout tests.
pub fn overlay_settings(
    snapshot: &mut FrameSnapshot,
    view: &SettingsView<'_>,
    theme: &TerminalTheme,
) -> Option<usize> {
    let columns = snapshot.columns;
    let rows = snapshot.rows;
    if columns == 0 || rows == 0 {
        return None;
    }
    let height = rows.min(SETTINGS_PANEL_HEIGHT);
    let top = rows - height;
    let panel_bg = mix(theme.background, SETTINGS_PANEL_BG, 0.97);
    let selected_bg = mix(panel_bg, SETTINGS_SELECTED_BG, 0.9);
    for row in top..rows {
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, panel_bg);
    }

    let full_layout = height == SETTINGS_PANEL_HEIGHT;
    let (header_row, item_start, item_rows) = if full_layout {
        let border = "─".repeat(columns);
        put_bar_text(snapshot, top, 0, &border, SETTINGS_BORDER, panel_bg);
        (top + 1, top + 2, SETTINGS_ROW_COUNT)
    } else {
        (top, top + 1, height.saturating_sub(1))
    };

    let title = " RustShell 设置";
    put_bar_text(snapshot, header_row, 0, title, SETTINGS_TEXT, panel_bg);
    let title_width = display_width(title);
    if columns > title_width + 2 {
        let status = if view.failed {
            "保存失败"
        } else {
            view.status
        };
        let budget = columns - title_width - 2;
        let (visible, visible_width) = tail_to_width(status, budget);
        let status_color = if view.failed {
            SETTINGS_ERROR
        } else {
            SETTINGS_MUTED
        };
        put_bar_text(
            snapshot,
            header_row,
            columns - visible_width,
            &visible,
            status_color,
            panel_bg,
        );
    }

    let selected = view.selected.min(SETTINGS_ROW_COUNT - 1);
    let first_item = selected.saturating_sub(item_rows.saturating_sub(1));
    for slot in 0..item_rows {
        let item = first_item + slot;
        if item >= SETTINGS_ROW_COUNT {
            break;
        }
        let row = item_start + slot;
        let selected = item == selected;
        let row_bg = if selected { selected_bg } else { panel_bg };
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, row_bg);
        if selected {
            put_bar_text(snapshot, row, 1, ">", SETTINGS_TEXT, row_bg);
        }
        let label = settings_row_label(item);
        let label_color = if selected {
            SETTINGS_TEXT
        } else {
            SETTINGS_MUTED
        };
        let label_column = 3.min(columns.saturating_sub(1));
        put_bar_text(snapshot, row, label_column, label, label_color, row_bg);
        let value = settings_row_value(view.settings, item);
        let value_width = display_width(&value);
        let label_width = display_width(label);
        let value_column = columns.saturating_sub(value_width + 2);
        if value_column >= label_column + label_width + 2 {
            put_bar_text(snapshot, row, value_column, &value, SETTINGS_TEXT, row_bg);
        } else if label_column + label_width + 1 < columns {
            put_bar_text(
                snapshot,
                row,
                label_column + label_width + 1,
                &value,
                SETTINGS_TEXT,
                row_bg,
            );
        }
    }

    if full_layout {
        let footer_row = top + SETTINGS_PANEL_HEIGHT - 1;
        if view.failed {
            let budget = columns.saturating_sub(2);
            if budget > 0 {
                let (visible, visible_width) = tail_to_width(view.status, budget);
                put_bar_text(snapshot, footer_row, 1, &visible, SETTINGS_ERROR, panel_bg);
                let _ = visible_width;
            }
        } else {
            let hint = "↑↓ 选择   ←→ 调整   Enter 切换   Esc 关闭";
            put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_MUTED, panel_bg);
        }
    }
    snapshot.cursor = None;
    Some(top)
}

/// Draw the custom color-role editor into synthetic bottom rows. The selected
/// role and active RGB channel are visible, and long lists scroll so the
/// selection is always on screen. The underlying terminal, cursor and
/// selection are left untouched by this presentation pass.
pub fn overlay_theme_editor(
    snapshot: &mut FrameSnapshot,
    view: &ThemeEditorView<'_>,
    theme: &TerminalTheme,
) -> Option<usize> {
    let columns = snapshot.columns;
    let rows = snapshot.rows;
    if columns == 0 || rows == 0 {
        return None;
    }
    let full_height = THEME_EDITOR_VISIBLE_ROWS + 3;
    let height = rows.min(full_height);
    let top = rows - height;
    let panel_bg = mix(theme.background, SETTINGS_PANEL_BG, 0.97);
    let selected_bg = mix(panel_bg, SETTINGS_SELECTED_BG, 0.9);
    for row in top..rows {
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, panel_bg);
    }

    let full_layout = height == full_height;
    let (header_row, item_start, item_rows) = if full_layout {
        let border = "─".repeat(columns);
        put_bar_text(snapshot, top, 0, &border, SETTINGS_BORDER, panel_bg);
        (top + 1, top + 2, THEME_EDITOR_VISIBLE_ROWS)
    } else {
        (top, top + 1, height.saturating_sub(1))
    };

    let title = format!(
        " RustShell 自定义配色 · Ctrl+Z 撤 {} / Ctrl+Y 重 {}",
        view.editor.undo_depth(),
        view.editor.redo_depth()
    );
    put_bar_text(snapshot, header_row, 0, &title, SETTINGS_TEXT, panel_bg);
    let title_width = display_width(&title);
    let selected = view.editor.selected().min(THEME_COLOR_COUNT - 1);
    let channel = view.editor.channel();
    let selected_hex = theme_color(view.theme, selected).unwrap_or("");
    let right = if let Some(draft) = view.editor.hex_draft() {
        let shown = if draft.starts_with('#') {
            draft.to_owned()
        } else {
            format!("#{draft}")
        };
        format!("{} · 输入 {shown}_", color_label(selected))
    } else {
        format!("{} 通道 · {selected_hex}", channel.label())
    };
    let right_width = display_width(&right);
    if columns > title_width + right_width + 1 {
        put_bar_text(
            snapshot,
            header_row,
            columns - right_width - 1,
            &right,
            SETTINGS_TEXT,
            panel_bg,
        );
    }

    let first_item = selected.saturating_sub(item_rows.saturating_sub(1));
    for slot in 0..item_rows {
        let item = first_item + slot;
        if item >= THEME_COLOR_COUNT {
            break;
        }
        let row = item_start + slot;
        let is_selected = item == selected;
        let row_bg = if is_selected { selected_bg } else { panel_bg };
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, row_bg);
        if is_selected {
            put_bar_text(snapshot, row, 1, ">", SETTINGS_TEXT, row_bg);
        }
        let label_color = if is_selected {
            SETTINGS_TEXT
        } else {
            SETTINGS_MUTED
        };
        let label_column = 3.min(columns.saturating_sub(1));
        let label = color_label(item);
        put_bar_text(snapshot, row, label_column, label, label_color, row_bg);
        let value = theme_color(view.theme, item).unwrap_or("");
        let value_width = display_width(value);
        let value_column = columns.saturating_sub(value_width + 2);
        let label_end = label_column + display_width(label);
        if value_column >= label_end + 2 {
            put_bar_text(snapshot, row, value_column, value, SETTINGS_TEXT, row_bg);
        } else if label_end + 1 < columns {
            put_bar_text(snapshot, row, label_end + 1, value, SETTINGS_TEXT, row_bg);
        }
    }

    if full_layout {
        let footer_row = top + full_height - 1;
        if let Some(error) = view.editor.hex_error() {
            let budget = columns.saturating_sub(2);
            if budget > 0 {
                let (visible, _) = tail_to_width(error, budget);
                put_bar_text(snapshot, footer_row, 1, &visible, SETTINGS_ERROR, panel_bg);
            }
        } else if view.editor.hex_draft().is_some() {
            let hint = "输入 3/6 位十六进制 · Enter 应用 · Esc 取消 · Backspace 删除";
            put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_MUTED, panel_bg);
        } else if view.failed {
            let budget = columns.saturating_sub(2);
            if budget > 0 {
                let (visible, _) = tail_to_width(view.status, budget);
                put_bar_text(snapshot, footer_row, 1, &visible, SETTINGS_ERROR, panel_bg);
            }
        } else {
            let hint = "↑↓ 颜色  Tab 通道  ←→ ±16  E/F2 输入色值  R 还原  Enter/Esc 返回";
            put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_MUTED, panel_bg);
        }
    }
    snapshot.cursor = None;
    Some(top)
}

fn paint_overlay_row(snapshot: &mut FrameSnapshot, row: usize, fg: RgbColor, bg: RgbColor) {
    let columns = snapshot.columns;
    if row >= snapshot.rows || columns == 0 {
        return;
    }
    for column in 0..columns {
        let cell = &mut snapshot.cells[row * columns + column];
        cell.text.clear();
        cell.text.push(' ');
        cell.fg = fg;
        cell.bg = bg;
        cell.attrs = CellAttributes::default();
        cell.selected = false;
        cell.search = None;
    }
}

/// Draw the modal new-tab profile menu into synthetic bottom rows. Long
/// profile lists scroll with the selection; the underlying terminal and its
/// cursor remain untouched after presentation.
pub fn overlay_profile_picker(
    snapshot: &mut FrameSnapshot,
    view: &ProfilePickerView<'_>,
    theme: &TerminalTheme,
) -> Option<usize> {
    let columns = snapshot.columns;
    let rows = snapshot.rows;
    if columns == 0 || rows == 0 || view.entries.is_empty() {
        return None;
    }
    let visible_entries = view.entries.len().min(PROFILE_PICKER_VISIBLE_ROWS);
    let full_height = visible_entries + 3;
    let height = rows.min(full_height);
    let top = rows - height;
    let panel_bg = mix(theme.background, SETTINGS_PANEL_BG, 0.97);
    let selected_bg = mix(panel_bg, SETTINGS_SELECTED_BG, 0.9);
    for row in top..rows {
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, panel_bg);
    }

    let full_layout = height == full_height;
    let (header_row, item_start, item_rows) = if full_layout {
        let border = "─".repeat(columns);
        put_bar_text(snapshot, top, 0, &border, SETTINGS_BORDER, panel_bg);
        (top + 1, top + 2, visible_entries)
    } else {
        (top, top + 1, height.saturating_sub(1))
    };

    let selected = view.selected.min(view.entries.len() - 1);
    let title = " RustShell 新建标签";
    put_bar_text(snapshot, header_row, 0, title, SETTINGS_TEXT, panel_bg);
    let title_width = display_width(title);
    if columns > title_width + 2 {
        let count = format!("{}/{}", selected + 1, view.entries.len());
        let count_width = display_width(&count);
        if count_width + 1 < columns - title_width {
            put_bar_text(
                snapshot,
                header_row,
                columns - count_width,
                &count,
                SETTINGS_MUTED,
                panel_bg,
            );
        }
    }

    let first_item = selected.saturating_sub(item_rows.saturating_sub(1));
    for slot in 0..item_rows {
        let item = first_item + slot;
        let Some(profile) = view.entries.get(item) else {
            break;
        };
        let row = item_start + slot;
        let is_selected = item == selected;
        let row_bg = if is_selected { selected_bg } else { panel_bg };
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, row_bg);
        if is_selected {
            put_bar_text(snapshot, row, 1, ">", SETTINGS_TEXT, row_bg);
        }
        let label_color = if is_selected {
            SETTINGS_TEXT
        } else {
            SETTINGS_MUTED
        };
        let label_column = 3.min(columns.saturating_sub(1));
        let id_width = display_width(&profile.id);
        let id_column = columns.saturating_sub(id_width + 2);
        if id_width > 0 && id_column >= label_column + 4 {
            let budget = id_column.saturating_sub(label_column + 2);
            let label = tab_label(&profile.name, budget);
            put_bar_text(snapshot, row, label_column, &label, label_color, row_bg);
            put_bar_text(
                snapshot,
                row,
                id_column,
                &profile.id,
                SETTINGS_MUTED,
                row_bg,
            );
        } else {
            let budget = columns.saturating_sub(label_column);
            let label = tab_label(&profile.name, budget);
            put_bar_text(snapshot, row, label_column, &label, label_color, row_bg);
        }
    }

    if full_layout {
        let footer_row = top + full_height - 1;
        let hint = "↑↓ 选择   Enter 新建标签   Esc 取消";
        put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_MUTED, panel_bg);
    }
    snapshot.cursor = None;
    Some(top)
}

/// Present the unsaved import report without touching terminal history,
/// cursor visibility, or the in-memory settings document.
pub fn overlay_wt_import(
    snapshot: &mut FrameSnapshot,
    view: &WtImportView<'_>,
    theme: &TerminalTheme,
) -> Option<usize> {
    let columns = snapshot.columns;
    let rows = snapshot.rows;
    if columns == 0 || rows == 0 {
        return None;
    }
    let height = rows.min(WT_IMPORT_PANEL_HEIGHT);
    let top = rows - height;
    let panel_bg = mix(theme.background, SETTINGS_PANEL_BG, 0.97);
    for row in top..rows {
        paint_overlay_row(snapshot, row, SETTINGS_MUTED, panel_bg);
    }
    let full_layout = height == WT_IMPORT_PANEL_HEIGHT;
    let (header_row, item_start, item_rows) = if full_layout {
        let border = "─".repeat(columns);
        put_bar_text(snapshot, top, 0, &border, SETTINGS_BORDER, panel_bg);
        (
            top + 1,
            top + 2,
            view.lines.len().min(WT_IMPORT_PANEL_HEIGHT - 3),
        )
    } else {
        (top, top + 1, height.saturating_sub(1).min(view.lines.len()))
    };

    let title = " RustShell 导入预览";
    put_bar_text(snapshot, header_row, 0, title, SETTINGS_TEXT, panel_bg);
    let title_width = display_width(title);
    let state = if view.error.is_some() {
        Some("保存失败")
    } else if view.saved {
        Some("已保存")
    } else {
        None
    };
    let counts = format!(
        "已导入 {} · 未支持 {} · 注意 {}",
        view.applied, view.unsupported, view.warnings
    );
    let mut right = match state {
        Some(state) => format!("{state} · {counts}"),
        None => counts,
    };
    if columns <= title_width + display_width(&right) + 2 {
        if let Some(state) = state {
            right = state.to_owned();
        }
    }
    let right_width = display_width(&right);
    if columns > title_width + right_width + 1 {
        let color = if view.error.is_some() {
            SETTINGS_ERROR
        } else {
            SETTINGS_MUTED
        };
        put_bar_text(
            snapshot,
            header_row,
            columns - right_width - 1,
            &right,
            color,
            panel_bg,
        );
    }

    for (slot, line) in view.lines.iter().take(item_rows).enumerate() {
        let row = item_start + slot;
        let color = if line.starts_with('[') {
            SETTINGS_TEXT
        } else {
            SETTINGS_MUTED
        };
        put_bar_text(
            snapshot,
            row,
            2.min(columns.saturating_sub(1)),
            line,
            color,
            panel_bg,
        );
    }

    if full_layout {
        let footer_row = top + WT_IMPORT_PANEL_HEIGHT - 1;
        if let Some(error) = view.error {
            let budget = columns.saturating_sub(2);
            if budget > 0 {
                let (visible, _) = tail_to_width(error, budget);
                put_bar_text(snapshot, footer_row, 1, &visible, SETTINGS_ERROR, panel_bg);
            }
        } else if view.saved {
            let hint = "已保存；重启后应用外观与会话设置，Esc 关闭。";
            put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_TEXT, panel_bg);
        } else {
            let hint = if view.has_previous || view.has_next {
                "↑↓/PgUp/PgDn 滚动   Home/End 首尾   Enter 保存导入   Esc 取消"
            } else {
                "Enter 保存导入   Esc 取消"
            };
            put_bar_text(snapshot, footer_row, 1, hint, SETTINGS_MUTED, panel_bg);
        }
    }
    snapshot.cursor = None;
    Some(top)
}

fn display_width(text: &str) -> usize {
    text.chars()
        .map(|character| UnicodeWidthChar::width(character).unwrap_or(0))
        .sum()
}

/// Keep the newest part of a long query visible because that is where typing
/// and IME composition happen. Truncation always inserts a one-column ellipsis.
fn tail_to_width(text: &str, max_width: usize) -> (String, usize) {
    if max_width == 0 {
        return (String::new(), 0);
    }
    let total = display_width(text);
    if total <= max_width {
        return (text.to_owned(), total);
    }
    let budget = max_width - 1;
    if budget == 0 {
        return (String::from("…"), 1);
    }
    let mut tail = Vec::new();
    let mut used = 0;
    for character in text.chars().rev() {
        let width = UnicodeWidthChar::width(character).unwrap_or(0);
        if used + width > budget {
            break;
        }
        used += width;
        tail.push(character);
    }
    tail.reverse();
    let mut visible = String::from("…");
    visible.extend(tail);
    (visible, used + 1)
}

/// Fit a tab title into a conservative column budget. CJK titles consume two
/// columns per glyph, so the label cannot paint into a neighbouring tab.
fn tab_label(text: &str, budget: usize) -> String {
    if budget == 0 {
        return String::new();
    }
    let mut collected = String::new();
    let mut used = 0;
    let mut clipped = false;
    for character in text.chars().filter(|character| !character.is_control()) {
        let width = UnicodeWidthChar::width(character).unwrap_or(0);
        if used + width > budget {
            clipped = true;
            break;
        }
        used += width;
        collected.push(character);
    }
    if !clipped {
        return collected;
    }
    let keep = budget.saturating_sub(1);
    let mut visible = String::new();
    let mut used = 0;
    for character in collected.chars() {
        let width = UnicodeWidthChar::width(character).unwrap_or(0);
        if used + width > keep {
            break;
        }
        used += width;
        visible.push(character);
    }
    visible.push('…');
    visible
}

fn put_bar_text(
    snapshot: &mut FrameSnapshot,
    row: usize,
    start_column: usize,
    text: &str,
    fg: RgbColor,
    bg: RgbColor,
) {
    let columns = snapshot.columns;
    if row >= snapshot.rows || columns == 0 {
        return;
    }
    let mut column = start_column;
    let row_start = row * columns;
    for character in text.chars() {
        let width = UnicodeWidthChar::width(character).unwrap_or(0);
        if width == 0 {
            if column > start_column {
                let mut target = row_start + column - 1;
                if snapshot.cells[target].attrs.wide_spacer && target > row_start {
                    target -= 1;
                }
                snapshot.cells[target].text.push(character);
            }
            continue;
        }
        if column.saturating_add(width) > columns {
            break;
        }
        let index = row_start + column;
        {
            let cell = &mut snapshot.cells[index];
            cell.text.clear();
            cell.text.push(character);
            cell.fg = fg;
            cell.bg = bg;
            cell.attrs = CellAttributes::default();
            cell.attrs.wide = width == 2;
            cell.selected = false;
            cell.search = None;
        }
        if width == 2 {
            let spacer = &mut snapshot.cells[index + 1];
            spacer.text.clear();
            spacer.fg = fg;
            spacer.bg = bg;
            spacer.attrs = CellAttributes::default();
            spacer.attrs.wide_spacer = true;
            spacer.selected = false;
            spacer.search = None;
        }
        column += width;
    }
}

// Low-level rectangle primitive: eight explicit arguments keep each call site
// readable and avoid allocating a temporary rectangle value per quad.
#[allow(clippy::too_many_arguments)]
fn push_rect(
    quads: &mut Vec<QuadVertex>,
    width: u32,
    height: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: RgbColor,
) {
    let w = width as f32;
    let h = height as f32;
    let [r, g, b] = linear(color);
    let c = [r, g, b, 1.0];
    let ndc = |x: f32, y: f32| [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0];
    let tl = ndc(x0, y0);
    let tr = ndc(x1, y0);
    let br = ndc(x1, y1);
    let bl = ndc(x0, y1);
    quads.push(QuadVertex {
        position: tl,
        color: c,
    });
    quads.push(QuadVertex {
        position: tr,
        color: c,
    });
    quads.push(QuadVertex {
        position: br,
        color: c,
    });
    quads.push(QuadVertex {
        position: tl,
        color: c,
    });
    quads.push(QuadVertex {
        position: br,
        color: c,
    });
    quads.push(QuadVertex {
        position: bl,
        color: c,
    });
}

fn mix(base: RgbColor, overlay: RgbColor, amount: f32) -> RgbColor {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    RgbColor::new(
        channel(base.r, overlay.r),
        channel(base.g, overlay.g),
        channel(base.b, overlay.b),
    )
}

fn linear(color: RgbColor) -> [f32; 3] {
    fn channel(value: u8) -> f32 {
        let v = value as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    [channel(color.r), channel(color.g), channel(color.b)]
}

fn linear_rgba(color: RgbColor) -> [f32; 4] {
    let [r, g, b] = linear(color);
    [r, g, b, 1.0]
}

#[cfg(test)]
mod tests {
    use super::{
        overflow_button_at, overlay_profile_picker, overlay_settings, overlay_theme_editor,
        overlay_wt_import, tab_capacity_for_width, tab_hit_at, tab_label, tab_slot_at,
        ProfilePickerView, SettingsView, TabOverflowButton, ThemeEditorView, WtImportView,
    };
    use crate::theme_editor::{ThemeColorEditor, THEME_EDITOR_VISIBLE_ROWS};
    use crate::wt_import_ui::{WT_IMPORT_PANEL_HEIGHT, WT_IMPORT_VISIBLE_LINES};
    use rustshell_settings::{Profile, Settings};
    use rustshell_term_core::{FrameSnapshot, Terminal, TerminalTheme};

    #[test]
    fn tab_labels_respect_ascii_cjk_and_control_character_budgets() {
        assert_eq!(tab_label("pwsh", 16), "pwsh");
        assert_eq!(tab_label("a\nb\tc", 16), "abc");
        assert_eq!(tab_label("终端标签", 16), "终端标签");
        assert_eq!(tab_label("终端标签终端标签终端标签", 16), "终端标签终端标…");
        assert_eq!(tab_label("0123456789abcdefgh", 16), "0123456789abcde…");
        assert_eq!(tab_label("anything", 0), "");
    }

    fn row_text(snapshot: &FrameSnapshot, row: usize) -> String {
        snapshot.cells[row * snapshot.columns..(row + 1) * snapshot.columns]
            .iter()
            .map(|cell| cell.text.as_str())
            .collect()
    }

    #[test]
    fn wt_import_overlay_previews_scroll_state_success_failure_and_compact_grids() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        terminal.feed(b"import fixture\r\nprompt> ");
        let original = terminal.snapshot();
        let mut lines: Vec<String> = (0..12)
            .map(|index| format!("[已导入] 字段 {index}"))
            .collect();
        lines[0] = "来源：fixture/settings.json".to_owned();
        lines[11] = "[未支持] actions：快捷键动作保留原样".to_owned();
        let mut snapshot = original.clone();
        let top = overlay_wt_import(
            &mut snapshot,
            &WtImportView {
                lines: &lines[..WT_IMPORT_VISIBLE_LINES],
                applied: 14,
                unsupported: 1,
                warnings: 2,
                saved: false,
                error: None,
                has_previous: false,
                has_next: true,
            },
            &TerminalTheme::default(),
        );
        assert_eq!(top, Some(24 - WT_IMPORT_PANEL_HEIGHT));
        assert!(row_text(&snapshot, 11).starts_with("────"));
        let header = row_text(&snapshot, 12);
        assert!(header.contains("RustShell 导入预览"));
        assert!(header.contains("已导入 14"));
        assert!(header.contains("未支持 1"));
        assert!(header.contains("注意 2"));
        assert!(row_text(&snapshot, 13).contains("fixture/settings.json"));
        assert!(row_text(&snapshot, 22).contains("字段 9"));
        let footer = row_text(&snapshot, 23);
        assert!(footer.contains("PgDn"));
        assert!(footer.contains("Enter 保存导入"));
        assert!(footer.contains("Esc 取消"));
        assert!(snapshot.cursor.is_none());
        assert_eq!(terminal.snapshot().cells, original.cells);

        snapshot = original.clone();
        overlay_wt_import(
            &mut snapshot,
            &WtImportView {
                lines: &lines[2..],
                applied: 14,
                unsupported: 1,
                warnings: 2,
                saved: true,
                error: None,
                has_previous: true,
                has_next: false,
            },
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("已保存"));
        assert!(row_text(&snapshot, 22).contains("[未支持] actions"));
        assert!(row_text(&snapshot, 23).contains("重启后应用外观与会话设置"));
        assert!(snapshot.cursor.is_none());

        snapshot = original.clone();
        let error = "保存失败：访问被拒绝，末尾 WT_SAVE_42";
        overlay_wt_import(
            &mut snapshot,
            &WtImportView {
                lines: &lines[..WT_IMPORT_VISIBLE_LINES],
                applied: 14,
                unsupported: 1,
                warnings: 2,
                saved: false,
                error: Some(error),
                has_previous: false,
                has_next: true,
            },
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("保存失败"));
        assert!(row_text(&snapshot, 23).contains("WT_SAVE_42"));
        assert!(snapshot.cursor.is_none());

        for (columns, rows) in [(1, 1), (8, 2), (20, 4), (80, 10), (80, 13)] {
            let mut tiny = Terminal::new(columns, rows, 10, TerminalTheme::default()).snapshot();
            let top = overlay_wt_import(
                &mut tiny,
                &WtImportView {
                    lines: &lines[..WT_IMPORT_VISIBLE_LINES],
                    applied: 14,
                    unsupported: 1,
                    warnings: 2,
                    saved: false,
                    error: Some(error),
                    has_previous: false,
                    has_next: true,
                },
                &TerminalTheme::default(),
            );
            assert_eq!(
                top,
                Some(rows.saturating_sub(rows.min(WT_IMPORT_PANEL_HEIGHT)))
            );
            assert!(tiny.cursor.is_none());
        }
    }

    #[test]
    fn settings_sheet_is_synthetic_and_shows_selected_row_and_status() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        terminal.feed(b"prompt\r\nhello");
        let original = terminal.snapshot();
        let mut snapshot = original.clone();
        let mut settings = Settings::default();
        settings.terminal.cursor_style = rustshell_settings::CursorStyle::Beam;
        settings.appearance.font_family = "Consolas".to_owned();
        let view = SettingsView {
            settings: &settings,
            selected: 3,
            status: "已保存",
            failed: false,
        };
        assert_eq!(
            overlay_settings(&mut snapshot, &view, &TerminalTheme::default()),
            Some(9)
        );
        assert_eq!(snapshot.cells[..9 * 80], original.cells[..9 * 80]);
        assert!(row_text(&snapshot, 9).starts_with("────"));
        assert!(row_text(&snapshot, 10).contains("RustShell 设置"));
        assert!(row_text(&snapshot, 10).contains("已保存"));
        let selected = row_text(&snapshot, 14);
        assert!(selected.contains("> 光标样式"));
        assert!(selected.contains("细线"));
        assert!(row_text(&snapshot, 15).contains("选中即复制"));
        assert!(row_text(&snapshot, 16).contains("光标闪烁"));
        assert!(row_text(&snapshot, 17).contains("回滚缓冲"));
        assert!(row_text(&snapshot, 17).contains("10,000 行"));
        assert!(row_text(&snapshot, 18).contains("字体"));
        assert!(row_text(&snapshot, 18).contains("Consolas"));
        assert!(row_text(&snapshot, 19).contains("配色"));
        assert!(row_text(&snapshot, 19).contains("暗色"));
        assert!(row_text(&snapshot, 20).contains("右键粘贴"));
        assert!(row_text(&snapshot, 20).trim_end().ends_with("关"));
        assert!(row_text(&snapshot, 21).contains("导入 WT 配置"));
        assert!(row_text(&snapshot, 21).contains("Enter 预览"));
        assert!(row_text(&snapshot, 22).contains("自定义颜色"));
        assert!(row_text(&snapshot, 22).contains("Enter 编辑"));
        let footer = row_text(&snapshot, 23);
        assert!(footer.contains("Esc 关闭"));
        assert!(snapshot.cursor.is_none());
        assert_eq!(terminal.snapshot().cells, original.cells);
    }

    #[test]
    fn settings_sheet_surfaces_tail_of_long_errors_and_handles_short_or_tiny_grids() {
        let terminal = Terminal::new(30, 15, 100, TerminalTheme::default());
        let mut snapshot = terminal.snapshot();
        let settings = Settings::default();
        let long_error = "保存失败：这是一个很长的错误信息，末尾应当保留 OS_CODE_42";
        overlay_settings(
            &mut snapshot,
            &SettingsView {
                settings: &settings,
                selected: 4,
                status: long_error,
                failed: true,
            },
            &TerminalTheme::default(),
        );
        // Fifteen rows exactly fit the full sheet, including its border
        // and footer; the header and footer stay distinct at this boundary.
        assert!(row_text(&snapshot, 0).starts_with("────"));
        assert!(row_text(&snapshot, 1).contains("保存失败"));
        assert!(row_text(&snapshot, 14).contains("OS_CODE_42"));

        for (columns, rows) in [(1, 1), (4, 2), (12, 4), (20, 4), (20, 6), (20, 7)] {
            let mut tiny = Terminal::new(columns, rows, 10, TerminalTheme::default()).snapshot();
            let top = overlay_settings(
                &mut tiny,
                &SettingsView {
                    settings: &settings,
                    selected: 4,
                    status: long_error,
                    failed: true,
                },
                &TerminalTheme::default(),
            );
            assert_eq!(top, Some(rows.saturating_sub(rows.min(15))));
            if columns == 20 && rows == 4 {
                assert!(row_text(&tiny, 3).contains('>'));
                assert!(row_text(&tiny, 3).contains("选中即复制"));
            }
            assert!(tiny.cursor.is_none());
        }
    }

    #[test]
    fn theme_editor_overlay_shows_channel_scrolls_twenty_roles_and_keeps_footer_visible() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        terminal.feed(b"prompt\r\nhello");
        let original = terminal.snapshot();
        let mut snapshot = original.clone();
        let settings = Settings::default();
        let mut editor = ThemeColorEditor::new();
        fn view<'a>(
            editor: &'a ThemeColorEditor,
            settings: &'a Settings,
            status: &'a str,
            failed: bool,
        ) -> ThemeEditorView<'a> {
            ThemeEditorView {
                editor,
                theme: &settings.appearance.theme,
                status,
                failed,
            }
        }
        let top = overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        assert_eq!(top, Some(24 - (THEME_EDITOR_VISIBLE_ROWS + 3)));
        assert_eq!(snapshot.cells[..11 * 80], original.cells[..11 * 80]);
        assert!(row_text(&snapshot, 11).starts_with("────"));
        let header = row_text(&snapshot, 12);
        assert!(header.contains("RustShell 自定义配色"));
        assert!(header.contains("Ctrl+Z 撤 0 / Ctrl+Y 重 0"));
        assert!(header.contains("R 通道"));
        assert!(header.contains("#f0f0fa"));
        let selected = row_text(&snapshot, 13);
        assert!(selected.contains("> 前景"));
        assert!(selected.contains("#f0f0fa"));
        assert!(row_text(&snapshot, 14).contains("背景"));
        assert!(row_text(&snapshot, 14).contains("#000000"));
        assert!(row_text(&snapshot, 17).contains("ANSI 0"));
        assert!(row_text(&snapshot, 17).contains("#17171b"));
        assert!(row_text(&snapshot, 22).contains("ANSI 5"));
        assert!(row_text(&snapshot, 23).contains("Tab 通道"));
        assert!(row_text(&snapshot, 23).contains("±16"));
        assert!(row_text(&snapshot, 23).contains("E/F2 输入色值"));
        assert!(row_text(&snapshot, 23).contains("R 还原"));
        assert!(row_text(&snapshot, 23).contains("Enter/Esc 返回"));
        assert!(snapshot.cursor.is_none());
        assert_eq!(terminal.snapshot().cells, original.cells);

        // Direct hex entry keeps the selected role visible, echoes the draft
        // with its insertion marker, and gives input errors priority over the
        // previous saved status until the draft is corrected or cancelled.
        assert!(editor.begin_hex_input());
        assert!(editor.push_hex_char('#'));
        assert!(editor.push_hex_char('2'));
        assert!(editor.push_hex_char('A'));
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        let header = row_text(&snapshot, 12);
        assert!(header.contains("前景 · 输入 #2a_"));
        let footer = row_text(&snapshot, 23);
        assert!(footer.contains("输入 3/6 位十六进制"));
        assert!(footer.contains("Enter 应用"));
        assert!(footer.contains("Esc 取消"));
        assert!(footer.contains("Backspace 删除"));
        assert!(!editor.push_hex_char('!'));
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("前景 · 输入 #2a_"));
        assert!(row_text(&snapshot, 23).contains("仅可输入 0–9、a–f 或开头的 #"));
        assert!(editor.cancel_hex_input());
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("R 通道"));
        assert!(row_text(&snapshot, 23).contains("E/F2 输入色值"));

        // Scroll the last palette slots into view and change to the blue
        // channel; the selected row stays pinned at the bottom of the slice.
        editor.select_last();
        assert!(editor.cycle_channel(false));
        assert!(editor.cycle_channel(false));
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        let header = row_text(&snapshot, 12);
        assert!(header.contains("B 通道"));
        assert!(header.contains("#ffffff"));
        assert!(row_text(&snapshot, 13).contains("ANSI 6"));
        let selected = row_text(&snapshot, 22);
        assert!(selected.contains("> ANSI 15"));
        assert!(selected.trim_end().ends_with("#ffffff"));

        // The header reports both history depths while browsing. Drafts keep
        // the history counts visible but leave the color input untouched.
        editor.record_committed_change(settings.appearance.theme.clone());
        editor.record_committed_change(settings.appearance.theme.clone());
        assert!(editor.confirm_undo(settings.appearance.theme.clone()));
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("Ctrl+Z 撤 1 / Ctrl+Y 重 1"));
        assert!(editor.begin_hex_input());
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, "已保存", false),
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 12).contains("Ctrl+Z 撤 1 / Ctrl+Y 重 1"));
        assert!(row_text(&snapshot, 12).contains("输入 #_"));
        assert!(editor.cancel_hex_input());

        let error = "保存失败：这是一段很长的错误诊断，末尾 KEEP_COLOR_42";
        snapshot = original.clone();
        overlay_theme_editor(
            &mut snapshot,
            &view(&editor, &settings, error, true),
            &TerminalTheme::default(),
        );
        assert!(row_text(&snapshot, 23).contains("KEEP_COLOR_42"));
        assert!(snapshot.cursor.is_none());

        for (columns, rows) in [(1, 1), (6, 2), (20, 4), (40, 9), (80, 13)] {
            let mut tiny = Terminal::new(columns, rows, 10, TerminalTheme::default()).snapshot();
            let top = overlay_theme_editor(
                &mut tiny,
                &view(&editor, &settings, error, true),
                &TerminalTheme::default(),
            );
            assert_eq!(
                top,
                Some(rows.saturating_sub(rows.min(THEME_EDITOR_VISIBLE_ROWS + 3)))
            );
            assert!(tiny.cursor.is_none());
        }
    }

    #[test]
    fn profile_picker_is_synthetic_shows_selection_and_ids() {
        let mut terminal = Terminal::new(80, 24, 100, TerminalTheme::default());
        terminal.feed(b"prompt\r\nhello");
        let original = terminal.snapshot();
        let entries = vec![
            Profile {
                id: "pwsh".into(),
                name: "PowerShell 7".into(),
                ..Profile::default()
            },
            Profile {
                id: "cmd".into(),
                name: "命令提示符".into(),
                ..Profile::default()
            },
            Profile {
                id: "bash".into(),
                name: "Git Bash".into(),
                ..Profile::default()
            },
        ];
        let mut snapshot = original.clone();
        let top = overlay_profile_picker(
            &mut snapshot,
            &ProfilePickerView {
                entries: &entries,
                selected: 1,
            },
            &TerminalTheme::default(),
        );
        assert_eq!(top, Some(18));
        assert_eq!(snapshot.cells[..18 * 80], original.cells[..18 * 80]);
        assert!(row_text(&snapshot, 18).starts_with("────"));
        let header = row_text(&snapshot, 19);
        assert!(header.contains("RustShell 新建标签"));
        assert!(header.ends_with(" 2/3"));
        assert!(row_text(&snapshot, 20).contains("PowerShell 7"));
        assert!(row_text(&snapshot, 20).contains("pwsh"));
        let selected = row_text(&snapshot, 21);
        assert!(selected.contains("> 命令提示符"));
        assert!(selected.trim_end().ends_with("cmd"));
        assert!(row_text(&snapshot, 22).contains("Git Bash"));
        let footer = row_text(&snapshot, 23);
        assert!(footer.contains("Enter 新建标签"));
        assert!(footer.contains("Esc 取消"));
        assert!(snapshot.cursor.is_none());
        assert_eq!(terminal.snapshot().cells, original.cells);
    }

    #[test]
    fn profile_picker_scrolls_long_lists_and_handles_tiny_grids() {
        let entries: Vec<Profile> = (0..12)
            .map(|index| Profile {
                id: format!("p{index}"),
                name: format!("Shell{index:02}"),
                ..Profile::default()
            })
            .collect();
        let terminal = Terminal::new(64, 24, 100, TerminalTheme::default());
        let original = terminal.snapshot();
        let mut snapshot = original.clone();
        let top = overlay_profile_picker(
            &mut snapshot,
            &ProfilePickerView {
                entries: &entries,
                selected: 10,
            },
            &TerminalTheme::default(),
        );
        assert_eq!(top, Some(13));
        assert!(row_text(&snapshot, 13).starts_with("────"));
        let header = row_text(&snapshot, 14);
        assert!(header.contains("RustShell 新建标签"));
        assert!(header.ends_with(" 11/12"));
        assert!(row_text(&snapshot, 15).contains("Shell03"));
        assert!(row_text(&snapshot, 22).contains("> Shell10"));
        assert!(row_text(&snapshot, 22).contains("p10"));
        assert!(!row_text(&snapshot, 22).contains("Shell11"));
        assert!(row_text(&snapshot, 23).contains("Esc 取消"));
        assert!(snapshot.cursor.is_none());
        assert_eq!(terminal.snapshot().cells, original.cells);

        for (columns, rows) in [(1, 1), (8, 2), (12, 3), (24, 5)] {
            let mut tiny = Terminal::new(columns, rows, 10, TerminalTheme::default()).snapshot();
            let top = overlay_profile_picker(
                &mut tiny,
                &ProfilePickerView {
                    entries: &entries,
                    selected: 10,
                },
                &TerminalTheme::default(),
            );
            assert_eq!(top, Some(rows.saturating_sub(rows.min(11))));
            assert!(tiny.cursor.is_none());
        }

        let unchanged = Terminal::new(24, 6, 10, TerminalTheme::default()).snapshot();
        let mut empty = unchanged.clone();
        assert_eq!(
            overlay_profile_picker(
                &mut empty,
                &ProfilePickerView {
                    entries: &[],
                    selected: 0,
                },
                &TerminalTheme::default(),
            ),
            None
        );
        assert_eq!(empty.cells, unchanged.cells);
        assert_eq!(empty.cursor, unchanged.cursor);

        let mut narrow = Terminal::new(24, 8, 10, TerminalTheme::default()).snapshot();
        overlay_profile_picker(
            &mut narrow,
            &ProfilePickerView {
                entries: &[Profile {
                    id: "cmd".into(),
                    name: "一个很长很长的命令提示符配置名称".into(),
                    ..Profile::default()
                }],
                selected: 0,
            },
            &TerminalTheme::default(),
        );
        let row = row_text(&narrow, 6);
        assert!(row.contains('…'));
        assert!(row.trim_end().ends_with("cmd"));
        assert!(!row.contains("配置名称"));
    }

    #[test]
    fn tab_slots_keep_whole_cells_and_leave_no_unreachable_sliver() {
        assert_eq!(tab_capacity_for_width(0, 1.0), 1);
        assert_eq!(tab_capacity_for_width(195, 1.0), 1);
        assert_eq!(tab_capacity_for_width(196, 1.0), 1);
        assert_eq!(tab_capacity_for_width(391, 1.0), 1);
        assert_eq!(tab_capacity_for_width(392, 1.0), 2);
        assert_eq!(tab_capacity_for_width(1136, 1.0), 5);
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 0.0, 0.0), Some(0));
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 195.999, 31.999), Some(0));
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 196.0, 0.0), Some(1));
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 979.999, 0.0), Some(4));
        // 1136 px fits five whole 196 px slots. The remaining 156 px are
        // outside the hit model instead of becoming a clipped sixth tab.
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 980.0, 0.0), None);
        assert_eq!(tab_hit_at(1136, 32.0, 1.0, 1000.0, 0.0), None);
        for (x, y) in [
            (-0.1, 0.0),
            (0.0, -0.1),
            (0.0, 32.0),
            (1136.0, 0.0),
            (f32::NAN, 0.0),
            (0.0, f32::INFINITY),
        ] {
            assert_eq!(tab_hit_at(1136, 32.0, 1.0, x, y), None);
        }
    }

    #[test]
    fn drag_slots_are_clamped_while_strip_hits_are_not() {
        assert_eq!(tab_slot_at(1136, 1.0, -30.0), Some(0));
        assert_eq!(tab_slot_at(1136, 1.0, 980.0), Some(4));
        assert_eq!(tab_slot_at(1136, 1.0, 1135.0), Some(4));
        assert_eq!(tab_slot_at(1136, 1.0, 5000.0), Some(4));
        assert_eq!(tab_slot_at(100, 1.0, 5000.0), Some(0));
        assert_eq!(tab_slot_at(1136, 1.0, f32::NAN), None);
    }

    #[test]
    fn overflow_hits_follow_scaled_edge_buttons() {
        assert_eq!(
            overflow_button_at(1136, 32.0, 1.0, 0.0, 0.0),
            Some(TabOverflowButton::Previous)
        );
        assert_eq!(
            overflow_button_at(1136, 32.0, 1.0, 27.999, 31.999),
            Some(TabOverflowButton::Previous)
        );
        assert_eq!(overflow_button_at(1136, 32.0, 1.0, 28.0, 0.0), None);
        assert_eq!(
            overflow_button_at(1136, 32.0, 1.0, 1108.0, 0.0),
            Some(TabOverflowButton::Next)
        );
        assert_eq!(overflow_button_at(1136, 32.0, 1.0, 1107.999, 0.0), None);
        assert_eq!(overflow_button_at(1136, 32.0, 1.0, 1136.0, 0.0), None);
        assert_eq!(overflow_button_at(1136, 32.0, 1.0, 0.0, 32.0), None);
        assert_eq!(
            overflow_button_at(1420, 40.0, 1.25, 34.9, 0.0),
            Some(TabOverflowButton::Previous)
        );
        assert_eq!(overflow_button_at(1420, 40.0, 1.25, 35.0, 0.0), None);
        assert_eq!(
            overflow_button_at(1420, 40.0, 1.25, 1385.0, 0.0),
            Some(TabOverflowButton::Next)
        );
        assert_eq!(overflow_button_at(1420, 40.0, 1.25, 1384.9, 0.0), None);
        assert_eq!(overflow_button_at(1420, 40.0, 1.25, f32::NAN, 0.0), None);
    }
}
