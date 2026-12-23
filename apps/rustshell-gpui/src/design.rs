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
pub const NIGHT_CONTROL_HOVER: u32 = 0x2b2b36;
pub const NIGHT_CONTROL_ACTIVE: u32 = 0x3a3a47;
pub const CONTROL_OUTLINE: u32 = 0x6b6b78;

/// Inter is the substitute recommended by the supplied brief when D-DIN is
/// unavailable. Terminal cells use the configured monospace family.
pub const FONT_DISPLAY: &str = "Inter";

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
            (ON_PRIMARY_MUTE, NIGHT_CONTROL_HOVER),
            (ON_PRIMARY, NIGHT_CONTROL_ACTIVE),
        ] {
            assert!(
                contrast(foreground, background) >= 4.5,
                "#{foreground:06x} on #{background:06x} is too faint"
            );
        }
        assert!(contrast(ON_PRIMARY, CANVAS_NIGHT) >= 7.0);
        assert!(contrast(CONTROL_OUTLINE, CANVAS_NIGHT) >= 3.0);
    }
}
