//! The picker of a color: its areas first, then the color with the way it is written, its numbers
//! and the last ones that were picked.
use super::channel::{Channel, row};
use super::{Rgb, area, solid};
use crate::recent_colors::{MAX_RECENT_COLORS, recent_colors, remember_color};
use crate::swatch::sample_edge;
use crate::{BackingTooltipExt as _, Segments, dimension};
use egui::ecolor::HsvaGamma;
use egui::style::NumericColorSpace;
use egui::{Align, Color32, CursorIcon, Id, Layout, Rect, Rgba, RichText, Role, Sense, StrokeKind, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};
use torno_ui_text::tr;

/// The way a color is written. All the pickers share it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Bytes,
    Linear,
    Hex,
}

impl Format {
    /// Its name for the tests, and the id of what it means.
    const ALL: [(Self, &str, &str); 3] =
        [(Self::Bytes, "U8", "color.gamma"), (Self::Linear, "F", "color.linear"), (Self::Hex, "Hex", "color.hex_help")];

    /// egui knows two of them, and its own pickers use them too.
    fn get(ui: &Ui) -> Self {
        if ui.data(|data| data.get_temp::<bool>(Self::hex_key())).unwrap_or(false) {
            return Self::Hex;
        }
        match ui.global_style().visuals.numeric_color_space {
            NumericColorSpace::GammaByte => Self::Bytes,
            NumericColorSpace::Linear => Self::Linear,
        }
    }

    fn set(self, ui: &Ui) {
        ui.data_mut(|data| data.insert_temp(Self::hex_key(), self == Self::Hex));
        let space = match self {
            Self::Bytes => NumericColorSpace::GammaByte,
            Self::Linear => NumericColorSpace::Linear,
            Self::Hex => return,
        };
        ui.ctx().all_styles_mut(|style| style.visuals.numeric_color_space = space);
    }

    fn hex_key() -> Id {
        Id::unique("torno_color_as_hex")
    }

    /// The buttons to choose one, in `rect`.
    fn choose(self, ui: &mut Ui, rect: Rect) -> Self {
        let mut chosen = Self::ALL.iter().position(|(format, ..)| *format == self).unwrap_or(0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            crate::segmented(ui, &mut chosen, &["U8", "F", tr("color.hex")], Segments { compact: true, ..Default::default() });
        });
        let width = rect.width() / Self::ALL.len() as f32;
        let mut left = rect.left();
        for (_, name, meaning) in Self::ALL {
            let part = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
            ui.interact(part, ui.scope_id().with(("format", name)), Sense::hover()).backing_on_hover_text(tr(meaning));
            publish_target(&format!("color:format:{name}"), part);
            left += width;
        }
        let format = Self::ALL.get(chosen).map_or(self, |(format, ..)| *format);
        if format != self {
            format.set(ui);
        }
        format
    }
}

/// What the picker keeps from a frame to the next.
#[derive(Clone)]
struct Picker {
    rgb: Rgb,
    opacity: Option<f64>,
    /// The same color. A gray has no hue in `rgb`, nor are there bytes for each point of a drag.
    hsv: HsvaGamma,
    /// The code as it is typed.
    draft: String,
    /// Whether the code says how opaque it is.
    with_alpha: bool,
}

impl Picker {
    fn new(rgb: Rgb, opacity: Option<f64>) -> Self {
        let with_alpha = opacity.is_some_and(|opacity| opacity != 1.0);
        let mut picker = Self { rgb, opacity, hsv: solid(rgb).into(), draft: String::new(), with_alpha };
        picker.draft = picker.code();
        picker
    }

    /// Takes the color of the owner, who may have changed it.
    fn sync(&mut self, rgb: Rgb, opacity: Option<f64>) {
        if self.opacity != opacity {
            self.with_alpha |= opacity.is_some();
        } else if self.rgb == rgb {
            return;
        }
        self.opacity = opacity;
        self.set_rgb(rgb);
    }

