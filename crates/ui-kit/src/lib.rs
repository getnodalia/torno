// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compatibility facade re-exporting Torno's clean-room Nodalia Design UI kit (`torno-ui-kit-next`).

pub use torno_ui_kit_next::{
    _delegated::*, blur, cards, checks, container, frame, grid_tsv, icons, menu, panel, panel_host, preferences, prefs_window, recent_colors,
    ribbon_paint, settings_search, sphere, start_page, text, theme_files, theme_options, type_face, view_compass,
};

#[cfg(any(test, feature = "test-support"))]
pub use torno_ui_kit_next::{
    element, gallery, raster_test_shapes, raster_ui, test_checkbox_shapes, test_raster, test_support, test_textures_update, textures_update,
    update_test_textures,
};
