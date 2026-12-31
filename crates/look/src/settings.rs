// SPDX-License-Identifier: MIT OR Apache-2.0
//! The names Torno's settings had before, which the settings search still finds them by.

/// Longer names from before the labels were cut short, by message id.
const FORMER_NAMES: &[(&str, &str)] = &[
    ("Section", "Show viewport section status"),
    ("ai.prefs.pointer_speed", "Motion speed"),
    ("joint_move.coarse", "Near-axis rotation step (°)"),
    ("joint_move.fine", "Far-axis rotation step (°)"),
    ("prefs.curved_surfaces", "Display quality"),
    ("prefs.graphics_page.fold_items", "Fold viewport status items"),
    ("prefs.graphics_page.live_details", "Live viewport details"),
    ("prefs.graphics_page.quick_measure", "Quick measurement in the view's corner"),
    ("prefs.graphics_page.supersampling", "Supersampling (SSAA)"),
    ("prefs.graphics_page.supersampling_adaptive", "Only when the view is still"),
    ("prefs.sketch.align_points", "Line up with other sketch points while drawing"),
    ("prefs.sketch.auto_locate", "Also place them from the origin (fully constrained)"),
    ("prefs.sketch.center_arc", "Center point arc follows the cursor's direction"),
    ("prefs.sketch.conflict_colour", "Conflicting geometry in the conflict color"),
    ("prefs.sketch.exit_keep", "Keep the current view"),
    ("prefs.sketch.exit_previous", "Return to the previous view"),
    ("prefs.sketch.exit_unless_rotated", "Return unless rotated"),
    ("prefs.sketch.hide_glyphs", "Hide constraint glyphs when zoomed out"),
    ("prefs.sketch.prefer_free_points", "Prefer movable sketch points when points overlap"),
    ("prefs.sketch.project_options", "Project options dialog"),
    ("prefs.sketch.recent_snap", "Auto snap to recent centers and midpoints"),
    ("prefs.sketch.select_other_hidden", "Select hidden geometry with Select Other"),
    ("prefs.sketch.shortcut_cycles_modes", "Pressing a tool's shortcut again switches its mode"),
    ("prefs.sketch.state_icons", "Sketch icons in the color of their state"),
    ("prefs.sketch.tracking_guides", "Center and midpoint alignment guides"),
    ("prefs.sketch.tracking_points", "Alignment guides from end points and corners while drawing"),
    ("prefs.sketch.whole_bodies", "Click selects whole bodies"),
    ("prefs.stand_up_unknown", "For files from unknown programs"),
    ("prefs.under_cursor", "Under the cursor"),
    ("settings.measure_axis_distances", "Show X/Y/Z distances"),
    ("ui.analysis", "Show viewport analysis status"),
    ("ui.hide_origin_by_default", "Hide origin by default"),
    ("ui.step_values", "Step values with the arrow keys and the wheel"),
];

pub(crate) fn install() {
    torno_ui_kit::settings_search::set_former_names(FORMER_NAMES);
}
