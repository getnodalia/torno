//! The strip of saved pictures: a chip for each and one to add another.
use crate::BackingTooltipExt as _;
use crate::text::paint_text;
use crate::type_face::semibold;
use egui::{Align2, FontId, Image, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, TextureId, Ui, Vec2, WidgetInfo, vec2};
use std::f32::consts::{FRAC_PI_2, TAU};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

/// How a saved picture stands.
#[derive(Default)]
pub struct ThumbnailChoice {
    /// Its thumbnail, once there is one.
    pub texture: Option<TextureId>,
    pub selected: bool,
    /// Whether it has changes to save.
    pub modified: bool,
    /// How much of it is drawn, from 0 to 1, while it is.
    pub progress: Option<f32>,
}

/// A saved picture, with its name.
pub fn thumbnail_choice(ui: &mut Ui, key: &str, text: &str, state: ThumbnailChoice) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let picture = vec2(t.control_height + t.space_24, t.control_height + t.space_2);
    let font = semibold(t.font_small);
    let name = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), t.form_ink).size().x.min(2.0 * t.form_label_width);
    let size = vec2(t.space_4 + picture.x + t.space_8 + name + t.space_10, picture.y + 2.0 * t.space_4);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (fill, ink) = match (state.selected, response.hovered()) {
        (true, _) => (accent.soft, accent.ink),
        (false, true) => (t.hover, t.form_ink),
        (false, false) => (t.control_fill, t.form_ink),
    };
    ui.painter().rect_filled(rect, t.control_radius, fill);
    let picture = Rect::from_min_size(rect.min + Vec2::splat(t.space_4), picture);
    ui.painter().rect_filled(picture, t.radius_sm, t.dialog_footer);
    match state.texture {
        Some(texture) => Image::new((texture, picture.size())).corner_radius(t.radius_sm).paint_at(ui, picture),
        None => crate::icons::paint_ink(ui.painter(), Rect::from_center_size(picture.center(), Vec2::splat(t.space_14)), "camera", t.form_dim),
    }
    paint_text(ui, rect.with_min_x(picture.right() + t.space_8).with_max_x(rect.right() - t.space_4), text, font, ink, false);
    if state.modified {
        let dot = Rect::from_center_size(rect.right_top() + vec2(-t.space_6, t.space_6), Vec2::splat(t.space_6));
        ui.painter().circle_filled(dot.center(), t.space_3, t.warning);
        publish_rect(&format!("dialog:list:{key}:modified"), dot);
    }
    if let Some(done) = state.progress {
        ui.painter().circle_filled(picture.center(), t.space_8 + t.space_3, t.dialog_body);
        ring(ui.painter(), picture.center(), done);
        publish_rect(&format!("dialog:list:{key}:progress"), picture);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(1.0, t.form_primary), egui::StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), state.selected, text));
    publish_target(&format!("dialog:list:{key}"), rect);
    response.backing_on_hover_text(text)
}

/// A ring that fills from the top. It always shows a bit, to be seen at work.
fn ring(painter: &Painter, center: Pos2, done: f32) {
    const STEPS: u8 = 32;
    const LEAST: f32 = 0.03;
    let t = Tokens::get();
    let turn = TAU * if done.is_finite() { done.clamp(LEAST, 1.0) } else { LEAST };
    let at = |step: u8| center + t.space_8 * Vec2::angled(turn * f32::from(step) / f32::from(STEPS) - FRAC_PI_2);
    painter.circle_stroke(center, t.space_8, Stroke::new(t.space_2, t.control_fill));
    painter.add(Shape::line((0..=STEPS).map(at).collect(), Stroke::new(t.space_2, t.form_primary)));
}

/// The place of the next picture of the strip, in dashes: there is nothing there yet.
pub fn add_choice(ui: &mut Ui, label: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.control_height + t.space_8), Sense::click());
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, t.control_radius, t.hover);
    }
    let mut edge = crate::preferences::rounded_perimeter(rect.shrink(t.space_2), f32::from(t.control_radius));
    edge.extend(edge.first().copied());
    ui.painter().add(Shape::dashed_line(&edge, Stroke::new(1.0, t.control_border), t.space_3, t.space_3));
    let ink = if lit { t.form_ink } else { t.form_dim };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(t.font_subtitle), ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    response.backing_on_hover_text(label)
}
