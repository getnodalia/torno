// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colour vision modes. A mode moves only the state and category colours that would otherwise
//! collapse, to other Nodalia colours checked under simulated colour loss.

use egui::Color32;
use nodalia_theme::{Accent, Mode};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use torno_color::AnalysisColors;

use crate::Tokens;
use crate::color::{alpha, mix};
use crate::icon_strokes as strokes;
use crate::ndl::c;
use crate::palette::{ramp, stroke};

/// The colour vision treatment the user asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorVision {
    #[default]
    Off,
    Protan,
    Deutan,
    Tritan,
}

impl ColorVision {
    pub const ALL: [ColorVision; 4] = [ColorVision::Off, ColorVision::Protan, ColorVision::Deutan, ColorVision::Tritan];

    /// The stored name of the mode.
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Protan => "protan",
            Self::Deutan => "deutan",
            Self::Tritan => "tritan",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// Message id of the mode's name.
    pub fn label_id(self) -> &'static str {
        match self {
            Self::Off => "ui.colour_vision_off",
            Self::Protan => "ui.colour_vision_protan",
            Self::Deutan => "ui.colour_vision_deutan",
            Self::Tritan => "ui.colour_vision_tritan",
        }
    }

    /// Message id of the mode's help text.
    pub fn help_id(self) -> &'static str {
        match self {
            Self::Off => "ui.colour_vision_off_tip",
            Self::Protan => "ui.colour_vision_protan_tip",
            Self::Deutan => "ui.colour_vision_deutan_tip",
            Self::Tritan => "ui.colour_vision_tritan_tip",
        }
    }
}

impl Serialize for ColorVision {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

/// Anything that is not a known name reads as `Off`, so preferences from another version still load.
impl<'de> Deserialize<'de> for ColorVision {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(value.as_str().and_then(Self::from_id).unwrap_or_default())
    }
}

/// An NDL colour of one app's accent in one appearance mode.
macro_rules! ndl_colour {
    ($mode:ident, $accent:ident, $field:ident) => {
        const { c(Mode::$mode.palette_with(Accent::$accent).$field) }
    };
}

/// Opacity of the translucent previews, as in the built-in palettes.
const PREVIEW_ALPHA: u8 = 110;

const fn unit(colour: Color32) -> [f32; 3] {
    [colour.r() as f32 / 255.0, colour.g() as f32 / 255.0, colour.b() as f32 / 255.0]
}

const NEUTRAL: [f32; 3] = unit(ndl_colour!(Light, Nodalia, border_default));
/// Draft and accessibility shading for red-green loss: blue, neutral, orange.
const BLUE_ORANGE: [[f32; 3]; 3] = [unit(ndl_colour!(Light, Vortia, accent_default)), NEUTRAL, unit(ndl_colour!(Dark, Luz, accent_default))];
/// The same for blue-yellow loss: teal, neutral, red.
const TEAL_RED: [[f32; 3]; 3] = [unit(ndl_colour!(Light, Codigo, accent_default)), NEUTRAL, unit(ndl_colour!(Light, Buzon, accent_default))];

impl Tokens {
    /// This palette for a colour vision mode; `Off` returns it unchanged.
    pub fn with_vision(mut self, dark: bool, vision: ColorVision) -> Tokens {
        let shades = match vision {
            ColorVision::Off => return self,
            ColorVision::Protan | ColorVision::Deutan => {
                self.glyph_text = stroke(strokes::CONSTRAINT_RED_GREEN, dark);
                self.construction_geom = stroke(strokes::CONSTRUCTION_RED_GREEN, dark);
                self.sketch_accent = stroke(strokes::SKETCH_RED_GREEN, dark);
                if dark {
                    dark_red_green(&mut self);
                } else {
                    light_red_green(&mut self);
                }
                BLUE_ORANGE
            }
            ColorVision::Tritan => {
                self.glyph_text = stroke(strokes::CONSTRAINT_BLUE_YELLOW, dark);
                self.construction_geom = stroke(strokes::CONSTRUCTION_BLUE_YELLOW, dark);
                if dark {
                    dark_blue_yellow(&mut self);
                } else {
                    light_blue_yellow(&mut self);
                }
                TEAL_RED
            }
        };
        // Planes are construction geometry too, at their own opacity.
        self.origin_plane = alpha(self.construction_geom, self.origin_plane.a());
        self.origin_plane_edge = self.construction_geom;
        self.construction_plane = alpha(self.construction_geom, self.construction_plane.a());
        let [positive, _, negative] = shades;
        self.analysis = AnalysisColors { draft: shades, access: [positive, negative], hatch: true, ..self.analysis };
        [self.figure_axis_x, self.figure_axis_y, self.figure_axis_z] = self.axes();
        self.figure_ok = self.sketch_fixed;
        self.figure_warn = self.sketch;
        self.figure_conflict = self.error;
        self
    }
}

