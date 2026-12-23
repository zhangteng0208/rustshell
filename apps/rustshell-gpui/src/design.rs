//! Visual tokens for the GPUI shell.
//!
//! The interface follows the bundled SpaceX design analysis: pure black,
//! white and cool-white surfaces, hairlines instead of shadows, heavy
//! uppercase display type, and ghost outlined pill actions. Settings use a
//! small monochrome surface hierarchy so switches and select menus read as
//! real controls. Terminal content keeps its own user-selected palette.

pub const CANVAS_NIGHT: u32 = 0x000000;
pub const CANVAS_NIGHT_SOFT: u32 = 0x0a0a0a;
#[cfg(test)]
pub const CANVAS_LIGHT: u32 = 0xffffff;
pub const CANVAS_COOL: u32 = 0xf0f0fa;
pub const HAIRLINE_ON_DARK: u32 = 0x3a3a3f;
pub const ON_PRIMARY: u32 = 0xffffff;
pub const ON_PRIMARY_MUTE: u32 = 0xf0f0fa;
pub const INK: u32 = 0x000000;
#[cfg(test)]
pub const INK_MUTE: u32 = 0x5a5a5f;

/// Settings-only surface hierarchy. The modal stays monochrome: a near-black
/// sheet, slightly lighter control wells, and quiet raised hover states.
pub const NIGHT_PANEL: u32 = 0x111114;
pub const NIGHT_CONTROL: u32 = 0x18181d;
pub const NIGHT_CONTROL_HOVER: u32 = 0x2b2b36;
pub const NIGHT_CONTROL_ACTIVE: u32 = 0x3a3a47;
pub const NIGHT_ROW_SELECTED: u32 = 0x202027;
pub const NIGHT_MENU: u32 = 0x17171c;
pub const HAIRLINE_SUBTLE: u32 = 0x25252b;
pub const CONTROL_OUTLINE: u32 = 0x6b6b78;
pub const SWITCH_OFF: u32 = 0x303039;
/// Secondary copy on dark surfaces (contrast > 7:1 on the panel surface).
pub const ON_DARK_SECONDARY: u32 = 0xa7a7b3;

/// Inter is the substitute explicitly recommended by the supplied brief when
/// D-DIN is unavailable. Terminal cells continue to use the profile's mono.
pub const FONT_DISPLAY: &str = "Inter";

pub const SETTINGS_MAX_WIDTH: f32 = 920.0;
pub const SETTINGS_VIEWPORT_GUTTER: f32 = 48.0;
pub const SETTINGS_MIN_WIDTH: f32 = 320.0;
pub const SETTINGS_ROW_HEIGHT: f32 = 52.0;
pub const SETTINGS_CONTROL_SIZE: f32 = 40.0;
pub const SETTINGS_UPDATE_HEIGHT: f32 = 72.0;
pub const SETTINGS_UPDATE_GAP: f32 = 10.0;
pub const SETTINGS_GROUP_HEADER_HEIGHT: f32 = 48.0;
pub const SETTINGS_COLUMN_GAP: f32 = 18.0;
pub const SETTINGS_CARD_PADDING: f32 = 32.0;
pub const SETTINGS_MENU_OPTION_HEIGHT: f32 = 36.0;

const SETTINGS_PANEL_PADDING: f32 = 4.0;
const SETTINGS_PANEL_BORDER: f32 = 1.0;
const SETTINGS_ROW_GAP: f32 = 2.0;
const SETTINGS_MENU_CHROME_HEIGHT: f32 = 40.0;
const SETTINGS_MENU_GAP: f32 = 8.0;
const SETTINGS_MENU_SHEET_MARGIN: f32 = 8.0;
const SETTINGS_MENU_MAX_VISIBLE: usize = 6;

/// Keep the dialog inside the viewport with a 24 px gutter on each side.
pub fn settings_sheet_width(viewport_width: f32) -> f32 {
    (viewport_width - SETTINGS_VIEWPORT_GUTTER).clamp(SETTINGS_MIN_WIDTH, SETTINGS_MAX_WIDTH)
}