    fn set_rgb(&mut self, rgb: Rgb) {
        if self.rgb != rgb {
            self.hsv = solid(rgb).into();
        }
        self.rgb = rgb;
        self.draft = self.code();
    }

    fn set_hsv(&mut self, h: f32, s: f32, v: f32) {
        self.hsv = HsvaGamma { h, s, v, a: 1.0 };
        let color = Color32::from(self.hsv);
        self.rgb = [color.r(), color.g(), color.b()];
        self.draft = self.code();
    }

    fn code(&self) -> String {
        let mut code: String = std::iter::once("#".to_owned()).chain(self.rgb.iter().map(|byte| format!("{byte:02x}"))).collect();
        if self.with_alpha {
            let alpha = (self.opacity.unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            code.push_str(&format!("{alpha:02x}"));
        }
        code
    }

    /// The color to paste somewhere else.
    fn written(&self, format: Format) -> String {
        match format {
            Format::Hex => self.code(),
            Format::Bytes => self.rgb.map(|byte| byte.to_string()).join(", "),
            Format::Linear => self.light().map(|light| format!("{light:.03}")).join(", "),
        }
    }

    fn light(&self) -> [f64; 3] {
        let light = Rgba::from(solid(self.rgb));
        [light.r(), light.g(), light.b()].map(f64::from)
    }
}

/// The color and the opacity, if it has one, that a code such as `#1b2c3d` or `#1b2c3dff` says.
fn read_code(code: &str) -> Option<(Rgb, Option<u8>)> {
    let digits = code.strip_prefix('#')?;
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => {
            let [_, r, g, b] = value.to_be_bytes();
            Some(([r, g, b], None))
        }
        8 => {
            let [r, g, b, a] = value.to_be_bytes();
            Some(([r, g, b], Some(a)))
        }
        _ => None,
    }
}

/// The picker of an opaque color, on its own. Whether the color was changed.
pub fn color_popover(ui: &mut Ui, rgb: &mut Rgb) -> bool {
    show(ui, rgb, None, false)
}

/// The picker. With `mixed`, to pick the color it already has is a change as well.
pub(super) fn show(ui: &mut Ui, rgb: &mut Rgb, opacity: Option<&mut f64>, mixed: bool) -> bool {
    let t = Tokens::get();
    let key = ui.scope_id().with("color_picker");
    let given = opacity.as_deref().copied();
    let mut picker = ui.data(|data| data.get_temp::<Picker>(key)).unwrap_or_else(|| Picker::new(*rgb, given));
    picker.sync(*rgb, given);
    let before = picker.clone();
    let mut accepted = false;
    let mut recent = None;
    ui.style_mut().drag_value_text_style = TextStyle::Monospace;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = t.space_10;
        areas(ui, &mut picker);
        let format = current(ui, &picker);
        match format {
            Format::Hex => accepted |= code_field(ui, &mut picker, key.with("code")),
            Format::Bytes => {
                let mut bytes = picker.rgb.map(f64::from);
                if row(ui, RGB, &mut bytes) {
                    picker.set_rgb(bytes.map(|byte| byte.round() as u8));
                }
            }
            Format::Linear => {
                let mut light = picker.light();
                if row(ui, RGB.map(|channel| Channel { max: 1.0, step: 0.01, speed: 0.003, decimals: 3, ..channel }), &mut light) {
                    let [r, g, b] = light.map(|light| light as f32);
                    let color = Color32::from(Rgba::from_rgb(r, g, b));
                    picker.set_rgb([color.r(), color.g(), color.b()]);
                }
            }
        }
        let HsvaGamma { h, s, v, .. } = picker.hsv;
        let mut hsv = [(h, 360.0), (s, 100.0), (v, 100.0)].map(|(part, max)| f64::from(part) * max);
        if row(ui, HSV, &mut hsv) {
            let [h, s, v] = hsv.map(|value| if value.is_finite() { value } else { 0.0 });
            picker.set_hsv((h / 360.0) as f32, (s / 100.0) as f32, (v / 100.0) as f32);
        }
        recent = recent_row(ui);
        if let Some(rgb) = recent {
            picker.set_rgb(rgb);
            accepted = true;
        }
    });
    note_recent(ui, key.with("recent"), picker.rgb, picker.rgb != before.rgb, recent.is_some());
    publish_rect("color:popover", ui.min_rect());
    *rgb = picker.rgb;
    if let (Some(opacity), Some(picked)) = (opacity, picker.opacity) {
        *opacity = picked;
    }
    // The hue of a gray counts too: whoever turns it wants a color of their own.
    let changed = picker.rgb != before.rgb || picker.opacity != before.opacity || picker.hsv != before.hsv;
    ui.data_mut(|data| data.insert_temp(key, picker));
    changed || (mixed && accepted)
}

