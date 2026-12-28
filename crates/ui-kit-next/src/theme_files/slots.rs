// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mapping between JSON theme keys and [`torno_theme::Tokens`] fields, plus legacy key rules.

use std::slice;

use egui::Color32;
use torno_theme::Tokens;

/// Maximum corner radius accepted in theme files.
pub(super) const MAX_RADIUS: u8 = 32;

/// The six themeable corner-radius keys.
pub(super) const RADIUS_KEYS: [&str; 6] = ["radius_sm", "radius_md", "radius_lg", "radius_xl", "control_radius", "sketch_mode_radius"];

/// Renamed single-colour navigator keys mapped to their canonical names.
pub(super) const NAVIGATOR_ALIASES: [(&str, &str); 4] =
    [("cube_face", "navigator_face"), ("cube_border", "navigator_border"), ("cube_text", "navigator_text"), ("cube_hover", "navigator_hover")];

/// Canonical axis keys expanded from legacy 3-colour `gizmo` / `triad` lists.
pub(super) const AXIS_TARGETS: [&str; 3] = ["axis_x", "axis_y", "axis_z"];

/// Legacy colour keys silently ignored on import and never written on export.
pub(super) const RETIRED_KEYS: [&str; 35] = [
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

/// Exact 160 active themeable colour keys in canonical order.
const ACTIVE_KEYS: [&str; 160] = [
    // App bar (8)
    "app_bar",
    "app_bar_separator",
    "app_bar_text",
    "app_bar_hover",
    "app_bar_hover_subtle",
    "app_bar_hover_button",
    "app_bar_hover_strong",
    "app_bar_tab_active",
    // Shell & controls (21)
    "toolbar",
    "panel",
    "panel_header",
    "timeline",
    "border",
    "text",
    "text_dim",
    "icon",
    "accent",
    "accent_soft",
    "on_accent",
    "hover",
    "selected_ink",
    "selected_bg",
    "chip",
    "error",
    "warning",
    "field",
    "control_fill",
    "control_border",
    "tab_on_fill_dark",
    // Tab accent ramps (22)
    "sketch_accent",
    "sketch_ink",
    "sketch_soft",
    "surface_fill",
    "surface_ink",
    "surface_soft",
    "mesh_fill",
    "mesh_ink",
    "mesh_soft",
    "form_fill",
    "form_tab_ink",
    "form_soft",
    "sheet_fill",
    "sheet_ink",
    "sheet_soft",
    "render_fill",
    "render_ink",
    "render_soft",
    "surface_accent",
    "mesh_accent",
    "form_accent",
    "render_accent",
    // Dialogs & forms (15)
    "dialog_bg",
    "dialog_body",
    "dialog_footer",
    "dialog_border",
    "dialog_rule",
    "dialog_label",
    "overlay",
    "form_ink",
    "form_dim",
    "form_primary",
    "form_primary_fill",
    "form_error",
    "form_error_fill",
    "form_success",
    "form_success_fill",
    // Navigation & start page (10)
    "nav_hover",
    "nav_press",
    "nav_dim",
    "nav_viewport",
    "nav_tip",
    "nav_tip_ink",
    "nav_tip_key_border",
    "nav_field",
    "file_background",
    "file_image_tint",
    // Library highlights (1 array key)
    "library_highlights",
    // Viewport, model, selection & geometry (48 single + 2 array)
    "viewport_top",
    "viewport_bottom",
    "grid",
    "grid_major",
    "body",
    "body_edge",
    "isoparm",
    "body_selected",
    "sel_face",
    "sel_edge",
    "sel_edge_rim",
    "hover_edge",
    "hover_edge_halo",
    "sel_profile",
    "sel_profile_edge",
    "hover_profile",
    "hover_profile_edge",
    "sel_vertex",
    "origin_plane",
    "origin_plane_edge",
    "origin_plane_hover",
    "origin_point",
    "axis_x",
    "axis_y",
    "axis_z",
    "construction_plane",
    "construction_geom",
    "manipulator",
    "joint_manipulator",
    "joint_axis",
    "preview_add",
    "preview_new",
    "preview_sketch",
    "preview_cut",
    "navigator_face",
    "navigator_border",
    "navigator_text",
    "navigator_hover",
    "rubber_band",
    "box_window",
    "box_crossing",
    "section_cap",
    "section_hatch",
    "profile_fill",
    "interference",
    "comb_envelope",
    "comb_teeth",
    "continuity",
    "bend_up",
    "bend_down",
    // Sketch & dimensions (16)
    "sketch",
    "sketch_fixed",
    "sketch_halo",
    "sketch_locked",
    "sketch_conflict",
    "sketch_projected",
    "sketch_lost",
    "sketch_construction",
    "sketch_centerline",
    "dimension",
    "dimension_driven",
    "sketch_point",
    "sketch_point_free",
    "glyph_bg",
    "glyph_edge",
    "glyph_text",
    // Assistant, timeline & drawing sheets (13)
    "agent_ok",
    "agent_busy",
    "timeline_item",
    "timeline_item_error",
    "timeline_marker",
    "paper_white",
    "paper_ink",
    "paper_blueprint",
    "paper_blueprint_ink",
    "paper_prussian_blue",
    "paper_prussian_blue_ink",
    "paper_dark",
    "paper_dark_ink",
    // Logo (1 array key)
    "logo",
    // Icon colours sub-struct (3)
    "icons.highlight",
    "icons.agent",
    "icons.marker_halo",
];

/// Returns all 160 active themeable colour keys of [`Tokens`].
pub fn keys() -> Vec<&'static str> {
    ACTIVE_KEYS.to_vec()
}

