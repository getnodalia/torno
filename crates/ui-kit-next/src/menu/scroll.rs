// SPDX-License-Identifier: MIT OR Apache-2.0
//! A list taller than its room gets a bar at each end instead of a scroll bar.

use egui::{Id, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use crate::{dimension, icons, style, widget};

/// Points scrolled per second while the pointer rests on a bar.
const HOVER_SPEED: f32 = 480.0;
/// The part of the visible page a click on a bar jumps.
const CLICK_PAGE: f32 = 0.8;
/// The longest step one frame may scroll for, in seconds.
const LONGEST_STEP: f32 = 0.1;

#[derive(Clone, Copy)]
struct Scrolled {
    offset: f32,
    content: f32,
    pass: u64,
    at: egui::Pos2,
}

struct Bar {
    handle: &'static str,
    name: &'static str,
    glyph: &'static str,
}

const UP: Bar = Bar { handle: "menu:scroll_up", name: "Scroll up", glyph: "ndl:chevron-up" };
const DOWN: Bar = Bar { handle: "menu:scroll_down", name: "Scroll down", glyph: "ndl:chevron-down" };

/// How far a bar scrolls this frame.
fn bar(ui: &mut Ui, id: Id, rect: Rect, which: &Bar, usable: bool, page: f32) -> f32 {
    let t = Tokens::get();
    let response = ui.interact(rect, id.with(which.handle), if usable { Sense::click() } else { Sense::hover() });
    let name = torno_ui_text::tr_label(which.name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, usable, name));
    if ui.is_visible() {
        publish_target(which.handle, rect);
    }
    let over = usable && response.hovered();
    if over {
        ui.painter().rect_filled(rect, style::control_radius(&t), t.hover);
    }
    let side = nodalia_theme::size::ICON_SMALL.min(rect.height());
    let ink = if usable { t.form_ink } else { t.form_dim };
    icons::paint_ink(ui.painter(), Rect::from_center_size(rect.center(), vec2(side, side)), which.glyph, ink);
    if response.clicked() {
        ui.ctx().request_repaint();
        CLICK_PAGE * page
    } else if over {
        ui.ctx().request_repaint();
        HOVER_SPEED * ui.input(|i| i.stable_dt).clamp(0.0, LONGEST_STEP)
    } else {
        0.0
    }
}

/// Shows `add` in at most `room` points of height. `estimate` is its height before it has been
/// measured.
pub fn scroll_rows<R>(ui: &mut Ui, id: Id, room: f32, estimate: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let room = if room.is_nan() { 0.0 } else { room.max(0.0) };
    let pass = ui.ctx().cumulative_pass_nr();
    let top = ui.cursor().min;
    let key = id.with("menu-scroll");
    let kept: Option<Scrolled> = ui.data(|d| d.get_temp(key));
    // A menu opened again, or somewhere else, starts at its top.
    let kept = kept.filter(|s| pass.saturating_sub(s.pass) <= 1 && s.at.distance(top) < 1.0);
    let content = kept.map_or_else(|| dimension(estimate), |s| s.content);
    if content <= room {
        let out = ui.scope(add);
        let content = out.response.rect.height();
        ui.data_mut(|d| d.insert_temp(key, Scrolled { offset: 0.0, content, pass, at: top }));
        if content > room + 0.5 {
            ui.ctx().request_repaint();
        }
        return out.inner;
    }
    let width = widget::available(ui);
    let (outer, _) = ui.allocate_at_least(vec2(width, room), Sense::hover());
    let outer = Rect::from_min_size(outer.min, vec2(outer.width(), room));
    let height = t.control_height.min(room / 2.0);
    let page = dimension(room - 2.0 * height);
    let limit = dimension(content - page);
    let mut offset = kept.map_or(0.0, |s| s.offset).clamp(0.0, limit);
    let up = Rect::from_min_size(outer.min, vec2(outer.width(), height));
    let down = Rect::from_min_size(pos2(outer.left(), outer.bottom() - height), vec2(outer.width(), height));
    offset -= bar(ui, id, up, &UP, offset > 0.0, page);
    offset += bar(ui, id, down, &DOWN, offset < limit, page);
    let view = Rect::from_min_max(pos2(outer.left(), up.bottom()), pos2(outer.right(), down.top().max(up.bottom())));
    if ui.rect_contains_pointer(view) {
        offset -= ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
    }
    offset = offset.clamp(0.0, limit);
    let inner = Rect::from_min_size(pos2(view.left(), view.top() - offset), vec2(view.width(), content.max(page)));
    let mut child = ui.new_child(UiBuilder::new().scope_id(key).max_rect(inner).layout(*ui.layout()));
    child.set_clip_rect(ui.clip_rect().intersect(view));
    let out = add(&mut child);
    let measured = child.min_rect().height();
    ui.data_mut(|d| d.insert_temp(key, Scrolled { offset, content: measured, pass, at: top }));
    out
}
