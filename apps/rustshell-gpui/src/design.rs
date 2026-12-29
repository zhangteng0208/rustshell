//! Visual tokens for RustShell's native chrome.
//!
//! The interface follows the bundled SpaceX design analysis: pure black,
//! white and cool-white surfaces, hairlines instead of shadows, and heavy
//! uppercase display type. Terminal content keeps its own configured palette.

pub const CANVAS_NIGHT: u32 = 0x000000;
pub const CANVAS_NIGHT_SOFT: u32 = 0x0a0a0a;
pub const CANVAS_COOL: u32 = 0xf0f0fa;
pub const HAIRLINE_ON_DARK: u32 = 0x3a3a3f;
pub const ON_PRIMARY: u32 = 0xffffff;
pub const ON_PRIMARY_MUTE: u32 = 0xf0f0fa;
pub const NIGHT_CONTROL_ACTIVE: u32 = 0x3a3a47;
pub const CONTROL_OUTLINE: u32 = 0x6b6b78;
pub const BRAND_ORANGE: u32 = 0xfe7715;
pub const COMMAND_SURFACE: u32 = 0x141419;
pub const COMMAND_SURFACE_HOVER: u32 = 0x202028;
pub const COMMAND_INPUT: u32 = 0x111116;
pub const TEXT_MUTED_ON_DARK: u32 = 0xb8b8c4;

/// Inter is the substitute recommended by the supplied brief when D-DIN is
/// unavailable. Terminal cells use the configured monospace family.
pub const FONT_DISPLAY: &str = "Inter";
pub const FONT_MONO: &str = "JetBrains Mono";

/// Edge length of every circular chrome action: the session-sidebar toggle
/// and the top-right settings, update, command-library and window controls.
pub const CHROME_CONTROL_SIZE: f32 = 34.0;
/// Shared glyph box for the vector icons inside those controls.
pub const CHROME_GLYPH_SIZE: f32 = 16.0;
/// Hover and pressed fills shared by all circular chrome controls.
pub const CHROME_CONTROL_HOVER: u32 = 0x151515;
pub const CHROME_CONTROL_ACTIVE: u32 = 0x2a2a30;

/// The single circular outline button used by every action in the top-right
/// chrome. Callers add the glyph, hint and click handler; size, outline and
/// hover/pressed feedback stay identical across all six actions.
pub(crate) fn chrome_control(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .id(id)
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .w(px(CHROME_CONTROL_SIZE))
        .h(px(CHROME_CONTROL_SIZE))
        .rounded(px(999.0))
        .border_1()
        .border_color(rgb(HAIRLINE_ON_DARK))
        .bg(rgb(CANVAS_NIGHT))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(rgb(CHROME_CONTROL_HOVER))
                .border_color(rgb(ON_PRIMARY_MUTE))
        })
        .active(|style| {
            style
                .bg(rgb(CHROME_CONTROL_ACTIVE))
                .border_color(rgb(ON_PRIMARY))
        })
}

/// The white monochrome "×" shared by the window close button and the open
/// drawer state of the command-library control.
pub(crate) fn chrome_close_glyph() -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .font_family(FONT_DISPLAY)
        .text_size(px(21.0))
        .line_height(px(22.0))
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(rgb(ON_PRIMARY))
        .child("×")
}

/// Monochrome sidebar outline for the title-bar toggle. The filled left rail
/// shows an expanded sidebar; an unfilled rail shows it is collapsed.
pub(crate) fn chrome_sidebar_glyph(open: bool) -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .relative()
        .w(px(16.0))
        .h(px(14.0))
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(ON_PRIMARY))
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(2.0))
                .w(px(4.0))
                .h(px(8.0))
                .rounded(px(1.0))
                .when(open, |rail| rail.bg(rgb(ON_PRIMARY)))
                .when(!open, |rail| {
                    rail.border_1().border_color(rgb(CONTROL_OUTLINE))
                }),
        )
}

