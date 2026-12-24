//! What a report is made of: a list on its own tint, headers, paths and the empty state.
use crate::BackingTooltipExt as _;
use crate::metrics::dimension;
use crate::settings_search as search;
use crate::{Container, paint_text, type_face};
use egui::scroll_area::ScrollBarVisibility;
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, Response, Role, ScrollArea, Sense, Shape, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect};

/// The ground of a list: a shade off the surface it is on, and less than the controls in it.
pub(super) fn list_fill(t: &Tokens) -> Color32 {
    t.control_fill.gamma_multiply(0.5)
}

/// A list up to `height` high, which scrolls when it holds more.
pub fn report_list<R>(ui: &mut Ui, key: &str, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let list = ScrollArea::vertical()
        .id_salt(("report_list", key))
        .max_height(height)
        .auto_shrink([false, true])
        .content_margin(Margin::ZERO)
        .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded);
    list_frame(ui, key, |ui| {
        let shown = list.show(ui, add);
        publish_rect(&format!("dialog:list:{key}:viewport"), shown.inner_rect);
        publish_count(&format!("dialog:list:{key}:content_width"), f64::from(shown.content_size.x));
        shown.inner
    })
}

/// The ground of a list for one that scrolls by itself.
pub fn list_frame<R>(ui: &mut Ui, key: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = list_fill(&Tokens::get());
    list_frame_filled(ui, key, fill, 0.0, add)
}

pub(super) fn list_frame_filled<R>(ui: &mut Ui, key: &str, fill: Color32, vertical: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let inset = Margin::symmetric(t.space_10 as i8, vertical as i8);
    let frame = Frame::NONE.fill(fill).corner_radius(t.radius_lg).inner_margin(inset);
    let shown = Container::show_backing(ui, frame, |ui| {
        ui.set_min_width(dimension(ui.available_width()));
        add(ui)
    });
    publish_rect(&format!("dialog:list:{key}"), shown.response.rect);
    shown.inner
}

/// A line between two entries of a list, from side to side of it.
pub fn report_divider(ui: &mut Ui, key: &str) {
    let t = Tokens::get();
    let (_, line) = ui.allocate_space(vec2(dimension(ui.available_width()), 1.0));
    let inset = vec2(t.space_10, 0.0);
    let line = line.expand2(inset);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand2(inset));
    painter.hline(line.x_range(), line.top(), t.tertiary_border(t.dialog_rule));
    publish_rect(&format!("dialog:divider:{key}"), line);
}

/// Room for something on the row that its `actions` leave, `height` high, drawn by `add`.
fn before_actions(ui: &mut Ui, height: f32, actions: impl FnOnce(&mut Ui), add: impl FnOnce(&mut Ui, Rect) -> String) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
            let name = add(ui, rect);
            response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), &name));
            cell_handles(&name, &response);
            response.backing_on_hover_text(name);
        });
    });
}

fn cell_handles(name: &str, response: &Response) {
    let key = format!("dialog:cell:{name}");
    publish_rect(&key, response.rect);
    publish_handle(&key, response.rect.center());
}

/// A path to read, with its actions beside it.
pub fn path_chip(ui: &mut Ui, path: &str, actions: impl FnOnce(&mut Ui)) {
    let t = Tokens::get();
    let height = t.control_height;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_8;
        before_actions(ui, height, actions, |ui, chip| {
            ui.painter().rect_filled(chip, t.control_radius, t.control_fill);
            paint_text(ui, chip.shrink2(vec2(t.space_8, 0.0)), path, FontId::monospace(t.font_small), t.form_dim, false);
            path.to_owned()
        });
    });
}

/// What a report is about and when it happened, with its actions beside it. `count` says how
/// many times when it was more than one, and `name` is the whole of it in one line.
pub fn report_header(ui: &mut Ui, kind: &str, count: u64, time: &str, name: &str, actions: impl FnOnce(&mut Ui)) {
    let t = Tokens::get();
    before_actions(ui, t.control_height + t.space_8, actions, |ui, rect| {
        let (title, when) = rect.split_top_bottom_at_fraction(0.5);
        let strong = type_face::semibold(t.font_label);
        let small = FontId::proportional(t.font_small);
        let times = (count > 1).then(|| ui.painter().layout_no_wrap(format!("×{count}"), small, t.form_dim));
        let badge = times.as_ref().map_or(0.0, |times| times.size().x + t.space_12);
        let words = ui.painter().layout_no_wrap(kind.to_owned(), strong.clone(), t.form_ink).size().x;
        let room = (title.width() - badge - t.space_6).max(0.0);
        let (words, rest) = title.split_left_right_at_x(title.left() + words.min(room));
        paint_text(ui, words, kind, strong, t.form_ink, false);
        if let Some(times) = times {
            let pill = Rect::from_min_size(pos2(rest.left() + t.space_6, title.top()), vec2(badge, title.height()));
            ui.painter().rect_filled(pill, pill.height() / 2.0, t.control_fill);
            ui.painter().galley(pill.center() - times.size() / 2.0, times, t.form_dim);
        }
        paint_text(ui, when, time, FontId::monospace(t.font_small), t.form_dim, false);
        name.to_owned()
    });
}

/// Where a list would be when there is nothing in it.
pub fn empty_box(ui: &mut Ui, key: &str, message: &str) {
    if search::querying(ui) {
        if search::texts_hit(ui, &[message]) {
            search::reveal(ui);
        } else if search::suppress_chrome(ui) || !ui.is_visible() {
            return;
        }
    }
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), 3.0 * t.control_height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let mut edge = crate::preferences::rounded_perimeter(rect.shrink(0.5), f32::from(t.radius_lg));
    edge.extend(edge.first().copied());
    ui.painter().extend(Shape::dashed_line(&edge, t.control_border_stroke(t.control_border), t.space_4, t.space_4));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, message, FontId::proportional(t.font_label), t.form_dim);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), message));
    publish_rect(&format!("dialog:note:{key}"), rect);
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
