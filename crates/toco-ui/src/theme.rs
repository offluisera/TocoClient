//! Semantic visual tokens strictly derived from `docs/briefing-design-toco.md`.
//!
//! Colors are referenced exclusively by semantic role: orange (`PRIMARY`) for action,
//! blue (`ACCENT`) for music/links/keyboard focus, and `#0E1116` for text on orange.

use toco_render::primitives::Color;

/// Background canvas (`#0E1116`).
pub const BG: Color = Color::from_hex(0x0E1116);
/// Cards, sidebars, and panels (`#171B22`).
pub const SURFACE: Color = Color::from_hex(0x171B22);
/// Subtle elevated hover surface (`#1E242E`).
pub const SURFACE_HOVER: Color = Color::from_hex(0x1E242E);
/// Pressed or recessed surface (`#12161D`).
pub const SURFACE_SUBTLE: Color = Color::from_hex(0x12161D);
/// Hairline dividers and card outlines (`#2A303A`).
pub const BORDER: Color = Color::from_hex(0x2A303A);
/// Primary high-contrast foreground text (`#F5F3EE`).
pub const TEXT: Color = Color::from_hex(0xF5F3EE);
/// Secondary labels and metadata (`#9AA3B0`).
pub const TEXT_MUTED: Color = Color::from_hex(0x9AA3B0);
/// Primary action accent: Play, active switch, selected nav (`#FF8A1F`).
pub const PRIMARY: Color = Color::from_hex(0xFF8A1F);
/// Slightly brighter orange on hover (`#FF9B3D`).
pub const PRIMARY_HOVER: Color = Color::from_hex(0xFF9B3D);
/// Text rendered over `PRIMARY` orange buttons/switches (always `#0E1116` for WCAG contrast).
pub const ON_PRIMARY: Color = BG;
/// Music, links, and keyboard focus ring (`#3DB8FF`).
pub const ACCENT: Color = Color::from_hex(0x3DB8FF);
/// Online / completed status (`#4ADE80`).
pub const SUCCESS: Color = Color::from_hex(0x4ADE80);
/// Errors and destructive actions (`#FF5C5C`).
pub const DANGER: Color = Color::from_hex(0xFF5C5C);
/// Warning tint for "Check server rules" badge (`#FBBF24`).
pub const WARNING: Color = Color::from_hex(0xFBBF24);

/// Corner radii defined in the design briefing.
pub const RADIUS_CONTROL: f32 = 6.0;
pub const RADIUS_CARD: f32 = 10.0;
pub const RADIUS_PANEL: f32 = 14.0;

/// Base spacing rhythm (multiples of 4px).
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;
pub const SPACE_2XL: f32 = 32.0;

/// Keyboard focus outline thickness (2px blue per briefing rule 5).
pub const FOCUS_RING_WIDTH: f32 = 2.0;

/// Default window dimensions and minimum size from the design briefing.
pub const DEFAULT_WINDOW_WIDTH: f32 = 1120.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 700.0;
pub const MIN_WINDOW_WIDTH: f32 = 960.0;
pub const MIN_WINDOW_HEIGHT: f32 = 600.0;

/// Width threshold below which the sidebar collapses from 200px to 64px.
pub const COMPACT_SIDEBAR_BREAKPOINT: f32 = 1040.0;
pub const SIDEBAR_EXPANDED_WIDTH: f32 = 200.0;
pub const SIDEBAR_COMPACT_WIDTH: f32 = 64.0;

/// Computes the WCAG 2.1 contrast ratio between two opaque colors.
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn relative_luminance(c: Color) -> f32 {
    let [r, g, b, _] = c.to_linear_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_wcag_contrast_rules_from_briefing() {
        assert!(contrast_ratio(TEXT, BG) >= 15.0);
        assert!(contrast_ratio(TEXT_MUTED, BG) >= 6.5);
        assert!(contrast_ratio(ON_PRIMARY, PRIMARY) >= 7.0);
        assert!(contrast_ratio(ACCENT, BG) >= 8.0);
        assert!(contrast_ratio(SUCCESS, BG) >= 10.0);
        assert!(contrast_ratio(DANGER, BG) >= 5.5);
    }
}