/// The white terminal-prompt mark that identifies the collapsed command
/// library. It uses the same monochrome treatment as the window glyphs.
pub(crate) fn chrome_terminal_glyph() -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .font_family(FONT_MONO)
        .text_size(px(13.0))
        .line_height(px(16.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(ON_PRIMARY))
        .child(">_")
}

/// Monochrome remote-terminal icon for the SSH trigger: an outlined display
/// with a compact prompt and stand. Drawn as vectors so the button needs no
/// font glyph or external icon asset.
pub(crate) fn chrome_ssh_glyph() -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    let stroke = || rgb(ON_PRIMARY);
    div()
        .relative()
        .w(px(18.0))
        .h(px(15.0))
        // Display bezel.
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(1.0))
                .w(px(16.0))
                .h(px(11.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(stroke()),
        )
        // Prompt chevron, built from overlapping steps for a crisp small size.
        .child(
            div()
                .absolute()
                .top(px(2.6))
                .left(px(3.8))
                .w(px(1.4))
                .h(px(1.1))
                .bg(stroke()),
        )
        .child(
            div()
                .absolute()
                .top(px(3.6))
                .left(px(4.8))
                .w(px(1.4))
                .h(px(1.1))
                .bg(stroke()),
        )
        .child(
            div()
                .absolute()
                .top(px(4.6))
                .left(px(5.8))
                .w(px(1.4))
                .h(px(1.1))
                .bg(stroke()),
        )
        .child(
            div()
                .absolute()
                .top(px(5.6))
                .left(px(4.8))
                .w(px(1.4))
                .h(px(1.1))
                .bg(stroke()),
        )
        .child(
            div()
                .absolute()
                .top(px(6.6))
                .left(px(3.8))
                .w(px(1.4))
                .h(px(1.1))
                .bg(stroke()),
        )
        // Terminal cursor.
        .child(
            div()
                .absolute()
                .top(px(6.6))
                .left(px(8.2))
                .w(px(4.0))
                .h(px(1.1))
                .bg(stroke()),
        )
        // Stand and foot.
        .child(
            div()
                .absolute()
                .top(px(11.0))
                .left(px(8.0))
                .w(px(2.0))
                .h(px(2.5))
                .bg(stroke()),
        )
        .child(
            div()
                .absolute()
                .top(px(13.5))
                .left(px(5.5))
                .w(px(7.0))
                .h(px(1.2))
                .rounded(px(0.6))
                .bg(stroke()),
        )
}

/// Monochrome container-whale mark for the Docker trigger and image rows.
/// The cargo boxes and hull are vectors, matching the nearby SSH glyph.
pub(crate) fn chrome_docker_glyph(color: u32) -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    let block = |left: f32, top: f32| {
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(3.0))
            .h(px(2.6))
            .rounded(px(0.4))
            .bg(rgb(color))
    };
    div()
        .relative()
        .w(px(18.0))
        .h(px(15.0))
        .child(block(11.1, 0.8))
        .child(block(3.1, 4.4))
        .child(block(7.1, 4.4))
        .child(block(11.1, 4.4))
        .child(block(3.1, 7.7))
        .child(block(7.1, 7.7))
        .child(block(11.1, 7.7))
        .child(
            div()
                .absolute()
                .left(px(0.6))
                .top(px(10.8))
                .w(px(16.5))
                .h(px(3.8))
                .rounded(px(1.9))
                .bg(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .left(px(15.6))
                .top(px(7.8))
                .w(px(2.0))
                .h(px(4.0))
                .rounded(px(1.0))
                .bg(rgb(color)),
        )
}

/// Thin outlined folder shared by the directory trigger, tree rows, and
/// directory actions. Its rounded stroke matches the settings and update
/// icons; the colour stays parameterised for white or orange treatment.
pub(crate) fn chrome_folder_glyph(color: u32) -> impl gpui::IntoElement {
    use gpui::{prelude::*, px, rgb, svg};

    svg()
        .path("icons/folder.svg")
        .w(px(18.0))
        .h(px(18.0))
        .text_color(rgb(color))
}