/// Returns `true` if `key` is a retired colour name that should be silently ignored.
pub(super) fn is_retired_key(key: &str) -> bool {
    RETIRED_KEYS.contains(&key)
}

/// Returns the canonical name if `key` is a renamed navigator alias.
pub(super) fn navigator_alias_target(key: &str) -> Option<&'static str> {
    NAVIGATOR_ALIASES.iter().find_map(|&(legacy, canonical)| (legacy == key).then_some(canonical))
}

/// Expected number of colour elements for an active key, or `None` if unknown.
pub(super) fn active_key_len(key: &str) -> Option<usize> {
    match key {
        "library_highlights" => Some(5),
        "continuity" => Some(4),
        "logo" => Some(3),
        "section_hatch" => Some(2),
        other if ACTIVE_KEYS.contains(&other) => Some(1),
        _ => None,
    }
}

/// Returns a mutable slice pointing to the colour field(s) named `name`, or `None` if unknown.
pub fn slot<'a>(tokens: &'a mut Tokens, name: &str) -> Option<&'a mut [Color32]> {
    let field = match name {
        "app_bar" => slice::from_mut(&mut tokens.app_bar),
        "app_bar_separator" => slice::from_mut(&mut tokens.app_bar_separator),
        "app_bar_text" => slice::from_mut(&mut tokens.app_bar_text),
        "app_bar_hover" => slice::from_mut(&mut tokens.app_bar_hover),
        "app_bar_hover_subtle" => slice::from_mut(&mut tokens.app_bar_hover_subtle),
        "app_bar_hover_button" => slice::from_mut(&mut tokens.app_bar_hover_button),
        "app_bar_hover_strong" => slice::from_mut(&mut tokens.app_bar_hover_strong),
        "app_bar_tab_active" => slice::from_mut(&mut tokens.app_bar_tab_active),

        "toolbar" => slice::from_mut(&mut tokens.toolbar),
        "panel" => slice::from_mut(&mut tokens.panel),
        "panel_header" => slice::from_mut(&mut tokens.panel_header),
        "timeline" => slice::from_mut(&mut tokens.timeline),
        "border" => slice::from_mut(&mut tokens.border),
        "text" => slice::from_mut(&mut tokens.text),
        "text_dim" => slice::from_mut(&mut tokens.text_dim),
        "icon" => slice::from_mut(&mut tokens.icon),
        "accent" => slice::from_mut(&mut tokens.accent),
        "accent_soft" => slice::from_mut(&mut tokens.accent_soft),
        "on_accent" => slice::from_mut(&mut tokens.on_accent),
        "hover" => slice::from_mut(&mut tokens.hover),
        "selected_ink" => slice::from_mut(&mut tokens.selected_ink),
        "selected_bg" => slice::from_mut(&mut tokens.selected_bg),
        "chip" => slice::from_mut(&mut tokens.chip),
        "error" => slice::from_mut(&mut tokens.error),
        "warning" => slice::from_mut(&mut tokens.warning),
        "field" => slice::from_mut(&mut tokens.field),
        "control_fill" => slice::from_mut(&mut tokens.control_fill),
        "control_border" => slice::from_mut(&mut tokens.control_border),
        "tab_on_fill_dark" => slice::from_mut(&mut tokens.tab_on_fill_dark),

        "sketch_accent" => slice::from_mut(&mut tokens.sketch_accent),
        "sketch_ink" => slice::from_mut(&mut tokens.sketch_ink),
        "sketch_soft" => slice::from_mut(&mut tokens.sketch_soft),
        "surface_fill" => slice::from_mut(&mut tokens.surface_fill),
        "surface_ink" => slice::from_mut(&mut tokens.surface_ink),
        "surface_soft" => slice::from_mut(&mut tokens.surface_soft),
        "mesh_fill" => slice::from_mut(&mut tokens.mesh_fill),
        "mesh_ink" => slice::from_mut(&mut tokens.mesh_ink),
        "mesh_soft" => slice::from_mut(&mut tokens.mesh_soft),
        "form_fill" => slice::from_mut(&mut tokens.form_fill),
        "form_tab_ink" => slice::from_mut(&mut tokens.form_tab_ink),
        "form_soft" => slice::from_mut(&mut tokens.form_soft),
        "sheet_fill" => slice::from_mut(&mut tokens.sheet_fill),
        "sheet_ink" => slice::from_mut(&mut tokens.sheet_ink),
        "sheet_soft" => slice::from_mut(&mut tokens.sheet_soft),
        "render_fill" => slice::from_mut(&mut tokens.render_fill),
        "render_ink" => slice::from_mut(&mut tokens.render_ink),
        "render_soft" => slice::from_mut(&mut tokens.render_soft),
        "surface_accent" => slice::from_mut(&mut tokens.surface_accent),
        "mesh_accent" => slice::from_mut(&mut tokens.mesh_accent),
        "form_accent" => slice::from_mut(&mut tokens.form_accent),
        "render_accent" => slice::from_mut(&mut tokens.render_accent),

        "dialog_bg" => slice::from_mut(&mut tokens.dialog_bg),
        "dialog_body" => slice::from_mut(&mut tokens.dialog_body),
        "dialog_footer" => slice::from_mut(&mut tokens.dialog_footer),
        "dialog_border" => slice::from_mut(&mut tokens.dialog_border),
        "dialog_rule" => slice::from_mut(&mut tokens.dialog_rule),
        "dialog_label" => slice::from_mut(&mut tokens.dialog_label),
        "overlay" => slice::from_mut(&mut tokens.overlay),
        "form_ink" => slice::from_mut(&mut tokens.form_ink),
        "form_dim" => slice::from_mut(&mut tokens.form_dim),
        "form_primary" => slice::from_mut(&mut tokens.form_primary),
        "form_primary_fill" => slice::from_mut(&mut tokens.form_primary_fill),
        "form_error" => slice::from_mut(&mut tokens.form_error),
        "form_error_fill" => slice::from_mut(&mut tokens.form_error_fill),
        "form_success" => slice::from_mut(&mut tokens.form_success),
        "form_success_fill" => slice::from_mut(&mut tokens.form_success_fill),

        "nav_hover" => slice::from_mut(&mut tokens.nav_hover),
        "nav_press" => slice::from_mut(&mut tokens.nav_press),
        "nav_dim" => slice::from_mut(&mut tokens.nav_dim),
        "nav_viewport" => slice::from_mut(&mut tokens.nav_viewport),
        "nav_tip" => slice::from_mut(&mut tokens.nav_tip),
        "nav_tip_ink" => slice::from_mut(&mut tokens.nav_tip_ink),
        "nav_tip_key_border" => slice::from_mut(&mut tokens.nav_tip_key_border),
        "nav_field" => slice::from_mut(&mut tokens.nav_field),
        "file_background" => slice::from_mut(&mut tokens.file_background),
        "file_image_tint" => slice::from_mut(&mut tokens.file_image_tint),

        "library_highlights" => &mut tokens.library_highlights[..],

        "viewport_top" => slice::from_mut(&mut tokens.viewport_top),
        "viewport_bottom" => slice::from_mut(&mut tokens.viewport_bottom),
        "grid" => slice::from_mut(&mut tokens.grid),
        "grid_major" => slice::from_mut(&mut tokens.grid_major),
        "body" => slice::from_mut(&mut tokens.body),
        "body_edge" => slice::from_mut(&mut tokens.body_edge),
        "isoparm" => slice::from_mut(&mut tokens.isoparm),
        "body_selected" => slice::from_mut(&mut tokens.body_selected),
        "sel_face" => slice::from_mut(&mut tokens.sel_face),
        "sel_edge" => slice::from_mut(&mut tokens.sel_edge),
        "sel_edge_rim" => slice::from_mut(&mut tokens.sel_edge_rim),
        "hover_edge" => slice::from_mut(&mut tokens.hover_edge),
        "hover_edge_halo" => slice::from_mut(&mut tokens.hover_edge_halo),
        "sel_profile" => slice::from_mut(&mut tokens.sel_profile),
        "sel_profile_edge" => slice::from_mut(&mut tokens.sel_profile_edge),
        "hover_profile" => slice::from_mut(&mut tokens.hover_profile),
        "hover_profile_edge" => slice::from_mut(&mut tokens.hover_profile_edge),
        "sel_vertex" => slice::from_mut(&mut tokens.sel_vertex),
        "origin_plane" => slice::from_mut(&mut tokens.origin_plane),
        "origin_plane_edge" => slice::from_mut(&mut tokens.origin_plane_edge),
        "origin_plane_hover" => slice::from_mut(&mut tokens.origin_plane_hover),
        "origin_point" => slice::from_mut(&mut tokens.origin_point),
        "axis_x" => slice::from_mut(&mut tokens.axis_x),
        "axis_y" => slice::from_mut(&mut tokens.axis_y),
        "axis_z" => slice::from_mut(&mut tokens.axis_z),
        "construction_plane" => slice::from_mut(&mut tokens.construction_plane),
        "construction_geom" => slice::from_mut(&mut tokens.construction_geom),
        "manipulator" => slice::from_mut(&mut tokens.manipulator),
        "joint_manipulator" => slice::from_mut(&mut tokens.joint_manipulator),
        "joint_axis" => slice::from_mut(&mut tokens.joint_axis),
        "preview_add" => slice::from_mut(&mut tokens.preview_add),
        "preview_new" => slice::from_mut(&mut tokens.preview_new),
        "preview_sketch" => slice::from_mut(&mut tokens.preview_sketch),
        "preview_cut" => slice::from_mut(&mut tokens.preview_cut),
        "navigator_face" => slice::from_mut(&mut tokens.navigator_face),
        "navigator_border" => slice::from_mut(&mut tokens.navigator_border),
        "navigator_text" => slice::from_mut(&mut tokens.navigator_text),
        "navigator_hover" => slice::from_mut(&mut tokens.navigator_hover),
        "rubber_band" => slice::from_mut(&mut tokens.rubber_band),
        "box_window" => slice::from_mut(&mut tokens.box_window),
        "box_crossing" => slice::from_mut(&mut tokens.box_crossing),
        "section_cap" => slice::from_mut(&mut tokens.section_cap),
        "section_hatch" => &mut tokens.section_hatch[..],
        "profile_fill" => slice::from_mut(&mut tokens.profile_fill),
        "interference" => slice::from_mut(&mut tokens.interference),
        "comb_envelope" => slice::from_mut(&mut tokens.comb_envelope),
        "comb_teeth" => slice::from_mut(&mut tokens.comb_teeth),
        "continuity" => &mut tokens.continuity[..],
        "bend_up" => slice::from_mut(&mut tokens.bend_up),
        "bend_down" => slice::from_mut(&mut tokens.bend_down),

        "sketch" => slice::from_mut(&mut tokens.sketch),
        "sketch_fixed" => slice::from_mut(&mut tokens.sketch_fixed),
        "sketch_halo" => slice::from_mut(&mut tokens.sketch_halo),
        "sketch_locked" => slice::from_mut(&mut tokens.sketch_locked),
        "sketch_conflict" => slice::from_mut(&mut tokens.sketch_conflict),
        "sketch_projected" => slice::from_mut(&mut tokens.sketch_projected),
        "sketch_lost" => slice::from_mut(&mut tokens.sketch_lost),
        "sketch_construction" => slice::from_mut(&mut tokens.sketch_construction),
        "sketch_centerline" => slice::from_mut(&mut tokens.sketch_centerline),
        "dimension" => slice::from_mut(&mut tokens.dimension),
        "dimension_driven" => slice::from_mut(&mut tokens.dimension_driven),
        "sketch_point" => slice::from_mut(&mut tokens.sketch_point),
        "sketch_point_free" => slice::from_mut(&mut tokens.sketch_point_free),
        "glyph_bg" => slice::from_mut(&mut tokens.glyph_bg),
        "glyph_edge" => slice::from_mut(&mut tokens.glyph_edge),
        "glyph_text" => slice::from_mut(&mut tokens.glyph_text),

        "agent_ok" => slice::from_mut(&mut tokens.agent_ok),
        "agent_busy" => slice::from_mut(&mut tokens.agent_busy),
        "timeline_item" => slice::from_mut(&mut tokens.timeline_item),
        "timeline_item_error" => slice::from_mut(&mut tokens.timeline_item_error),
        "timeline_marker" => slice::from_mut(&mut tokens.timeline_marker),
        "paper_white" => slice::from_mut(&mut tokens.paper_white),
        "paper_ink" => slice::from_mut(&mut tokens.paper_ink),
        "paper_blueprint" => slice::from_mut(&mut tokens.paper_blueprint),
        "paper_blueprint_ink" => slice::from_mut(&mut tokens.paper_blueprint_ink),
        "paper_prussian_blue" => slice::from_mut(&mut tokens.paper_prussian_blue),
        "paper_prussian_blue_ink" => slice::from_mut(&mut tokens.paper_prussian_blue_ink),
        "paper_dark" => slice::from_mut(&mut tokens.paper_dark),
        "paper_dark_ink" => slice::from_mut(&mut tokens.paper_dark_ink),

        "logo" => &mut tokens.logo[..],

        "icons.highlight" => slice::from_mut(&mut tokens.icons.highlight),
        "icons.agent" => slice::from_mut(&mut tokens.icons.agent),
        "icons.marker_halo" => slice::from_mut(&mut tokens.icons.marker_halo),

        _ => return None,
    };
    Some(field)
}