fn light_red_green(t: &mut Tokens) {
    t.sketch_locked = ndl_colour!(Light, Codigo, accent_default);
    t.sketch_projected = ndl_colour!(Light, Toma, accent_pressed);
    t.sketch_construction = ndl_colour!(LightHc, Luz, accent_hover);
    t.axis_y = ndl_colour!(Light, Brujula, accent_default);
    t.preview_cut = alpha(ndl_colour!(Light, Lienzo, accent_pressed), PREVIEW_ALPHA);
    t.error = ndl_colour!(Light, Pluma, accent_hover);
    t.sketch_conflict = t.error;
    t.warning = ndl_colour!(LightHc, Luz, accent_hover);
    t.form_error = ndl_colour!(Light, Buzon, accent_hover);
    // Success reads blue, so its badge stays apart from the error one.
    t.form_success_fill = ndl_colour!(Light, Nodalia, status_info_bg);
    t.timeline_item_error = ndl_colour!(Dark, Lienzo, accent_default);
}

fn light_blue_yellow(t: &mut Tokens) {
    t.sketch_locked = ndl_colour!(Light, Pulso, accent_pressed);
    t.sketch_lost = ndl_colour!(Light, Buzon, accent_default);
    t.sketch_construction = ndl_colour!(Light, Luz, accent_pressed);
    t.box_window = ndl_colour!(Light, Papel, accent_pressed);
    t.preview_sketch = ndl_colour!(Light, Papel, accent_default);
    t.preview_new = ndl_colour!(LightHc, Letra, accent_hover);
    // A selected face is gold here, so what a feature adds goes back to green.
    t.preview_add = ndl_colour!(Light, Nodalia, status_success_fg);
    t.sel_face = ndl_colour!(Dark, Torno, accent_default);
}

fn dark_red_green(t: &mut Tokens) {
    // The sketch stroke turns teal here, so its tab ink and tint follow.
    [_, t.sketch_ink, t.sketch_soft] = const { ramp(true, Accent::Nodalia) };
    t.sketch = ndl_colour!(Dark, Vortia, accent_pressed);
    t.sketch_point_free = t.sketch;
    t.sketch_locked = ndl_colour!(Dark, Codigo, accent_hover);
    // Lightened a touch so it reads on the 3D view.
    t.sketch_centerline = mix(ndl_colour!(Light, Forja, accent_default), Color32::WHITE, 6);
    t.axis_y = ndl_colour!(Dark, Brujula, accent_pressed);
    t.joint_axis = ndl_colour!(Dark, Codigo, accent_hover);
    // A selected face is gold here, so what a feature adds goes back to green.
    t.preview_add = ndl_colour!(Dark, Nodalia, status_success_fg);
    t.preview_cut = alpha(ndl_colour!(Light, Buzon, accent_default), PREVIEW_ALPHA);
    t.form_success = ndl_colour!(Dark, Codigo, accent_hover);
    t.form_success_fill = ndl_colour!(Dark, Nodalia, accent_subtle);
    // Darker, so a failed feature stays apart from the gold of a selected one.
    t.timeline_item_error = mix(t.timeline_item_error, Color32::BLACK, 20);
}

fn dark_blue_yellow(t: &mut Tokens) {
    // A deeper gold in the wash, so a chosen timeline row stays apart from its neighbours and its
    // text keeps its contrast.
    t.accent_soft = mix(t.accent_soft, ndl_colour!(Light, Torno, accent_default), 6);
    t.sketch = ndl_colour!(Dark, Vortia, accent_pressed);
    t.sketch_point_free = t.sketch;
    t.sketch_locked = ndl_colour!(Dark, Brujula, accent_hover);
    t.sketch_centerline = ndl_colour!(Dark, Torno, accent_pressed);
    t.sketch_construction = ndl_colour!(Dark, Luz, accent_hover);
    t.box_crossing = ndl_colour!(DarkHc, Pulso, accent_hover);
    t.preview_sketch = ndl_colour!(Light, Nodalia, accent_default);
    t.preview_new = ndl_colour!(Dark, Vortia, accent_pressed);
    // A selected face is gold here, so what a feature adds goes back to green.
    t.preview_add = ndl_colour!(Dark, Nodalia, status_success_fg);
    t.preview_cut = alpha(ndl_colour!(Dark, Buzon, accent_pressed), PREVIEW_ALPHA);
    t.sel_face = ndl_colour!(Dark, Torno, accent_hover);
    t.joint_manipulator = ndl_colour!(Dark, Vinilo, accent_default);
    t.error = ndl_colour!(Dark, Buzon, accent_pressed);
    t.sketch_conflict = t.error;
}
