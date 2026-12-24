// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tokens Torno's interface draws with, and the theme state a host sets.
//!
//! Appearance comes from Nodalia Design (`nodalia-theme`) with Torno's accent; the README names the
//! two exceptions. State is per UI thread; see [`Tokens::get`] for the order in which it is applied.

mod adjust;
mod apply;
mod borders;
mod color;
pub mod icon_strokes;
pub mod ndl;
mod paint;
mod palette;
mod panel;
mod resolve;
mod state;
mod surfaces;
mod tabs;
mod tokens;
mod vision;

pub use self::{
    apply::apply,
    borders::{Bevel, BorderRole, Borders, InsetBorder},
    color::{composite, contrast_ratio, srgb},
    panel::{PANEL_INLINE_MAX_HEIGHT, panel_composite_bounds, panel_fallback_tokens, panel_surface_fill, panel_surface_readable},
    state::{
        Custom, Environment, PublishedTab, custom, is_dark, scoped_panel_tokens, scoped_tokens, set_custom, set_dark, set_logo_accent, set_published,
        set_viewport_background, set_viewport_dark, set_vision, tab_surfaces_enabled, viewport_dark, vision,
    },
    surfaces::{Fade, Surfaces, panel_motion_duration, panel_motion_ease},
    tabs::{AccentRamp, TabAccent, TabStyle, TabTable, install_tabs, installed_tabs},
    tokens::{IconColors, Tokens},
    vision::ColorVision,
};
