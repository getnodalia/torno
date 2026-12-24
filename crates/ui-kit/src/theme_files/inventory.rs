//! The tokens a theme file can set, by name.

use egui::Color32;
use std::hash::{DefaultHasher, Hash, Hasher};
use torno_theme::{IconColors, Tokens};

/// Makes the list of the colours a file can set, and the ways to reach them. The tokens are
/// taken apart field by field, so a new one does not compile until it is in one of the lists.
macro_rules! inventory {
    (
        colours: [$($colour:ident,)*],
        lists: [$($list:ident,)*],
        icons: [$($icon:ident,)*],
        fixed: [$($fixed:ident,)*],
    ) => {
        const NAMES: &[&str] = &[$(stringify!($colour),)* $(stringify!($list),)* $(concat!("icons.", stringify!($icon)),)*];

        /// The colours of a token, for a file to change.
        pub fn slot<'a>(tokens: &'a mut Tokens, name: &str) -> Option<&'a mut [Color32]> {
            Some(match name {
                $(stringify!($colour) => std::slice::from_mut(&mut tokens.$colour),)*
                $(stringify!($list) => tokens.$list.as_mut_slice(),)*
                $(concat!("icons.", stringify!($icon)) => std::slice::from_mut(&mut tokens.icons.$icon),)*
                _ => return None,
            })
        }

        /// A number that changes when any colour does, however the theme is called.
        pub fn color_key(tokens: &Tokens) -> u64 {
            let Tokens { icons, $($colour,)* $($list,)* $($fixed: _,)* } = tokens;
            let IconColors { $($icon,)* } = icons;
            let mut hasher = DefaultHasher::new();
            $($colour.hash(&mut hasher);)*
            $($list.hash(&mut hasher);)*
            $($icon.hash(&mut hasher);)*
            hasher.finish()
        }
    };
}

inventory! {
    colours: [
        accent, accent_soft, agent_busy, agent_ok, app_bar, app_bar_hover, app_bar_hover_button, app_bar_hover_strong, app_bar_hover_subtle,
        app_bar_separator, app_bar_tab_active, app_bar_text, axis_x, axis_y, axis_z, bend_down, bend_up, body, body_edge, body_selected,
        border, box_crossing, box_window, chip, comb_envelope, comb_teeth, construction_geom, construction_plane, control_border,
        control_fill, dialog_bg, dialog_body, dialog_border, dialog_footer, dialog_label, dialog_rule, dimension, dimension_driven, error,
        field, file_background, file_image_tint, form_accent, form_dim, form_error, form_error_fill, form_fill, form_ink, form_primary,
        form_primary_fill, form_soft, form_success, form_success_fill, form_tab_ink, glyph_bg, glyph_edge, glyph_text, grid, grid_major,
        hover, hover_edge, hover_edge_halo, hover_profile, hover_profile_edge, icon, interference, isoparm, joint_axis, joint_manipulator,
        manipulator, mesh_accent, mesh_fill, mesh_ink, mesh_soft, nav_dim, nav_field, nav_hover, nav_press, nav_tip, nav_tip_ink,
        nav_tip_key_border, nav_viewport, navigator_border, navigator_face, navigator_hover, navigator_text, on_accent, origin_plane,
        origin_plane_edge, origin_plane_hover, origin_point, overlay, panel, panel_header, paper_blueprint, paper_blueprint_ink, paper_dark,
        paper_dark_ink, paper_ink, paper_prussian_blue, paper_prussian_blue_ink, paper_white, preview_add, preview_cut, preview_new,
        preview_sketch, profile_fill, render_accent, render_fill, render_ink, render_soft, rubber_band, section_cap, sel_edge, sel_edge_rim,
        sel_face, sel_profile, sel_profile_edge, sel_vertex, selected_bg, selected_ink, sheet_fill, sheet_ink, sheet_soft, sketch,
        sketch_accent, sketch_centerline, sketch_conflict, sketch_construction, sketch_fixed, sketch_halo, sketch_ink, sketch_locked,
        sketch_lost, sketch_point, sketch_point_free, sketch_projected, sketch_soft, surface_accent, surface_fill, surface_ink,
        surface_soft, tab_on_fill_dark, text, text_dim, timeline, timeline_item, timeline_item_error, timeline_marker, toolbar,
        viewport_bottom, viewport_top, warning,
    ],
    lists: [
        continuity, library_highlights, logo, section_hatch,
    ],
    icons: [
        agent, highlight, marker_halo,
    ],
    // Sizes, the borders, and colours that are not the theme's to choose.
    fixed: [
        analysis, borders, control_height, control_radius, figure_accent, figure_axis_x, figure_axis_y, figure_axis_z, figure_black,
        figure_card, figure_conflict, figure_face_left, figure_face_right, figure_face_top, figure_ground, figure_highlight, figure_line,
        figure_ok, figure_reference, figure_shadow, figure_warn, figure_white, font_article_heading, font_badge, font_body, font_button,
        font_caption, font_compass, font_display, font_heading, font_intro, font_label, font_micro, font_page_heading, font_panel,
        font_section_tracking, font_small, font_start_title, font_subtitle, font_title, font_triad, form_button_height, form_card_width,
        form_checkbox_height, form_close_size, form_footer_height, form_gap_y, form_header_height, form_icon_inset, form_icon_size,
        form_inset, form_label_width, form_section_icon_size, hover_face_lift, pref_disabled, pref_note, pref_note_fill, pref_ok,
        pref_ok_fill, pref_on_accent, pref_well, radius_lg, radius_md, radius_sm, radius_xl, sketch_footer_icon_size, sketch_mode_border,
        sketch_mode_radius, sketch_mode_size, sketch_mode_tint, sketch_palette_alpha, sketch_palette_width, space_10, space_12, space_14,
        space_16, space_2, space_24, space_3, space_4, space_6, space_8,
    ],
}