/// Computes a deterministic 64-bit digest over all 160 themeable colour slots of `tokens`.
pub fn color_key(tokens: &Tokens) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    let mut copy = *tokens;
    let mut hash = FNV_OFFSET;
    for key in ACTIVE_KEYS {
        if let Some(entries) = slot(&mut copy, key) {
            for colour in entries {
                for byte in colour.to_srgba_unmultiplied() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(FNV_PRIME);
                }
            }
        }
    }
    hash
}

/// Sets a named corner radius field on `tokens`, returning `false` if `name` is unknown or `value > MAX_RADIUS`.
pub(super) fn apply_radius(tokens: &mut Tokens, name: &str, value: u8) -> bool {
    if value > MAX_RADIUS {
        return false;
    }
    match name {
        "radius_sm" => tokens.radius_sm = value,
        "radius_md" => tokens.radius_md = value,
        "radius_lg" => tokens.radius_lg = value,
        "radius_xl" => tokens.radius_xl = value,
        "control_radius" => tokens.control_radius = value,
        "sketch_mode_radius" => tokens.sketch_mode_radius = value,
        _ => return false,
    }
    true
}

/// Reads all six corner radius fields of `tokens` with their JSON key names.
pub(super) fn radius_pairs(tokens: &Tokens) -> [(&'static str, u8); 6] {
    [
        ("radius_sm", tokens.radius_sm),
        ("radius_md", tokens.radius_md),
        ("radius_lg", tokens.radius_lg),
        ("radius_xl", tokens.radius_xl),
        ("control_radius", tokens.control_radius),
        ("sketch_mode_radius", tokens.sketch_mode_radius),
    ]
}
