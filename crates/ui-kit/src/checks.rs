//! Checkboxes, and the tick that menus, grids and reports share with them.
use crate::settings_search as search;
use crate::text::{on_pixel, paint_text};
use crate::{BackingTooltipExt as _, dimension};
use egui::{Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_text::tr_label;

/// The box of a checkbox with its middle at `center`, on whole pixels.
pub(super) fn box_at(ui: &Ui, center: Pos2) -> Rect {
    let side = Tokens::get().space_14;
    let corner = center - Vec2::splat(side / 2.0);
    Rect::from_min_size(pos2(on_pixel(ui, corner.x), on_pixel(ui, corner.y)), Vec2::splat(side))
}

/// The tick, or the bar of what is only on in part, inside `square`.
pub fn paint_check_glyph(painter: &Painter, square: Rect, mixed: bool, ink: Color32) {
    let t = Tokens::get();
    let mark = square.shrink(t.space_3);
    let mut line = vec![mark.left_center()];
    if mixed {
        line.push(mark.right_center());
    } else {
        line.extend([mark.center_bottom(), mark.right_top()]);
    }
    painter.add(Shape::line(line, Stroke::new(t.space_2, ink)));
}

/// Draws the box as it stands.
pub(super) fn paint_box(ui: &Ui, square: Rect, response: &Response, on: bool, mixed: bool) {
    let t = Tokens::get();
    let marked = on || mixed;
    let sunken = t.borders.bevel;
    let fill = match (sunken, marked, response.hovered()) {
        (Some(_), ..) => t.input_fill(),
        (None, true, _) => t.form_primary_fill,
        (None, false, true) => t.hover,
        (None, false, false) => t.control_fill,
    };
    // The only control with an edge at rest: without it an empty box would be nothing at all.
    let edge = if marked || response.hovered() || response.has_focus() { t.form_primary } else { t.control_border };
    ui.painter().rect(square, t.radius_sm, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    if let Some(bevel) = sunken {
        bevel.paint(ui.painter(), square, t.radius_sm, true, response.enabled());
    }
    if marked {
        let ink = if sunken.is_some() { t.form_ink } else { t.on_accent };
        paint_check_glyph(ui.painter(), square, mixed, ink);
    }
    if response.has_focus() {
        let around = square.expand(t.space_2);
        ui.painter().rect_stroke(around, t.radius_sm, Stroke::new(1.0, t.form_primary), StrokeKind::Outside);
    }
}

/// A box and its label.
pub fn checkbox(ui: &mut Ui, label: &str, value: &mut bool) -> Response {
    Check { label, icon: "", mixed: false }.show(ui, value)
}

/// A box, an icon and a label.
pub fn checkbox_icon(ui: &mut Ui, label: &str, icon: &str, value: &mut bool) -> Response {
    Check { label, icon, mixed: false }.show(ui, value)
}

/// A box for several things at once, `mixed` when only some are on. A click turns all on.
pub fn checkbox_indeterminate(ui: &mut Ui, label: &str, value: &mut bool, mixed: bool) -> Response {
    Check { label, icon: "", mixed }.show(ui, value)
}

struct Check<'a> {
    label: &'a str,
    icon: &'a str,
    mixed: bool,
}

impl Check<'_> {
    fn show(self, ui: &mut Ui, value: &mut bool) -> Response {
        search::note_unlabelled(ui, &[self.label]);
        if search::querying(ui) && !search::visible(ui, &[self.label]) {
            return search::hidden_response(ui);
        }
        let t = Tokens::get();
        let font = FontId::proportional(t.font_label);
        // Where the words start: after the box and the icon, each with its gap.
        let icon = if self.icon.is_empty() { 0.0 } else { t.space_6 + t.space_16 };
        let lead = t.space_14 + icon + if self.label.is_empty() { 0.0 } else { t.space_6 };
        let wraps = ui.style().wrap_mode == Some(TextWrapMode::Wrap);
        let room = if wraps { dimension(ui.available_width() - lead) } else { f32::INFINITY };
        let words = ui.painter().layout(self.label.to_owned(), font.clone(), t.form_ink, room);

        let least = ui.spacing().interact_size.y;
        let width = (lead + words.size().x).max(least).min(dimension(ui.available_width()));
        let tallest = if self.icon.is_empty() { t.space_14 } else { t.space_16 };
        let height = least.max(words.size().y).max(tallest);
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        search::remember(ui, self.label, rect);
        search::follow(ui, self.label, rect);
        if response.clicked() {
            *value = self.mixed || !*value;
            response.mark_changed();
        }
        let mixed = self.mixed && !response.changed();

        let middle = rect.center().y;
        let square = box_at(ui, pos2(rect.left() + t.space_14 / 2.0, middle));
        paint_box(ui, square, &response, *value, mixed);
        if !self.icon.is_empty() {
            let place = Rect::from_center_size(pos2(square.right() + icon - t.space_16 / 2.0, middle), Vec2::splat(t.space_16));
            let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
            crate::icons::paint_icon(&painter, place, self.icon, 1.0);
        }
        let place = rect.with_min_x((square.left() + lead).min(rect.right()));
        if wraps {
            let at = pos2(on_pixel(ui, place.left()), on_pixel(ui, middle - words.size().y / 2.0));
            ui.painter().with_clip_rect(ui.clip_rect().intersect(place)).galley(at, words, t.form_ink);
        } else {
            paint_text(ui, place, self.label, font, t.form_ink, false);
        }
        response.widget_info(|| {
            // A box without words of its own is named by its row.
            let name = if self.label.is_empty() { tr_label(crate::row_label(ui)) } else { self.label };
            let info = WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, name);
            if mixed { WidgetInfo { selected: None, ..info } } else { info }
        });
        crate::form::publish_geometry(ui, &response);
        response
    }
}

/// A box alone at `rect`, with `label` as its name and tooltip.
pub fn checkbox_at(ui: &mut Ui, rect: Rect, label: &str, value: &mut bool) -> Response {
    let mut response = ui.interact(rect, ui.make_persistent_id(("checkbox", label)), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    paint_box(ui, rect, &response, *value, false);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, label));
    response.backing_on_hover_text(label)
}

#[cfg(test)]
#[path = "checks_tests.rs"]
pub(super) mod tests;
