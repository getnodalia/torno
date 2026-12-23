//! Lists longer than the window.
use super::chevron;
use egui::scroll_area::ScrollBarVisibility;
use egui::{CursorIcon, Id, Response, Role, ScrollArea, Sense, Stroke, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;

/// How fast, in points a second, the rows run while the pointer rests on an end.
const SPEED: f32 = 480.0;
/// How much of what shows goes past with a click on an end.
const PAGE: f32 = 0.8;

#[derive(Clone, Copy)]
struct Reel {
    /// How tall the rows are together.
    length: f32,
    /// How much of them has gone past the top.
    past: f32,
}

/// Which end of a list a bar is at.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Top,
    Foot,
}

/// Rows in no more than `room` points. When they are taller, a bar at each end runs them: slowly
/// while it is pointed at, by most of a page when it is clicked. The wheel works as anywhere.
///
/// `id` remembers the place, so a menu that should open at its top needs a fresh one. `estimate`
/// is the rows' height until they have been drawn once.
pub fn scroll_rows<R>(ui: &mut Ui, id: Id, room: f32, estimate: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = if room.is_finite() { room.max(0.0) } else { 0.0 };
    let mut reel = ui.ctx().data(|data| data.get_temp(id)).unwrap_or(Reel { length: estimate, past: 0.0 });
    let too_long = reel.length.is_finite() && reel.length > room + 0.5;
    if !too_long {
        let shown = ui.scope(add);
        reel.length = shown.response.rect.height();
        ui.ctx().data_mut(|data| data.insert_temp(id, reel));
        return shown.inner;
    }
    let bar = Tokens::get().control_height;
    let view = (room - 2.0 * bar).max(bar);
    let last = (reel.length - view).max(0.0);
    let up = end_bar(ui, id, End::Top, reel.past.clamp(0.0, last) > 0.5);
    let start = (reel.past.clamp(0.0, last) - run(ui, &up, view)).clamp(0.0, last);
    let shown = ScrollArea::vertical()
        .id_salt(id.with("rows"))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .min_scrolled_height(view)
        .max_height(view)
        .vertical_scroll_offset(start)
        .show(ui, add);
    // The wheel, or a row brought into view, may have moved it meanwhile.
    let past = shown.state.clamped_offset().y;
    let down = end_bar(ui, id, End::Foot, past < last - 0.5);
    let length = shown.content_size.y;
    if length.is_finite() && length > 0.0 {
        reel.length = length;
    }
    reel.past = (past + run(ui, &down, view)).clamp(0.0, (reel.length - view).max(0.0));
    ui.ctx().data_mut(|data| data.insert_temp(id, reel));
    shown.inner
}

/// How far the rows go this frame because of `bar`.
fn run(ui: &Ui, bar: &Response, view: f32) -> f32 {
    let mut far = 0.0;
    if bar.hovered() {
        far += SPEED * ui.input(|input| input.stable_dt).clamp(0.0, 0.1);
        ui.ctx().request_repaint();
    }
    if bar.clicked() {
        far += view * PAGE;
    }
    far
}

/// The bar at one end; dimmed and dead when there is nothing more that way.
fn end_bar(ui: &mut Ui, id: Id, end: End, more: bool) -> Response {
    let t = Tokens::get();
    let (name, label, depth) = match end {
        End::Top => ("up", "Scroll up", -4.0),
        End::Foot => ("down", "Scroll down", 4.0),
    };
    let rect = ui.allocate_exact_size(vec2(ui.available_width(), t.control_height), Sense::hover()).0;
    let response = ui.interact(rect, id.with(name), if more { Sense::click() } else { Sense::hover() });
    let mut ink = t.form_dim;
    if !more {
        ink = ink.gamma_multiply(0.4);
    } else if response.hovered() {
        ink = t.form_primary;
        ui.painter().rect_filled(rect, t.control_radius, t.accent_soft);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    chevron(ui.painter(), rect.center(), vec2(Tokens::get().space_16, depth), false, Stroke::new(1.5, ink));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, more, label));
    torno_ui_registry::publish_target(&format!("menu:scroll_{name}"), rect);
    response
}
