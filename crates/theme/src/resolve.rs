// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which palette is in effect: built-in or custom, then the logo accent and colour vision, then
//! the viewport overrides and whatever the host published for the frame.

use crate::palette::accent_logo;
use crate::state::{self, background, custom_tokens, logo_accent};
use crate::{ColorVision, Surfaces, Tokens, is_dark, viewport_dark, vision};

/// How far the idle navigator fades into the viewport.
const NAVIGATOR_FADE: f32 = 0.45;

impl Tokens {
    /// The palette of one darkness and colour vision mode, ignoring overrides of single surfaces.
    pub fn themed(dark: bool, vision: ColorVision) -> Tokens {
        let mut tokens = custom_tokens(dark).unwrap_or(if dark { Tokens::dark() } else { Tokens::light() });
        if logo_accent() {
            tokens.logo = accent_logo(tokens.accent);
        }
        tokens.with_vision(dark, vision)
    }

    /// The palette in effect without tab fades or panel overrides: it does not move during a fade.
    pub fn base() -> Tokens {
        Tokens::base_in(vision())
    }

    fn base_in(mode: ColorVision) -> Tokens {
        let dark = is_dark();
        let mut tokens = Tokens::themed(dark, mode);
        if viewport_dark() != dark {
            tokens = tokens.with_viewport(Tokens::themed(viewport_dark(), mode));
        }
        tokens.with_background(background())
    }

    /// The palette to paint with: a panel override, else the published frame, else [`Tokens::base`].
    pub fn get() -> Tokens {
        Tokens::get_in(vision())
    }

    /// [`Tokens::get`] as another colour vision mode would show it.
    pub fn get_in(mode: ColorVision) -> Tokens {
        if let Some(panel) = state::panel_override() {
            return panel;
        }
        if mode == vision() {
            return state::published(|frame| frame.tokens).unwrap_or_else(|| Tokens::base_in(mode));
        }
        let mut tokens = Tokens::base_in(mode);
        if let Some(surfaces) = state::published(|frame| Surfaces::of(frame.tokens)) {
            surfaces.apply(&mut tokens);
        }
        tokens
    }

    /// The palette of the 3D viewport and drawing overlays.
    pub fn view() -> Tokens {
        state::published(|frame| frame.view).unwrap_or_else(|| Tokens::themed(viewport_dark(), vision()).with_background(background()))
    }

    /// Replaces the viewport colour with one the user chose.
    pub fn with_background(mut self, rgb: Option<[u8; 3]>) -> Tokens {
        if let Some([r, g, b]) = rgb {
            let colour = egui::Color32::from_rgb(r, g, b);
            self.viewport_top = colour;
            self.viewport_bottom = colour;
        }
        self
    }

    /// Takes everything drawn in the viewport from `view`, keeping panels and chrome.
    pub fn with_viewport(mut self, view: Tokens) -> Tokens {
        macro_rules! take {
            ($($field:ident),* $(,)?) => { $(self.$field = view.$field;)* };
        }
        take!(
            sel_face,
            sel_edge,
            sel_edge_rim,
            hover_edge,
            hover_edge_halo,
            hover_face_lift,
            sel_profile,
            sel_profile_edge,
            hover_profile,
            hover_profile_edge,
            sel_vertex,
            origin_plane,
            origin_plane_edge,
            origin_plane_hover,
            origin_point,
            axis_x,
            axis_y,
            axis_z,
            construction_plane,
            construction_geom,
            body,
            body_edge,
            isoparm,
            manipulator,
            joint_manipulator,
            joint_axis,
            preview_add,
            preview_new,
            preview_sketch,
            preview_cut,
            navigator_face,
            navigator_border,
            navigator_text,
            navigator_hover,
            viewport_top,
            viewport_bottom,
            grid,
            grid_major,
            body_selected,
            sketch,
            sketch_fixed,
            sketch_locked,
            sketch_conflict,
            dimension,
            dimension_driven,
            sketch_point,
            sketch_point_free,
            section_cap,
            section_hatch,
            profile_fill,
            glyph_bg,
            glyph_edge,
            glyph_text,
            rubber_band,
            box_window,
            box_crossing,
            sketch_projected,
            sketch_lost,
            sketch_construction,
            sketch_centerline,
            bend_up,
            bend_down,
            interference,
            comb_envelope,
            comb_teeth,
            continuity,
            analysis,
        );
        self
    }

    /// Fades the on-screen navigator into the viewport while it is idle.
    pub fn navigator(mut self, active: bool) -> Tokens {
        if !active {
            let ground = self.viewport_top;
            for colour in
                [&mut self.navigator_face, &mut self.navigator_border, &mut self.navigator_text, &mut self.axis_x, &mut self.axis_y, &mut self.axis_z]
            {
                *colour = colour.lerp_to_gamma(ground, NAVIGATOR_FADE);
            }
        }
        self
    }
}