/// The names of the colours a file can set.
pub fn keys() -> Vec<&'static str> {
    NAMES.to_vec()
}

/// The names of the corner radii a file can set.
pub(super) const RADII: [&str; 6] = ["radius_sm", "radius_md", "radius_lg", "radius_xl", "control_radius", "sketch_mode_radius"];
/// The largest of them, in points. A control smaller than its corners rounds less.
pub(super) const MOST_RADIUS: u8 = 32;

pub(super) fn radius<'a>(tokens: &'a mut Tokens, name: &str) -> Option<&'a mut u8> {
    Some(match name {
        "radius_sm" => &mut tokens.radius_sm,
        "radius_md" => &mut tokens.radius_md,
        "radius_lg" => &mut tokens.radius_lg,
        "radius_xl" => &mut tokens.radius_xl,
        "control_radius" => &mut tokens.control_radius,
        "sketch_mode_radius" => &mut tokens.sketch_mode_radius,
        _ => return None,
    })
}

/// The tokens of the three axes, in order.
pub(super) const AXES: [&str; 3] = ["axis_x", "axis_y", "axis_z"];
/// Names that set the three axes with one list, from when the triad and the move handles had
/// colours of their own. The last wins. A file is never written with them.
pub(super) const OLD_AXES: [&str; 2] = ["gizmo", "triad"];

/// The name an older file calls a token by now. `None`: Torno has nothing left to colour with it.
pub(super) fn renamed(name: &str) -> Option<&str> {
    Some(match name {
        "cube_face" => "navigator_face",
        "cube_border" => "navigator_border",
        "cube_text" => "navigator_text",
        "cube_hover" => "navigator_hover",
        _ if RETIRED.contains(&name) => return None,
        name => name,
    })
}

/// Colours of things that are not drawn any more. A file that has them is read without them.
pub(super) const RETIRED: &[&str] = &[
    "app_bar_icon",
    "file_border",
    "file_dim",
    "file_primary",
    "file_primary_border",
    "file_primary_ink",
    "file_rail",
    "file_rail_hover",
    "file_rail_ink",
    "file_recovery",
    "file_recovery_border",
    "file_recovery_ink",
    "file_recovery_well",
    "file_surface",
    "heading_bg",
    "icon_fill",
    "icons.access",
    "icons.axes",
    "icons.curvature",
    "icons.draft",
    "icons.floor",
    "icons.fold",
    "icons.folder",
    "icons.glint",
    "icons.interference",
    "icons.paint",
    "icons.plane",
    "icons.sheet",
    "icons.sheet_2",
    "icons.sheet_light",
    "icons.sheet_line",
    "icons.sky",
    "icons.stripe",
    "icons.warning",
    "subheading_bg",
];