/// White plus drawn with the same thin, hard-edged strokes as the native
/// window glyphs. Used by the command-library add action.
pub(crate) fn chrome_plus_glyph() -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .relative()
        .w(px(14.0))
        .h(px(14.0))
        .child(
            div()
                .absolute()
                .top(px(6.0))
                .left(px(1.0))
                .w(px(12.0))
                .h(px(1.0))
                .bg(rgb(ON_PRIMARY)),
        )
        .child(
            div()
                .absolute()
                .top(px(1.0))
                .left(px(6.0))
                .w(px(1.0))
                .h(px(12.0))
                .bg(rgb(ON_PRIMARY)),
        )
}

/// A compact trash-can outline matching the monochrome window glyphs. The
/// colour is parameterised so the armed deletion state can accent the glyph
/// without changing the shared circular control's outline or feedback.
pub(crate) fn chrome_delete_glyph(color: u32) -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb};

    div()
        .relative()
        .w(px(12.0))
        .h(px(14.0))
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(3.5))
                .w(px(5.0))
                .h(px(1.0))
                .bg(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(0.0))
                .w(px(12.0))
                .h(px(1.0))
                .bg(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(4.0))
                .left(px(1.5))
                .w(px(9.0))
                .h(px(10.0))
                .rounded_b(px(2.0))
                .border_1()
                .border_color(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(6.0))
                .left(px(4.5))
                .w(px(1.0))
                .h(px(6.0))
                .bg(rgb(color)),
        )
        .child(
            div()
                .absolute()
                .top(px(6.0))
                .left(px(6.5))
                .w(px(1.0))
                .h(px(6.0))
                .bg(rgb(color)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(hex: u32) -> f64 {
        let channel = |shift: u32| {
            let value = ((hex >> shift) & 0xff) as f64 / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(foreground: u32, background: u32) -> f64 {
        let (light, dark) = {
            let a = luminance(foreground);
            let b = luminance(background);
            if a > b { (a, b) } else { (b, a) }
        };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn chrome_text_and_outlined_actions_remain_legible_on_dark_surfaces() {
        for (foreground, background) in [
            (ON_PRIMARY, CANVAS_NIGHT),
            (ON_PRIMARY_MUTE, CANVAS_NIGHT_SOFT),
            (CANVAS_COOL, CANVAS_NIGHT_SOFT),
            (ON_PRIMARY, NIGHT_CONTROL_ACTIVE),
            // Every top-right chrome action shares these two pressed states.
            (ON_PRIMARY, CHROME_CONTROL_HOVER),
            (ON_PRIMARY, CHROME_CONTROL_ACTIVE),
            (ON_PRIMARY_MUTE, CHROME_CONTROL_HOVER),
            (TEXT_MUTED_ON_DARK, CANVAS_NIGHT_SOFT),
            (TEXT_MUTED_ON_DARK, COMMAND_SURFACE),
            (TEXT_MUTED_ON_DARK, COMMAND_INPUT),
            (TEXT_MUTED_ON_DARK, COMMAND_SURFACE_HOVER),
            (BRAND_ORANGE, CANVAS_NIGHT_SOFT),
            (BRAND_ORANGE, COMMAND_SURFACE),
            (CANVAS_NIGHT, BRAND_ORANGE),
        ] {
            assert!(
                contrast(foreground, background) >= 4.5,
                "#{foreground:06x} on #{background:06x} is too faint"
            );
        }
        assert!(contrast(ON_PRIMARY, CANVAS_NIGHT) >= 7.0);
        assert!(contrast(CONTROL_OUTLINE, CANVAS_NIGHT) >= 3.0);
        assert!(contrast(CONTROL_OUTLINE, COMMAND_SURFACE) >= 3.0);
        assert!(contrast(CONTROL_OUTLINE, COMMAND_SURFACE_HOVER) >= 3.0);
    }
}
