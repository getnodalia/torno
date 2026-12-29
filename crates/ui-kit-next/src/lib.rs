// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torno's UI kit on Nodalia Design: controls drawn from plain data.
//!
//! Written from behaviour specifications. Visual values come from the theme tokens and from
//! [`style`]; every name a widget publishes in `torno_ui_registry` is part of the interface.

pub mod actions;
mod assistant;
mod assistant_entry;
pub mod blur;
pub mod cards;
mod catalog;
pub mod checks;
mod choice;
pub mod color;
mod command_search;
mod compare;
pub mod container;
mod dash;
mod details;
pub mod details_focus;
mod disclosure;
mod drag;
pub mod fields;
pub mod form;
pub mod frame;
mod framing;
pub mod grid;
pub mod grid_tsv;
pub use grid_tsv::*;
mod help_icon;
pub mod icons;
pub mod keyboard_focus;
mod look_chain;
pub mod menu;
pub mod metrics;
mod name_list;
mod note;
pub mod panel;
pub mod panel_host;
mod picture;
pub mod preferences;
mod preferences_assistant;
mod preferences_layout;
mod preferences_navigation;
pub mod prefs_window;
mod radial;
pub mod recent_colors;
pub mod reports;
pub mod ribbon_paint;
mod section;
mod segments;
mod settings_block;
mod settings_marks;
pub mod settings_search;
mod shortcuts;
pub mod sphere;
mod stages;
pub mod start_page;
mod status;
pub mod style;
mod suggestions;
mod swatch;
pub mod table;
pub mod text;
pub mod text_menu;
pub mod theme_files;
pub mod theme_options;
mod theme_picker;
mod theme_sample;
mod thumbnail;
pub mod type_face;
mod value_focus;
pub mod view_compass;
mod viewport_status;
pub mod wheel;
mod widget;

#[cfg(any(test, feature = "test-support"))]
pub mod gallery;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{
    checkbox_shapes as test_checkbox_shapes, raster as raster_test_shapes, raster as raster_ui, raster as test_raster,
    textures_update as test_textures_update, textures_update as update_test_textures, textures_update,
};

pub use actions::*;
pub use assistant::*;
pub use assistant_entry::*;
pub use cards::{
    Card, PictureChoice, PictureChoiceSize, PluginCardContent, PluginCardLabels, card_width, picture_card, preset_card, settings_picture_choices,
    settings_picture_choices_sized, settings_plugin_card_with_actions, settings_row_card, toggle_tile,
};
pub use catalog::*;
pub use checks::*;
pub use choice::*;
pub use color::*;
pub use command_search::{CommandSearch, SEARCH_TEXT_ID, SearchField};
pub use compare::*;
pub use container::{BackingTooltipExt, Container, DockEdges, Edge, LayoutMode, SHELL_GAP, Surface, input_blocked, set_input_blocked};
pub use dash::dashed_line;
pub use details::*;
pub use details_focus::{details_control_owns_focus, details_field_owned_escape, details_field_owns_focus, dismiss_details_popups};
pub use disclosure::*;
pub use drag::*;
pub use fields::*;
pub use form::{
    FigureSlot, StatusTone, action_row, below_row_control, caption, checked_row, choice_row, count_row, divider, expr_row, expr_row_positive,
    figure_rows, hint_row, hint_row_positive, ink_on, label as row_label, named_control, row, scope, scope_grow, selection_ink, settings_form,
    sized_row, status_line, text_row, value_row, warning_caption,
};
pub use framing::*;
pub use grid::*;
pub use help_icon::help_icon;
pub use keyboard_focus::*;
pub use look_chain::{LookStep, look_chain};
pub use menu::{
    Item, ItemIcon, LIST_W, Menu, MenuItem, SUBMENU_CLOSE_DELAY, SearchBadge, WorkspaceMenu, WorkspaceStyle, rename_menu, workspace_menu,
};
pub use metrics::{ContentWidth, dimension, header_height, row_height, table_row_height};
pub use name_list::{NameList, NameRow, name_list};
pub use note::*;
pub use panel::{ComputeStatus, DialogButtons, FeatureOptions, Panel, Part, Window, WindowPage, panel_header_hover, within};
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
pub use segments::{IconSegment, SegmentGlyph, Segments, segmented, segmented_icons};
pub use settings_block::*;
pub use settings_marks::{
    SettingsBadgeTone, SettingsChip, settings_bindings, settings_change_dot, settings_chip, settings_precision_sample, settings_profile_button,
    settings_state_badge,
};
pub use shortcuts::*;
#[cfg(any(test, feature = "test-support"))]
pub use sphere::sphere_preview;
pub use sphere::{FinishKind, Sphere, SphereTile, sphere_cursor, sphere_grid, sphere_grid_drag, sphere_preview_with_source, sphere_thumbnail};
pub use stages::{Cards, StageAction, StageBar, StageResponse};
pub use status::*;
pub use suggestions::{PopupOption, popup_list};
pub use swatch::*;
pub use table::*;
#[cfg(any(test, feature = "test-support"))]
pub use text::ellipsize_middle;
pub use text::paint_text;
pub use text_menu::text_menu_open;
pub use theme_picker::*;
pub use theme_sample::{ThemeSample, paint_theme_sample};
pub use thumbnail::*;
pub use value_focus::*;
pub use viewport_status::*;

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

