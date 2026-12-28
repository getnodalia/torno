//! The UI kit: tokenised dense controls (rows, fields, menus, panels, windows) and the components
//! built from them (the ribbon, app bar, history bar, navigation bar, Browser, view compass,
//! preferences window, start page, window chrome and theme files). Everything is drawn from plain data the host
//! passes or installs (its icon set, glyphs, tab table, text and built-in themes) and returns what
//! the user chose; nothing here reads an app's state.
//! `Panel` owns card composition; rows own aligned label/control columns and retain egui focus.
//! Geometry, typography and colours come from `torno_theme::Tokens`. See `docs/ui-kit.md`.

// Components: each takes plain data and returns the action chosen.
pub mod blur;
pub mod frame;
pub mod prefs_window;
pub mod ribbon_paint;

mod picture;
pub mod start_page;
pub use torno_ui_kit_next::theme_files;
pub mod theme_options;
pub mod view_compass;

mod actions;
mod assistant;
mod assistant_entry;
mod cards;
mod catalog;
pub mod checks;
mod choice;
mod color;
mod command_search;
pub mod container;
mod details;
mod disclosure;
mod fields;
mod form;
mod grid;
mod help_icon;
pub use torno_ui_kit_next::icons;
mod look_chain;
pub mod menu;
mod metrics;
mod name_list;
mod note;
pub mod panel;
mod panel_host;
pub mod preferences;
mod preferences_assistant;
mod preferences_layout;
mod preferences_navigation;
mod radial;
pub use torno_ui_kit_next::grid_tsv;
pub use torno_ui_kit_next::recent_colors;
mod reports;
mod section;
mod segments;
mod settings_block;
mod settings_marks;
pub mod settings_search;
mod shortcuts;
mod sphere;
mod stages;
mod status;
mod suggestions;
mod swatch;
mod table;
pub mod text;
mod text_menu;
mod theme_picker;
mod theme_sample;
mod thumbnail;
pub use torno_ui_kit_next::type_face;
mod value_focus;
mod viewport_status;
mod wheel;

pub use actions::*;
pub use actions::{Button, button};
pub use assistant::*;
pub use assistant_entry::*;
pub use cards::*;
pub use catalog::*;
pub use checks::*;
pub use choice::*;
pub use color::*;
pub use command_search::{CommandSearch, SEARCH_TEXT_ID, SearchBadge, SearchField};
pub use container::{BackingTooltipExt, Container, DockEdges, Edge, LayoutMode, Surface};
pub use container::{SHELL_GAP, input_blocked, set_input_blocked};
pub use details::*;
pub use disclosure::*;
pub use fields::*;
pub use fields::{Expressions, cell_editor, install_expressions, wide_cell_editor};
pub use form::label as row_label;
pub use form::*;
pub use grid::{CellEditor, CellKind, Edit, Gesture, Grid, GridColumn, GridOutput, GridSource, RowRef};
pub use help_icon::*;
pub use look_chain::{LookStep, look_chain};
pub use menu::{Item, ItemIcon, LIST_W};
pub use menu::{Menu, MenuItem, WorkspaceMenu, WorkspaceStyle, rename_menu, workspace_menu};
pub use metrics::{ContentWidth, dimension, header_height, row_height, table_row_height};
pub use name_list::{NameList, NameRow, name_list};
pub use note::*;
pub use panel::{ComputeStatus, FeatureOptions, Panel, Part, WindowPage, panel_header_hover, within};
pub use panel::{DialogButtons, Window};
#[cfg(any(test, feature = "test-support"))]
pub use panel::{collapsible_header, header};
pub use panel_host::*;
pub use picture::Icon;
pub use preferences::*;
pub use preferences_assistant::*;
pub use preferences_navigation::*;
pub use radial::{RADIAL_RADIUS, radial_menu};
pub use reports::*;
pub use section::*;
pub use segments::*;
pub use settings_block::*;
pub use settings_marks::*;
pub use shortcuts::*;
#[cfg(any(test, feature = "test-support"))]
pub use sphere::sphere_preview;
pub use sphere::{FinishKind, Sphere, sphere_thumbnail};
pub use sphere::{SphereTile, sphere_cursor, sphere_grid, sphere_grid_drag, sphere_preview_with_source};
pub use stages::{Cards, StageAction, StageBar};
pub use status::*;
pub use suggestions::*;
pub use swatch::*;
pub use table::*;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{checkbox_shapes as test_checkbox_shapes, raster as test_raster, textures_update as test_textures_update};
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{raster as raster_ui, textures_update as update_test_textures};
#[cfg(any(test, feature = "test-support"))]
pub use text::ellipsize_middle;
pub use text::paint_text;
pub use text_menu::menu_open as text_menu_open;
pub use theme_picker::*;
pub use theme_sample::{ThemeSample, paint_theme_sample};
pub use thumbnail::*;
pub use torno_ui_kit_next::grid_tsv::{read_tsv, write_tsv};
pub use torno_ui_kit_next::keyboard_focus::{
    CellKey, cell_key, install_keyboard_focus, keep_tab_in_cell, land_in_cell, landing, landing_in_row, select_all_text,
};
pub use torno_ui_kit_next::{
    AspectTile, FrameGuides, ReorderPayload, aspect_grid, aspect_grid_with_captions, comparison_badge, comparison_divider, comparison_divider_chrome,
    comparison_position, dashed_line, drop_index, frame_guides, insertion_marker, insertion_marker_with_ink,
};
pub use value_focus::*;
pub use viewport_status::*;

#[cfg(any(test, feature = "test-support"))]
#[path = "gallery_tests.rs"]
pub mod gallery;
#[cfg(test)]
mod slider_tests;
#[cfg(any(test, feature = "test-support"))]
#[path = "test_support_tests.rs"]
pub mod test_support;

/// Whether `need` points fit in `have`, answered so that a scrollbar coming and going (it takes
/// `ui.spacing().scroll.allocated_width()` of the width) does not flip it: what has fitted keeps
/// fitting until it misses by more than the scrollbar's width, and what has not fitted must fit
/// outright. With nothing remembered yet it is the generous answer, so the first frame with a
/// scrollbar and the first without agree. Keyed by `key` within `ui`.
pub fn fits_steadily(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, need: f32, have: f32) -> bool {
    let slack = ui.spacing().scroll.allocated_width();
    let id = ui.make_persistent_id(("fits_steadily", key));
    let was = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
    let fits = need <= have + if was { slack } else { 0.0 };
    ui.data_mut(|data| data.insert_temp(id, fits));
    fits
}

// Share the existing CPU rasteriser with page-level artwork regressions.
#[cfg(any(test, feature = "test-support"))]
pub use test_support::raster as raster_test_shapes;

#[cfg(any(test, feature = "test-support"))]
pub use test_support::textures_update;
