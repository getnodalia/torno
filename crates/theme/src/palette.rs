// SPDX-License-Identifier: MIT OR Apache-2.0
//! The built-in light and dark palettes, derived from Nodalia Design at compile time.

use egui::Color32;
use nodalia_theme::engineering::{layout, size as type_size};
use nodalia_theme::{Accent, Density, Mode, border_width, font_size, radius, size, space};
use torno_color::AnalysisColors;

use crate::color::{alpha, mix};
use crate::ndl::{self, accented, c};
use crate::{Borders, IconColors, Tokens, icon_strokes};

/// Colours that `torno_engine::view::colors` also draws with (the theme cannot depend on the engine):
/// the three axes, then projected, lost, construction and centreline sketch geometry.
const ENGINE_AXES: [Color32; 3] = [Color32::from_rgb(220, 60, 60), Color32::from_rgb(60, 170, 60), Color32::from_rgb(60, 100, 230)];
const ENGINE_PROJECTED: Color32 = Color32::from_rgb(150, 60, 190);
const ENGINE_LOST: Color32 = Color32::from_rgb(200, 60, 90);
const ENGINE_CONSTRUCTION: Color32 = Color32::from_rgb(230, 130, 40);
const ENGINE_CENTERLINE: Color32 = Color32::from_rgb(200, 110, 60);

/// An icon stroke for one darkness.
pub(crate) const fn stroke(pair: [[u8; 3]; 2], dark: bool) -> Color32 {
    let [light_stroke, dark_stroke] = pair;
    let [r, g, b] = if dark { dark_stroke } else { light_stroke };
    Color32::from_rgb(r, g, b)
}

/// A tab ramp of another app's accent: fill, label ink, tint.
pub(crate) const fn ramp(dark: bool, accent: Accent) -> [Color32; 3] {
    let p = accented(dark, accent);
    [c(p.accent_default), c(p.accent_text), c(p.accent_subtle)]
}

