//! The UI kit: tokenised dense controls (rows, fields, menus, panels, windows) and the components
//! built from them (the ribbon, app bar, history bar, navigation bar, Browser, view compass,
//! preferences window, start page, window chrome and theme files). Everything is drawn from plain data the host
//! passes or installs (its icon set, glyphs, tab table, text and built-in themes) and returns what
//! the user chose; nothing here reads an app's state.
//! `Panel` owns card composition; rows own aligned label/control columns and retain egui focus.
//! Geometry, typography and colours come from `torno_theme::Tokens`. See `docs/ui-kit.md`.

// Modules already rewritten clean-room in `torno-ui-kit-next`.
#[cfg(not(target_arch = "wasm32"))]
use torno_ui_kit_next::text_menu;
pub use torno_ui_kit_next::{
    _delegated::*, blur, checks, container, frame, grid_tsv, icons, menu, recent_colors, settings_search, text, theme_files, type_face,
};
use torno_ui_kit_next::{actions, fields, form, metrics, reports, wheel};

// Remaining components not yet migrated to `torno-ui-kit-next`.
pub mod panel;
pub mod preferences;
pub mod prefs_window;
pub mod ribbon_paint;
pub mod start_page;
pub mod theme_options;
pub mod view_compass;

mod assistant;
mod assistant_entry;
mod cards;
mod command_search;
mod details;
mod look_chain;
mod panel_host;
mod preferences_assistant;
mod preferences_layout;
mod preferences_navigation;
mod sphere;
mod stages;
mod theme_picker;
mod theme_sample;
mod thumbnail;
mod viewport_status;

pub use assistant::*;
pub use assistant_entry::*;
pub use cards::*;
pub use command_search::{CommandSearch, SEARCH_TEXT_ID, SearchField};
pub use details::*;
pub use look_chain::{LookStep, look_chain};
pub use panel::{ComputeStatus, FeatureOptions, Panel, Part, WindowPage, panel_header_hover, within};
pub use panel::{DialogButtons, Window};
#[cfg(any(test, feature = "test-support"))]
pub use panel::{collapsible_header, header};
pub use panel_host::*;
pub use preferences::*;
pub use preferences_assistant::*;
pub use preferences_navigation::*;
#[cfg(any(test, feature = "test-support"))]
pub use sphere::sphere_preview;
pub use sphere::{FinishKind, Sphere, sphere_thumbnail};
pub use sphere::{SphereTile, sphere_cursor, sphere_grid, sphere_grid_drag, sphere_preview_with_source};
pub use stages::{Cards, StageAction, StageBar};
pub use theme_picker::*;
pub use theme_sample::{ThemeSample, paint_theme_sample};
pub use thumbnail::*;
pub use viewport_status::*;

#[cfg(any(test, feature = "test-support"))]
#[path = "gallery_tests.rs"]
pub mod gallery;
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
