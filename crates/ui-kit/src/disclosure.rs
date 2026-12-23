//! The chevron that folds and unfolds things, the same everywhere.
use crate::BackingTooltipExt as _;
use crate::icons::{paint_ink, paint_ink_flipped};
use egui::{Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;

fn around(center: Pos2) -> Rect {
    Rect::from_center_size(center, Vec2::splat(Tokens::get().form_section_icon_size))
}

/// A chevron at `center`: down over what is `open`, to the right beside what is folded.
pub fn disclosure(painter: &Painter, center: Pos2, open: bool, ink: Color32) {
    let icon = if open { "chevron" } else { "chevron_right" };
    paint_ink(painter, around(center), icon, ink);
}

/// The chevron of what opens upwards.
pub fn disclosure_up(painter: &Painter, center: Pos2, ink: Color32) {
    paint_ink_flipped(painter, around(center), "chevron", ink);
}

/// The chevron of a dropdown, which points down whether it is open or not.
pub fn dropdown_indicator(painter: &Painter, rect: Rect, ink: Color32) {
    paint_ink(painter, rect, "chevron", ink);
}

/// The ground of a fold control under the pointer, and the ink of its chevron.
fn answer(ui: &Ui, response: &Response) -> Color32 {
    let t = Tokens::get();
    if response.hovered() {
        ui.painter().rect_filled(response.rect, t.control_radius, t.hover);
    }
    if response.hovered() || response.has_focus() { t.form_ink } else { t.form_dim }
}

/// A button at `rect` that folds something; `label` says what a click does.
pub fn disclosure_button_at(ui: &mut Ui, rect: Rect, open: bool, label: &str) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id("disclosure_button"), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    let ink = answer(ui, &response);
    disclosure(ui.painter(), rect.center(), open, ink);
    response.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, ui.is_enabled(), open, label));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
    response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(label)
}

/// What folds a strip at the foot of the window. Folded, it is the name of the strip.
pub fn strip_toggle(ui: &mut Ui, expanded: bool, label: &str) -> Response {
    let t = Tokens::get();
    let side = t.control_height;
    let name = (!expanded).then(|| ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(t.font_label), t.form_ink));
    let width = side + name.as_ref().map_or(0.0, |name| t.space_6 + name.size().x);
    let (rect, response) = ui.allocate_exact_size(vec2(width, side), Sense::click());
    let ink = answer(ui, &response);
    let icon = Rect::from_min_size(rect.min, Vec2::splat(side)).shrink(t.form_icon_inset);
    let paint = if expanded { paint_ink } else { paint_ink_flipped };
    paint(ui.painter(), icon, "chevron", ink);
    if let Some(name) = name {
        let at = pos2(rect.left() + side + t.space_6, rect.center().y - name.size().y / 2.0);
        ui.painter().galley(at, name, t.form_ink);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(label)
}