/// Re-exports every migrated module and symbol (everything except the provisional `stages` and
/// `test_support` shims) so `torno-ui-kit` can delegate cleanly while migration is in progress.
#[doc(hidden)]
pub mod _delegated {
    pub use super::actions::*;
    pub use super::assistant::*;
    pub use super::assistant_entry::*;
    pub use super::cards::{
        Card, PictureChoice, PictureChoiceSize, PluginCardContent, PluginCardLabels, card_width, picture_card, preset_card, settings_picture_choices,
        settings_picture_choices_sized, settings_plugin_card_with_actions, settings_row_card, toggle_tile,
    };
    pub use super::catalog::*;
    pub use super::checks::*;
    pub use super::choice::*;
    pub use super::color::*;
    pub use super::command_search::{CommandSearch, SEARCH_TEXT_ID, SearchField};
    pub use super::compare::*;
    pub use super::container::{BackingTooltipExt, Container, DockEdges, Edge, LayoutMode, SHELL_GAP, Surface, input_blocked, set_input_blocked};
    pub use super::dash::dashed_line;
    pub use super::details::*;
    pub use super::details_focus::{details_control_owns_focus, details_field_owned_escape, details_field_owns_focus, dismiss_details_popups};
    pub use super::disclosure::*;
    pub use super::drag::*;
    pub use super::fields::*;
    pub use super::fits_steadily;
    pub use super::form::{
        FigureSlot, StatusTone, action_row, below_row_control, caption, checked_row, choice_row, count_row, divider, expr_row, expr_row_positive,
        figure_rows, hint_row, hint_row_positive, ink_on, label, label as row_label, named_control, row, scope, scope_grow, selection_ink,
        settings_form, sized_row, status_line, text_row, value_row, warning_caption,
    };
    pub use super::framing::*;
    pub use super::grid::*;
    pub use super::grid_tsv::*;
    pub use super::help_icon::help_icon;
    pub use super::keyboard_focus::*;
    pub use super::look_chain::{LookStep, look_chain};
    pub use super::menu::{
        Item, ItemIcon, LIST_W, Menu, MenuItem, SUBMENU_CLOSE_DELAY, SearchBadge, WorkspaceMenu, WorkspaceStyle, rename_menu, workspace_menu,
    };
    pub use super::metrics::{ContentWidth, dimension, header_height, row_height, table_row_height};
    pub use super::name_list::{NameList, NameRow, name_list};
    pub use super::note::*;
    pub use super::panel::{ComputeStatus, DialogButtons, FeatureOptions, Panel, Part, Window, WindowPage, panel_header_hover, within};
    #[cfg(any(test, feature = "test-support"))]
    pub use super::panel::{collapsible_header, header};
    pub use super::panel_host::*;
    pub use super::picture::Icon;
    pub use super::preferences::*;
    pub use super::preferences_assistant::*;
    pub use super::preferences_navigation::*;
    pub use super::radial::{RADIAL_RADIUS, radial_menu};
    pub use super::reports::*;
    pub use super::section::*;
    pub use super::segments::{IconSegment, SegmentGlyph, Segments, segmented, segmented_icons};
    pub use super::settings_block::*;
    pub use super::settings_marks::{
        SettingsBadgeTone, SettingsChip, settings_bindings, settings_change_dot, settings_chip, settings_precision_sample, settings_profile_button,
        settings_state_badge,
    };
    pub use super::shortcuts::*;
    #[cfg(any(test, feature = "test-support"))]
    pub use super::sphere::sphere_preview;
    pub use super::sphere::{
        FinishKind, Sphere, SphereTile, sphere_cursor, sphere_grid, sphere_grid_drag, sphere_preview_with_source, sphere_thumbnail,
    };
    pub use super::stages::{Cards, StageAction, StageBar, StageResponse};
    pub use super::status::*;
    pub use super::suggestions::{PopupOption, popup_list};
    pub use super::swatch::*;
    pub use super::table::*;
    #[cfg(any(test, feature = "test-support"))]
    pub use super::text::ellipsize_middle;
    pub use super::text::paint_text;
    pub use super::text_menu::text_menu_open;
    pub use super::theme_picker::*;
    pub use super::theme_sample::{ThemeSample, paint_theme_sample};
    pub use super::thumbnail::*;
    pub use super::value_focus::*;
    pub use super::viewport_status::*;
}