/// Display pressure is reduced only on short windows so the headline, controls
/// and status remain inside the flat sheet.
pub fn settings_display_size(viewport_height: f32) -> f32 {
    if viewport_height < 700.0 { 42.0 } else { 56.0 }
}

/// Fixed masthead height keeps the two-column control grid aligned. The
/// compact mode still leaves room for the full headline and subtitle.
pub fn settings_header_height(viewport_height: f32) -> f32 {
    if viewport_height < 700.0 {
        108.0
    } else {
        128.0
    }
}

/// Height of the two-column sheet before its viewport limit is applied.
pub fn settings_natural_height(viewport_height: f32) -> f32 {
    let compact = viewport_height < 700.0;
    let panel = 2.0 * (SETTINGS_PANEL_PADDING + SETTINGS_PANEL_BORDER)
        + SETTINGS_GROUP_HEADER_HEIGHT
        + 6.0 * SETTINGS_ROW_HEIGHT
        + 6.0 * SETTINGS_ROW_GAP;
    let body_bottom = if compact { 4.0 } else { 16.0 };
    let footer = if compact { 59.0 } else { 72.0 };
    settings_header_height(viewport_height)
        + panel
        + SETTINGS_UPDATE_GAP
        + SETTINGS_UPDATE_HEIGHT
        + body_bottom
        + footer
}

/// The scrim centres the clipped sheet; popovers use this same height and
/// origin so their available space is measured in viewport coordinates.
pub fn settings_card_height(viewport_height: f32) -> f32 {
    settings_natural_height(viewport_height).min((viewport_height - 24.0).max(240.0))
}