const fn build(dark: bool) -> Tokens {
    let p = ndl::palette(dark);
    let mode = if dark { Mode::Dark } else { Mode::Light };
    let light = ndl::palette(false);
    let night = ndl::palette(true);

    let ink = c(p.text_primary);
    let dim = c(p.text_secondary);
    let quiet = c(p.text_tertiary);
    let panel = c(p.surface_panel);
    let raised = c(p.surface_raised);
    let overlay = c(p.surface_overlay);
    let sunken = c(p.surface_sunken);
    let accent = c(p.accent_default);
    let accent_hover = c(p.accent_hover);
    let accent_text = c(p.accent_text);
    let success = c(p.status_success_fg);
    let warning = c(p.status_warning_fg);
    let danger = c(p.status_danger_fg);
    let info = c(p.status_info_fg);

    // The flat 3D view the engineering apps share: the background and its two grid inks.
    let [viewport, grid, grid_major] = if dark {
        [Color32::from_rgb(43, 46, 56), Color32::from_rgb(56, 60, 72), Color32::from_rgb(71, 76, 90)]
    } else {
        [Color32::from_rgb(240, 241, 245), Color32::from_rgb(212, 215, 223), Color32::from_rgb(188, 192, 204)]
    };
    // Solids are steel: a cool mid-grey that the edges, the gold selection and the tints read on.
    let body = if dark { Color32::from_rgb(104, 114, 131) } else { Color32::from_rgb(148, 159, 175) };
    let body_edge = if dark { c(p.surface_window) } else { dim };
    // Where the control colour would vanish into the raised surface, step it once.
    let vanishes = p.control_bg.r == p.surface_raised.r && p.control_bg.g == p.surface_raised.g && p.control_bg.b == p.surface_raised.b;
    let control = if vanishes { c(p.control_bg_hover) } else { c(p.control_bg) };

    let sketch = ramp(dark, Accent::Brujula);
    let surface = ramp(dark, Accent::Vortia);
    let mesh = ramp(dark, Accent::Trama);
    let form = ramp(dark, Accent::Toma);
    let sheet = ramp(dark, Accent::Papel);
    let render = ramp(dark, Accent::Pluma);

    let [axis_x, axis_y, axis_z] = ENGINE_AXES;

    Tokens {
        app_bar: c(p.surface_window),
        app_bar_separator: c(p.border_default),
        app_bar_text: ink,
        app_bar_hover: alpha(ink, 20),
        app_bar_hover_subtle: alpha(ink, 12),
        app_bar_hover_button: alpha(ink, 26),
        app_bar_hover_strong: alpha(ink, 40),
        app_bar_tab_active: raised,

        toolbar: panel,
        panel,
        panel_header: raised,
        timeline: panel,
        border: c(p.border_subtle),
        text: ink,
        text_dim: dim,
        icon: dim,
        accent,
        accent_soft: c(p.accent_subtle),
        on_accent: c(p.text_on_accent),
        hover: c(p.control_bg_hover),
        selected_ink: accent_text,
        selected_bg: c(p.selection_bg),
        chip: accent,
        error: danger,
        warning,
        field: control,
        control_fill: control,
        control_border: c(p.border_default),
        tab_on_fill_dark: c(light.text_primary),

        sketch_accent: stroke(icon_strokes::SKETCH_PRIMARY, dark),
        sketch_ink: sketch[1],
        sketch_soft: sketch[2],
        surface_fill: surface[0],
        surface_ink: surface[1],
        surface_soft: surface[2],
        mesh_fill: mesh[0],
        mesh_ink: mesh[1],
        mesh_soft: mesh[2],
        form_fill: form[0],
        form_tab_ink: form[1],
        form_soft: form[2],
        sheet_fill: sheet[0],
        sheet_ink: sheet[1],
        sheet_soft: sheet[2],
        render_fill: render[0],
        render_ink: render[1],
        render_soft: render[2],
        surface_accent: surface[0],
        mesh_accent: mesh[0],
        form_accent: form[0],
        render_accent: render[0],

        dialog_bg: overlay,
        dialog_body: overlay,
        dialog_footer: overlay,
        dialog_border: c(p.border_subtle),
        dialog_rule: c(p.border_subtle),
        dialog_label: dim,
        overlay: alpha(overlay, 240),
        form_ink: ink,
        form_dim: dim,
        form_primary: accent_text,
        form_primary_fill: if dark { accent } else { accent_text },
        form_error: danger,
        form_error_fill: c(p.status_danger_bg),
        form_success: success,
        form_success_fill: c(p.status_success_bg),

        pref_well: sunken,
        pref_note: warning,
        pref_note_fill: c(p.status_warning_bg),
        pref_on_accent: c(p.text_on_accent),
        pref_ok: success,
        pref_ok_fill: c(p.status_success_bg),
        pref_disabled: c(p.text_disabled),
        figure_ground: sunken,
        figure_card: raised,
        figure_line: quiet,
        figure_highlight: c(night.text_primary),
        figure_shadow: alpha(c(light.text_primary), 90),
        figure_face_top: if dark { c(p.border_default) } else { panel },
        figure_face_left: c(p.control_bg_pressed),
        figure_face_right: if dark { raised } else { c(p.border_default) },
        figure_white: Color32::WHITE,
        figure_black: Color32::BLACK,
        figure_accent: accent_text,
        figure_reference: info,
        figure_axis_x: danger,
        figure_axis_y: success,
        figure_axis_z: info,
        figure_ok: success,
        figure_warn: warning,
        figure_conflict: danger,

        nav_hover: c(p.control_bg_hover),
        nav_press: c(p.control_bg_pressed),
        nav_dim: quiet,
        nav_viewport: panel,
        nav_tip: c(p.surface_inverse),
        nav_tip_ink: c(p.text_inverse),
        nav_tip_key_border: mix(c(p.surface_inverse), c(p.text_inverse), 35),
        nav_field: c(p.control_field_bg),
        file_background: c(p.surface_window),
        file_image_tint: Color32::WHITE,
        library_highlights: [
            c(mode.palette_with(Accent::Buzon).accent_default),
            c(mode.palette_with(Accent::Luz).accent_default),
            c(mode.palette_with(Accent::Brujula).accent_default),
            c(mode.palette_with(Accent::Vortia).accent_default),
            c(mode.palette_with(Accent::Trama).accent_default),
        ],

        viewport_top: viewport,
        viewport_bottom: viewport,
        grid,
        grid_major,
        body,
        body_edge,
        isoparm: mix(body, body_edge, 40),
        body_selected: mix(body, accent, 35),
        sel_face: mix(body, accent, 65),
        sel_edge: accent,
        sel_edge_rim: panel,
        hover_edge: accent_hover,
        hover_edge_halo: alpha(panel, 160),
        hover_face_lift: 24,
        sel_profile: mix(viewport, accent, 30),
        sel_profile_edge: accent,
        hover_profile: alpha(accent_hover, 60),
        hover_profile_edge: accent_hover,
        sel_vertex: accent,
        origin_plane: alpha(stroke(icon_strokes::CONSTRUCTION_PRIMARY, dark), 40),
        origin_plane_edge: stroke(icon_strokes::CONSTRUCTION_PRIMARY, dark),
        origin_plane_hover: alpha(accent_hover, 70),
        origin_point: quiet,
        axis_x,
        axis_y,
        axis_z,
        construction_plane: alpha(stroke(icon_strokes::CONSTRUCTION_PRIMARY, dark), 50),
        construction_geom: stroke(icon_strokes::CONSTRUCTION_PRIMARY, dark),
        manipulator: accent,
        joint_manipulator: c(mode.palette_with(Accent::Trama).accent_default),
        joint_axis: c(mode.palette_with(Accent::Nodalia).accent_default),
        // What a feature adds is the gold of what is being made, as in the tools' own icons.
        preview_add: Color32::from_rgb(212, 172, 50),
        preview_new: info,
        preview_sketch: c(mode.palette_with(Accent::Nodalia).accent_default),
        preview_cut: alpha(danger, 110),
        navigator_face: raised,
        navigator_border: c(p.border_strong),
        navigator_text: ink,
        navigator_hover: c(p.accent_subtle),
        rubber_band: accent,
        box_window: info,
        box_crossing: success,
        section_cap: mix(body, warning, 45),
        section_hatch: [c(light.text_primary), c(light.text_secondary)],
        profile_fill: alpha(info, 45),
        interference: danger,
        comb_envelope: c(mode.palette_with(Accent::Trama).accent_default),
        comb_teeth: c(mode.palette_with(Accent::Lienzo).accent_default),
        // The same in every colour vision mode, so these are picked to stay apart in all of them.
        continuity: if dark {
            [success, c(Mode::Dark.palette_with(Accent::Letra).accent_pressed), warning, c(Mode::Dark.palette_with(Accent::Buzon).accent_pressed)]
        } else {
            [
                c(Mode::Light.palette_with(Accent::Brujula).accent_default),
                c(Mode::Light.palette_with(Accent::Letra).accent_pressed),
                warning,
                c(Mode::LightHc.palette_with(Accent::Buzon).accent_hover),
            ]
        },
        bend_up: c(mode.palette_with(Accent::Vortia).accent_default),
        bend_down: warning,

        sketch: info,
        sketch_fixed: ink,
        sketch_halo: viewport,
        sketch_locked: success,
        sketch_conflict: danger,
        sketch_projected: ENGINE_PROJECTED,
        sketch_lost: ENGINE_LOST,
        sketch_construction: ENGINE_CONSTRUCTION,
        sketch_centerline: ENGINE_CENTERLINE,
        // Apart from the secondary ink of the chrome, so a dimension is told from an icon.
        dimension: mix(dim, ink, 20),
        dimension_driven: if dark { mix(quiet, viewport, 20) } else { quiet },
        sketch_point: ink,
        sketch_point_free: info,
        glyph_bg: raised,
        glyph_edge: c(p.border_default),
        glyph_text: stroke(icon_strokes::CONSTRAINT_PRIMARY, dark),

        agent_ok: success,
        agent_busy: warning,
        timeline_item: c(p.control_bg),
        timeline_item_error: if dark { c(p.status_danger_bg) } else { mix(c(p.status_danger_bg), danger, 18) },
        timeline_marker: quiet,
        // Papers are how a sheet looks, not part of the theme: the same in every palette.
        // Never pure white, so a sheet stands off a white surface.
        paper_white: mix(c(light.surface_panel), c(light.surface_sunken), 50),
        paper_ink: c(light.text_primary),
        // The blueprint blue of the Blueprint theme file, so a sheet that follows it matches.
        paper_blueprint: Color32::from_rgb(31, 78, 143),
        paper_blueprint_ink: c(light.surface_sunken),
        paper_prussian_blue: c(Mode::Dark.palette_with(Accent::Vortia).accent_subtle),
        paper_prussian_blue_ink: c(light.surface_sunken),
        paper_dark: c(night.surface_panel),
        paper_dark_ink: c(night.text_primary),
        logo: if dark {
            [c(light.accent_subtle), c(night.accent_default), c(light.accent_default)]
        } else {
            [c(night.accent_default), c(light.accent_default), c(light.accent_pressed)]
        },

        radius_sm: radius::SM as u8,
        radius_md: radius::MD as u8,
        radius_lg: space::SM as u8,
        radius_xl: radius::LG as u8,
        control_radius: radius::MD as u8,
        sketch_mode_radius: radius::MD as u8,

        space_2: space::XXS,
        space_3: (space::XXS + space::XS) / 2.0,
        space_4: space::XS,
        space_6: (space::XS + space::SM) / 2.0,
        space_8: space::SM,
        space_10: (space::SM + space::MD) / 2.0,
        space_12: space::MD,
        space_14: (space::MD + space::LG) / 2.0,
        space_16: space::LG,
        space_24: space::XL,

        font_badge: font_size::CAPTION - 2.0,
        font_micro: font_size::CAPTION - 1.0,
        font_panel: type_size::CAPTION,
        font_small: type_size::CAPTION,
        font_caption: type_size::VALUE,
        font_body: font_size::SMALL,
        font_label: type_size::BODY,
        font_button: type_size::BODY,
        // One point over NDL's panel title, the size of the shell's own headings.
        font_heading: type_size::PANEL_TITLE + 1.0,
        font_subtitle: font_size::LARGE,
        font_intro: font_size::LARGE,
        font_article_heading: type_size::DIALOG_TITLE,
        font_page_heading: font_size::TITLE,
        font_title: font_size::HEADLINE,
        font_display: font_size::DISPLAY,
        font_start_title: type_size::PAGE_TITLE,
        font_triad: font_size::CAPTION - 1.0,
        font_compass: font_size::BODY,
        font_section_tracking: 0.04,

        control_height: layout::PROPERTY_ROW,
        // NDL's property label column (112) leaves no room for the values in a form card.
        form_label_width: 70.0,
        form_gap_y: (space::XS + space::SM) / 2.0,
        form_footer_height: Density::REGULAR.control_height + 2.0 * space::SM,
        form_header_height: layout::TITLE_BAR,
        form_card_width: layout::BROWSER_WIDTH,
        form_icon_size: size::ICON_MEDIUM,
        form_close_size: layout::TREE_ROW,
        form_inset: space::SM,
        form_icon_inset: space::XS,
        form_section_icon_size: size::ICON_SMALL,
        form_checkbox_height: size::TARGET_MIN,
        form_button_height: layout::PROPERTY_ROW,
        sketch_palette_width: size::SIDEBAR,
        sketch_mode_size: Density::REGULAR.control_height,
        sketch_mode_border: border_width::THIN,
        sketch_palette_alpha: 0.95,
        sketch_mode_tint: 0.16,
        sketch_footer_icon_size: size::ICON_MEDIUM,

        borders: Borders::LEGACY,
        analysis: AnalysisColors::DEFAULT,
        icons: IconColors {
            highlight: accent_hover,
            agent: c(mode.palette_with(Accent::Toma).accent_default),
            marker_halo: if dark { c(light.text_primary) } else { c(light.surface_panel) },
        },
    }
}

const LIGHT: Tokens = build(false);
const DARK: Tokens = build(true);

impl Tokens {
    /// The built-in light palette.
    pub const fn light() -> Tokens {
        LIGHT
    }

    /// The built-in dark palette.
    pub const fn dark() -> Tokens {
        DARK
    }

    /// The X, Y and Z axis colours.
    pub const fn axes(&self) -> [Color32; 3] {
        [self.axis_x, self.axis_y, self.axis_z]
    }
}

/// A light, plain and dark step of the palette's own accent, for the logo.
pub(crate) fn accent_logo(accent: Color32) -> [Color32; 3] {
    let plain = accent.to_opaque();
    [plain.lerp_to_gamma(Color32::WHITE, 0.35), plain, plain.lerp_to_gamma(Color32::BLACK, 0.35)]
}
