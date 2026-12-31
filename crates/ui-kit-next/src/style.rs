// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every visual value of the kit that is not a theme token, in one place.
//!
//! Looks and measures come from Nodalia Design (`nodalia-theme`); colours and sizes that a theme
//! can change come from [`Tokens`]. A change of look belongs here or in the tokens, not in a widget.

use egui::{Color32, CornerRadius, Stroke};
use nodalia_theme::{border_width, size, space};
use torno_theme::Tokens;

/// Hairlines and resting outlines.
pub const LINE: f32 = border_width::THIN;
/// Focus rings, selection rings and insertion bars.
pub const RING: f32 = border_width::THICK;
/// The small icon beside words (NDL medium icon).
pub const ICON: f32 = size::ICON_MEDIUM;
/// The smallest pointer target.
pub const TARGET: f32 = size::TARGET_MIN;
/// The gap between an icon and its words.
pub const ICON_GAP: f32 = space::XS + space::XXS;
/// Opacity of the letterbox outside a framed viewport.
pub const LETTERBOX: f32 = 0.45;
/// Opacity of the outline of a framed viewport.
pub const FRAME_EDGE: f32 = 0.65;
/// Opacity of composition guides.
pub const GUIDE: f32 = 0.30;
/// Share of the frame kept by the safe area.
pub const SAFE_AREA: f32 = 0.90;
/// Opacity of the faint edge around a colour sample.
pub const SWATCH_EDGE: f32 = 0.15;
/// Squares per side of the chequer behind a translucent colour.
pub const CHEQUER: f32 = 6.0;
/// Opacity of the fill behind the search result the keyboard is on.
pub const SEARCH_MARK: f32 = 0.10;

/// The radius of buttons, fields, chips' rows and other controls.
pub fn control_radius(t: &Tokens) -> CornerRadius {
    CornerRadius::same(t.control_radius)
}

/// A fully rounded end for something `height` tall.
pub fn pill(height: f32) -> CornerRadius {
    CornerRadius::same((height / 2.0).clamp(0.0, 127.0) as u8)
}

/// The focus ring of a control.
pub fn focus_ring(t: &Tokens) -> Stroke {
    Stroke::new(RING, t.form_primary)
}

/// Cards and tracks: a fill a step off the panel.
pub fn surface(t: &Tokens) -> Color32 {
    // A theme may give controls the panel's own colour: step toward the ink so they still stand out.
    if t.control_fill == t.panel { crate::widget::mix(t.control_fill, t.form_ink, 0.06) } else { t.control_fill }
}
