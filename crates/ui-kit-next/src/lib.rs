// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torno's UI kit on Nodalia Design: controls drawn from plain data.
//!
//! Written from behaviour specifications. Visual values come from the theme tokens and from
//! [`style`]; every name a widget publishes in `torno_ui_registry` is part of the interface.

mod catalog;
mod compare;
mod dash;
mod disclosure;
mod drag;
mod framing;
pub mod icons;
mod keyboard_focus;
mod metrics;
mod picture;
pub mod recent_colors;
pub mod settings_search;
pub mod style;
mod swatch;
pub mod text;
mod tooltip;
pub mod type_face;
mod value_focus;
mod wheel;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{raster as raster_ui, raster as raster_test_shapes, textures_update as update_test_textures, textures_update};
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{raster as test_raster, textures_update as test_textures_update};

pub use catalog::*;
pub use compare::*;
pub use dash::dashed_line;
pub use disclosure::*;
pub use drag::*;
pub use framing::*;
pub use keyboard_focus::*;
pub use metrics::{ContentWidth, dimension, header_height, row_height, table_row_height};
pub use picture::Icon;
pub use swatch::*;
#[cfg(any(test, feature = "test-support"))]
pub use text::ellipsize_middle;
pub use text::paint_text;
pub use tooltip::BackingTooltipExt;
pub use value_focus::*;

/// Whether `need` fits in `have`, with hysteresis: once it has fitted, it keeps fitting while the
/// lack is smaller than a scroll bar, so a layout that toggles one cannot flicker.
pub fn fits_steadily(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, need: f32, have: f32) -> bool {
    let id = egui::Id::unique("torno-kit/fits").with(key);
    let fitted = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
    let slack = if fitted { ui.spacing().scroll.allocated_width() } else { 0.0 };
    let fits = need <= have + slack;
    ui.data_mut(|d| d.insert_temp(id, fits));
    fits
}