const RGB: [Channel; 3] =
    [Channel::whole("R", "color.red", 255.0), Channel::whole("G", "color.green", 255.0), Channel::whole("B", "color.blue", 255.0)];
const HSV: [Channel; 3] =
    [Channel::whole("H", "color.hue", 360.0), Channel::whole("S", "color.saturation", 100.0), Channel::whole("V", "color.value", 100.0)];

/// The square of a hue, from gray to full color and from black to light, and the strip of hues.
fn areas(ui: &mut Ui, picker: &mut Picker) {
    let t = Tokens::get();
    let width = dimension(ui.available_width());
    let h = picker.hsv.h;
    let shade = |at: Vec2| Color32::from(HsvaGamma { h, s: at.x, v: 1.0 - at.y, a: 1.0 });
    let (square, picked) = area::show(ui, vec2(width, 6.0 * t.control_height), shade);
    if let Some(at) = picked {
        picker.set_hsv(h, at.x, 1.0 - at.y);
    }
    area::mark(ui, area::point(square.rect, vec2(picker.hsv.s, 1.0 - picker.hsv.v)), t.space_6);
    square.widget_info(|| WidgetInfo::labeled(Role::Unknown, ui.is_enabled(), tr("color.saturation_value")));
    publish_target("color:sv", square.rect);

    let hue = |at: Vec2| Color32::from(HsvaGamma { h: at.x, s: 1.0, v: 1.0, a: 1.0 });
    let (strip, picked) = area::show(ui, vec2(width, t.space_14), hue);
    if let Some(at) = picked {
        picker.set_hsv(at.x, picker.hsv.s, picker.hsv.v);
    }
    area::mark(ui, area::point(strip.rect, vec2(picker.hsv.h, 0.5)), t.space_6);
    strip.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(picker.hsv.h), tr("color.hue")));
    publish_target("color:hue", strip.rect);
}

/// The color, the way it is written and the button that copies it.
fn current(ui: &mut Ui, picker: &Picker) -> Format {
    let t = Tokens::get();
    let format = Format::get(ui);
    let (line, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.control_height), Sense::hover());
    let button = line.with_min_x(line.right() - t.control_height);
    let formats = line.with_max_x(button.left() - t.space_4);
    let formats = formats.with_min_x((formats.right() - 4.0 * t.control_height - t.space_12).max(line.left()));
    let sample = line.with_max_x((formats.left() - t.space_8).max(line.left()));

    ui.painter().rect(sample, t.control_radius, solid(picker.rgb), sample_edge(), StrokeKind::Inside);
    let shown = ui.interact(sample, ui.scope_id().with("sample"), Sense::hover());
    shown.widget_info(|| WidgetInfo::labeled(Role::ColorWell, true, tr("color.selected")));
    publish_target("color:current", sample);

    let format = format.choose(ui, formats);
    let copy = crate::icon_button_at(ui, button, "copy", tr("color.copy"));
    publish_target("color:copy", copy.rect);
    if copy.clicked() {
        ui.ctx().copy_text(picker.written(format));
    }
    format
}