pub fn settings_card_top(viewport_height: f32) -> f32 {
    (viewport_height - settings_card_height(viewport_height)) / 2.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsMenuPlacement {
    pub top: f32,
    pub visible: usize,
    pub opens_above: bool,
}

/// Place a dropdown like a desktop popover: prefer opening below, flip above
/// when that reveals more choices, and only then window a long list.
pub fn settings_menu_placement(
    viewport_height: f32,
    menu_top_below_card: f32,
    option_count: usize,
) -> SettingsMenuPlacement {
    let desired = option_count.min(SETTINGS_MENU_MAX_VISIBLE);
    if desired == 0 {
        return SettingsMenuPlacement {
            top: menu_top_below_card,
            visible: 0,
            opens_above: false,
        };
    }
    let card_top = settings_card_top(viewport_height);
    let card_bottom = card_top + settings_card_height(viewport_height);
    let below_top = card_top + menu_top_below_card;
    let trigger_top = menu_top_below_card - SETTINGS_MENU_GAP - SETTINGS_CONTROL_SIZE;
    let trigger_top_in_viewport = card_top + trigger_top;
    let fit = |available: f32| -> usize {
        ((available - SETTINGS_MENU_CHROME_HEIGHT) / SETTINGS_MENU_OPTION_HEIGHT)
            .floor()
            .max(0.0) as usize
    };
    let fit_below = fit(card_bottom - below_top - SETTINGS_MENU_SHEET_MARGIN).min(desired);
    let fit_above =
        fit(trigger_top_in_viewport - card_top - SETTINGS_MENU_GAP - SETTINGS_MENU_SHEET_MARGIN)
            .min(desired);
    let opens_above = fit_below < desired && fit_above >= desired || fit_above > fit_below;
    let visible = if opens_above { fit_above } else { fit_below }.max(1);
    let height = SETTINGS_MENU_CHROME_HEIGHT + visible as f32 * SETTINGS_MENU_OPTION_HEIGHT;
    let top = if opens_above {
        trigger_top_in_viewport - SETTINGS_MENU_GAP - height
    } else {
        below_top
    };
    SettingsMenuPlacement {
        top,
        visible,
        opens_above,
    }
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
            (ON_PRIMARY, NIGHT_PANEL),
            (ON_PRIMARY_MUTE, NIGHT_PANEL),
            (ON_PRIMARY_MUTE, NIGHT_ROW_SELECTED),
            (ON_DARK_SECONDARY, NIGHT_PANEL),
            (ON_PRIMARY_MUTE, NIGHT_CONTROL),
            (ON_PRIMARY, NIGHT_CONTROL_HOVER),
            (ON_PRIMARY, NIGHT_CONTROL_ACTIVE),
            (ON_DARK_SECONDARY, NIGHT_CONTROL_HOVER),
        ] {
            assert!(
                contrast(foreground, background) >= 4.5,
                "#{foreground:06x} on #{background:06x} is too faint"
            );
        }
        assert!(contrast(ON_PRIMARY, CANVAS_NIGHT) >= 7.0);
        assert!(contrast(CONTROL_OUTLINE, NIGHT_CONTROL) >= 3.0);
    }

    #[test]
    fn settings_sheet_fits_the_viewport_and_keeps_controls_large() {
        assert_eq!(settings_sheet_width(1120.0), SETTINGS_MAX_WIDTH);
        assert_eq!(settings_sheet_width(720.0), 672.0);
        assert_eq!(settings_sheet_width(1.0), SETTINGS_MIN_WIDTH);
        assert!(settings_sheet_width(1120.0) <= 1120.0 - 48.0);
        assert_eq!(settings_display_size(720.0), 56.0);
        assert_eq!(settings_display_size(660.0), 42.0);
        assert_eq!(settings_header_height(720.0), 128.0);
        assert_eq!(settings_header_height(660.0), 108.0);
        const {
            assert!(SETTINGS_CONTROL_SIZE >= 40.0);
            assert!(SETTINGS_CONTROL_SIZE < SETTINGS_ROW_HEIGHT);
            assert!(SETTINGS_GROUP_HEADER_HEIGHT >= SETTINGS_CONTROL_SIZE);
            assert!(SETTINGS_COLUMN_GAP >= 16.0);
            assert!(SETTINGS_CARD_PADDING >= 24.0);
        }
        assert_eq!(SETTINGS_VIEWPORT_GUTTER, 48.0);
    }

    #[test]
    fn settings_dropdowns_stay_inside_the_sheet_and_viewport() {
        // Six terminal rows grow the sheet, while the compact masthead/footer
        // keep it within the 720px viewport. Theme has room for three choices.
        assert_eq!(settings_natural_height(720.0), 680.0);
        assert_eq!(settings_natural_height(660.0), 635.0);
        assert!(settings_natural_height(660.0) <= settings_card_height(660.0));
        let theme = settings_menu_placement(720.0, 453.0, 3);
        assert!(!theme.opens_above);
        assert_eq!(theme.visible, 3);
        assert_eq!(theme.top, 473.0);
        assert!(theme.top >= settings_card_top(720.0) + 8.0);
        assert!(
            theme.top + 40.0 + 3.0 * 36.0 <= settings_card_top(720.0) + settings_card_height(720.0)
        );

        // Twelve fonts remain windowed to six fully visible rows.
        let fonts = settings_menu_placement(720.0, 399.0, 12);
        assert!(!fonts.opens_above);
        assert_eq!(fonts.visible, 6);
        assert_eq!(fonts.top, 419.0);
        assert!(fonts.top + 40.0 + 6.0 * 36.0 < 720.0);

        // Near the bottom of the centered sheet, long menus flip above their
        // trigger rather than painting past the footer.
        let maximized = settings_menu_placement(1080.0, 760.0, 12);
        assert!(maximized.opens_above);
        assert_eq!(maximized.visible, 6);
        assert!(maximized.top > settings_card_top(1080.0));

        // The compact sheet still fits below its trigger at 660px; reducing
        // the window further flips it above instead of clipping the choices.
        let compact = settings_menu_placement(660.0, 425.0, 3);
        assert!(!compact.opens_above);
        assert_eq!(compact.visible, 3);
        assert_eq!(compact.top, 437.5);
        assert!(
            compact.top + 40.0 + 3.0 * 36.0
                <= settings_card_top(660.0) + settings_card_height(660.0)
        );
        let short = settings_menu_placement(600.0, 425.0, 3);
        assert!(short.opens_above);
        assert_eq!(short.visible, 3);
        assert!(short.top >= settings_card_top(600.0));
        assert!(
            short.top + 40.0 + 3.0 * 36.0 <= settings_card_top(600.0) + settings_card_height(600.0)
        );
    }
}
