//! What a panel is drawn with: its ground, its header and tabs, what resizes and scrolls it, and
//! what shows where it would go while it is dragged. Where each panel is and what happens to it is
//! up to the panel system.
mod control;
mod preview;
mod scroll;
mod tab;

pub use control::*;
pub use preview::*;
pub use scroll::*;
pub use tab::*;

use crate::container::Area;
use crate::frame::Side;
use crate::{Container, Surface};
use egui::accesskit::Role;
use egui::{Color32, Context, Frame, Id, LayerId, Order, Rect, Sense, Ui, UiBuilder, vec2};
use std::f32::consts::FRAC_1_SQRT_2;
use torno_theme::Tokens;

pub fn panel_host_container(ctx: &Context, floating: bool) -> Container {
    if floating { Container::floating_card(Surface::Panel) } else { Container::new(ctx, Surface::Panel) }
}

/// The frame of a panel. What is in it is placed by the panel system, so it has no margins.
pub fn panel_host_frame(ctx: &Context, floating: bool) -> Frame {
    panel_host_container(ctx, floating).frame(ctx, Tokens::get().toolbar, Side::Left).inner_margin(0).outer_margin(0)
}

/// The largest part of `bounds` that no rounded corner of `frame` cuts.
fn safe_inside(bounds: Rect, frame: &Frame) -> Rect {
    let corners = frame.corner_radius;
    let radius = f32::from([corners.nw, corners.ne, corners.sw, corners.se].into_iter().max().unwrap_or(0));
    let line = frame.stroke.width;
    let cut = line + (radius - line).max(0.0) * (1.0 - FRAC_1_SQRT_2);
    bounds.shrink(cut.min(bounds.size().min_elem().max(0.0) / 2.0))
}

/// Draws a panel in `bounds`. `body` gets where it can paint without going over the corners. With
/// `palette` the panel has its own colors.
pub fn panel_host_surface<R>(
    ui: &mut Ui,
    id: Id,
    bounds: Rect,
    floating: bool,
    fill: Color32,
    palette: Option<&Tokens>,
    body: impl FnOnce(&mut Ui, Rect) -> R,
) -> R {
    let _own_colors = palette.map(|tokens| torno_theme::scoped_panel_tokens(*tokens));
    let container = panel_host_container(ui.ctx(), floating);
    let frame = panel_host_frame(ui.ctx(), floating).fill(fill);
    let clip = ui.clip_rect().intersect(bounds);
    let draw = |ui: &mut Ui| {
        let mut panel = ui.new_child(UiBuilder::new().id_salt(id).max_rect(bounds));
        panel.set_clip_rect(clip);
        container.paint_background(panel.painter(), frame, bounds - frame.total_margin());
        if let Some(tokens) = palette {
            use_inks(&mut panel, tokens);
        }
        let result = body(&mut panel, safe_inside(bounds, &frame).intersect(clip));
        // Over the content, which may reach the edge.
        Container::paint_inset_clipped(panel.painter(), bounds, frame, clip);
        result
    };
    if !floating {
        return draw(ui);
    }
    let area = id.with("area");
    Container::bring_to_front(ui.ctx(), LayerId::new(Order::Background, area));
    let shown = still(container.area(area), bounds).show(ui.ctx(), |ui| {
        ui.set_min_size(bounds.size());
        draw(ui)
    });
    shown.inner
}

/// An area at `bounds` that does not move or fade.
fn still(area: Area, bounds: Rect) -> Area {
    area.fixed_pos(bounds.min).movable(false).fade_in(false)
}

/// The text of egui's own widgets in the colors of `tokens`.
fn use_inks(ui: &mut Ui, tokens: &Tokens) {
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(tokens.text);
    visuals.weak_text_color = Some(tokens.form_dim);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke.color = tokens.text;
    for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        widget.fg_stroke.color = tokens.form_ink;
    }
}

/// A menu of the panel system in `bounds`. The rest of the window can still be used.
pub fn panel_host_popup<R>(ui: &mut Ui, id: Id, bounds: Rect, body: impl FnOnce(&mut Ui) -> R) -> R {
    let clip = ui.clip_rect().intersect(bounds);
    let frame = Container::menu_frame();
    let area = Container::new(ui.ctx(), Surface::Popup).area(id).order(Order::Foreground);
    let shown = still(area, bounds).show(ui.ctx(), |ui| {
        ui.set_clip_rect(clip);
        ui.set_min_size(bounds.size());
        Container::paint_frame(ui.painter(), frame, bounds - frame.total_margin());
        let inside = bounds.shrink(Tokens::get().space_6);
        let mut menu = ui.new_child(UiBuilder::new().id_salt("content").max_rect(inside).accessibility_role(Role::Menu));
        menu.set_clip_rect(inside.intersect(clip));
        body(&mut menu)
    });
    shown.inner
}

/// The dots that tell a header can be dragged.
pub fn panel_grip(ui: &mut Ui) -> egui::Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.space_10, t.space_16 + t.space_2), Sense::hover());
    let gap = rect.width() / 2.0;
    for (row, column) in [(-1.0, -0.5), (-1.0, 0.5), (0.0, -0.5), (0.0, 0.5), (1.0, -0.5), (1.0, 0.5)] {
        ui.painter().circle_filled(rect.center() + gap * vec2(column, row), 1.1, t.text_dim);
    }
    response
}