/// The field for the code. Whether what is typed is a color, which is then taken.
fn code_field(ui: &mut Ui, picker: &mut Picker, id: Id) -> bool {
    let t = Tokens::get();
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = t.space_3;
        ui.label(RichText::new(tr("color.hex")).size(t.font_small).color(t.form_dim));
        let field = crate::cell_editor(ui, id, &mut picker.draft, tr("color.hex_hint"), false).backing_on_hover_text(tr("color.hex_help"));
        publish_target("color:hex", field.rect);
        let typed = if field.changed() { read_code(&picker.draft) } else { None };
        // An opaque color has no use for a code that says it is not.
        let Some((rgb, alpha)) = typed.filter(|(_, alpha)| picker.opacity.is_some() || alpha.is_none_or(|alpha| alpha == u8::MAX)) else {
            return false;
        };
        picker.with_alpha = alpha.is_some();
        if let (Some(opacity), Some(alpha)) = (&mut picker.opacity, alpha) {
            *opacity = f64::from(alpha) / 255.0;
        }
        picker.set_rgb(rgb);
        true
    })
    .inner
}

/// The last colors that were picked. Gives the one that is pressed.
fn recent_row(ui: &mut Ui) -> Option<Rgb> {
    let t = Tokens::get();
    let colors = recent_colors(ui.ctx());
    let mut picked = None;
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = t.space_3;
        ui.label(RichText::new(tr("color.recent")).size(t.font_small).color(t.form_dim));
        let width = dimension(ui.available_width());
        let count = MAX_RECENT_COLORS as f32;
        let side = ((width + t.space_4) / count - t.space_4).max(t.space_8);
        let (line, response) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
        publish_target("color:recent", line);
        if colors.is_empty() {
            response.backing_on_hover_text(tr("color.recent_help"));
        }
        for slot in 0..MAX_RECENT_COLORS {
            let left = line.left() + slot as f32 * (side + t.space_4);
            let rect = Rect::from_min_size(pos2(left, line.top()), Vec2::splat(side));
            let Some(rgb) = colors.get(slot) else {
                ui.painter().rect_filled(rect, t.radius_sm, t.control_fill);
                continue;
            };
            let response = ui.interact(rect, ui.scope_id().with(("recent", slot)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let rect = if response.hovered() { rect.expand(1.0) } else { rect };
            ui.painter().rect(rect, t.radius_sm, solid(*rgb), sample_edge(), StrokeKind::Inside);
            let code = Picker::new(*rgb, None).code();
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &code));
            publish_target(&format!("color:recent:{slot}"), response.rect);
            if response.clicked() {
                picked = Some(*rgb);
            }
            response.backing_on_hover_text(code);
        }
    });
    picked
}

/// What a picker has added to the last colors since it opened.
#[derive(Clone, Copy, Default)]
struct Added {
    /// When it was last drawn. If that was not in the pass before, it was closed.
    pass: u64,
    /// Whether it has a color to add once the pointer is up.
    waiting: bool,
    last: Option<Rgb>,
}

/// Adds the color to the last ones when its change is over: while it is dragged it is none yet.
/// As long as the picker is open a new one takes the place of the one before, unless that came
/// from the list.
fn note_recent(ui: &Ui, key: Id, rgb: Rgb, changed: bool, from_list: bool) {
    let pass = ui.ctx().cumulative_pass_nr();
    let kept = ui.data(|data| data.get_temp::<Added>(key)).filter(|added| pass <= added.pass.saturating_add(1));
    let mut added = kept.unwrap_or_default();
    added.pass = pass;
    added.waiting |= changed;
    if added.waiting && !ui.input(|input| input.pointer.any_down()) {
        added.waiting = false;
        remember_color(ui.ctx(), rgb, added.last.filter(|_| !from_list));
        added.last = (!from_list).then_some(rgb);
    }
    ui.data_mut(|data| data.insert_temp(key, added));
}
