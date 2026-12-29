//! The UI kit: tokenised dense controls (rows, fields, menus, panels, windows) and the components
//! built from them (the ribbon, app bar, history bar, navigation bar, Browser, view compass,
//! preferences window, start page, window chrome and theme files). Everything is drawn from plain data the host
//! passes or installs (its icon set, glyphs, tab table, text and built-in themes) and returns what
//! the user chose; nothing here reads an app's state.
//! `Panel` owns card composition; rows own aligned label/control columns and retain egui focus.
//! Geometry, typography and colours come from `torno_theme::Tokens`. See `docs/ui-kit.md`.

// All production modules are implemented clean-room in `torno-ui-kit-next` and re-exported here.
pub use torno_ui_kit_next::{
    _delegated::*, blur, cards, checks, container, frame, grid_tsv, icons, menu, panel, panel_host, preferences, prefs_window, recent_colors,
    ribbon_paint, settings_search, sphere, start_page, text, theme_files, theme_options, type_face, view_compass,
};

#[cfg(any(test, feature = "test-support"))]
#[path = "gallery_tests.rs"]
pub mod gallery;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod prefs_window_tests;
#[cfg(test)]
mod slider_tests;
#[cfg(any(test, feature = "test-support"))]
#[path = "test_support_tests.rs"]
pub mod test_support;

#[cfg(any(test, feature = "test-support"))]
pub use test_support::{checkbox_shapes as test_checkbox_shapes, raster as test_raster, textures_update as test_textures_update};
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{raster as raster_ui, textures_update as update_test_textures};

// Share the existing CPU rasteriser with page-level artwork regressions.
#[cfg(any(test, feature = "test-support"))]
pub use test_support::raster as raster_test_shapes;

#[cfg(any(test, feature = "test-support"))]
pub use test_support::textures_update;
