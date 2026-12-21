//! Visual tokens for the GPUI shell.
//!
//! The interface follows the bundled SpaceX design analysis: pure black,
//! white and cool-white surfaces, hairlines instead of shadows, heavy
//! uppercase display type, and ghost outlined pill actions. Terminal content
//! keeps its own user-selected palette.

pub const CANVAS_NIGHT: u32 = 0x000000;
pub const CANVAS_NIGHT_SOFT: u32 = 0x0a0a0a;
pub const CANVAS_LIGHT: u32 = 0xffffff;
pub const CANVAS_COOL: u32 = 0xf0f0fa;
pub const HAIRLINE_ON_DARK: u32 = 0x3a3a3f;
pub const HAIRLINE_ON_LIGHT: u32 = 0xe0e0e8;
pub const ON_PRIMARY: u32 = 0xffffff;
pub const ON_PRIMARY_MUTE: u32 = 0xf0f0fa;
pub const INK: u32 = 0x000000;
pub const INK_MUTE: u32 = 0x5a5a5f;

/// Inter is the substitute explicitly recommended by the supplied brief when
/// D-DIN is unavailable. Terminal cells continue to use the profile's mono.
pub const FONT_DISPLAY: &str = "Inter";

pub const SETTINGS_MAX_WIDTH: f32 = 840.0;
pub const SETTINGS_VIEWPORT_GUTTER: f32 = 48.0;
pub const SETTINGS_MIN_WIDTH: f32 = 320.0;
pub const SETTINGS_ROW_HEIGHT: f32 = 44.0;
pub const SETTINGS_CONTROL_SIZE: f32 = 40.0;

/// Keep the dialog inside the viewport with a 24 px gutter on each side.
pub fn settings_sheet_width(viewport_width: f32) -> f32 {
    (viewport_width - SETTINGS_VIEWPORT_GUTTER).clamp(SETTINGS_MIN_WIDTH, SETTINGS_MAX_WIDTH)
}

/// Display pressure is reduced only on short windows so all ten controls and
/// their status/hints remain inside the flat sheet without a scroll region.
pub fn settings_display_size(viewport_height: f32) -> f32 {
    if viewport_height < 700.0 { 42.0 } else { 56.0 }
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
    fn text_and_outlined_actions_remain_legible_on_both_canvases() {
        for (foreground, background) in [
            (ON_PRIMARY, CANVAS_NIGHT),
            (ON_PRIMARY_MUTE, CANVAS_NIGHT_SOFT),
            (INK, CANVAS_COOL),
            (INK, CANVAS_LIGHT),
            (INK_MUTE, CANVAS_COOL),
            (ON_PRIMARY, CANVAS_NIGHT_SOFT),
        ] {
            assert!(
                contrast(foreground, background) >= 4.5,
                "#{foreground:06x} on #{background:06x} is too faint"
            );
        }
        assert!(contrast(ON_PRIMARY, CANVAS_NIGHT) >= 7.0);
        assert!(contrast(HAIRLINE_ON_LIGHT, CANVAS_LIGHT) >= 1.2);
    }

    #[test]
    fn settings_sheet_fits_the_viewport_and_keeps_controls_large() {
        assert_eq!(settings_sheet_width(1120.0), SETTINGS_MAX_WIDTH);
        assert_eq!(settings_sheet_width(720.0), 672.0);
        assert_eq!(settings_sheet_width(1.0), SETTINGS_MIN_WIDTH);
        assert!(settings_sheet_width(1120.0) <= 1120.0 - 48.0);
        assert_eq!(settings_display_size(720.0), 56.0);
        assert_eq!(settings_display_size(660.0), 42.0);
        const {
            assert!(SETTINGS_CONTROL_SIZE >= 40.0);
            assert!(SETTINGS_CONTROL_SIZE < SETTINGS_ROW_HEIGHT);
        }
        assert_eq!(SETTINGS_VIEWPORT_GUTTER, 48.0);
    }
}
