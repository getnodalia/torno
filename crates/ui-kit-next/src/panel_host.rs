// SPDX-License-Identifier: MIT OR Apache-2.0
//! Universal workspace panel host surfaces, popups, headers, tabs, drag previews, sashes, and scrollbars.

mod control;
mod preview;
mod scroll;
mod tab;

use std::f32::consts::FRAC_1_SQRT_2;

use egui::{Color32, Context, Frame, Id, LayerId, Order, Rect, Response, Sense, Ui, UiBuilder, vec2};
use torno_theme::Tokens;

pub use control::{
    HostChrome, panel_chrome_shown, panel_collapse_menu_icon, panel_expand_menu_icon, panel_host_control, panel_host_control_label_opacity,
    panel_host_disclosure, panel_host_disclosure_shown, set_panel_chrome_on_hover,
};
pub use preview::{panel_host_drag_title, panel_host_neighbour_preview, panel_host_preview, panel_host_tab_insertion};
pub use scroll::{panel_host_sash, panel_host_scrollbar};
pub use tab::{paint_panel_tab, panel_tab};

use crate::frame::Side;
use crate::{Container, Surface};

/// Returns the [`Container`] surface policy for a docked or floating workspace panel host.
pub fn panel_host_container(ctx: &Context, floating: bool) -> Container {
    if floating { Container::floating_card(Surface::Panel) } else { Container::new(ctx, Surface::Panel) }
}

/// Returns the zero-margin surface frame for a docked or floating workspace panel host.
pub fn panel_host_frame(ctx: &Context, floating: bool) -> Frame {
    panel_host_container(ctx, floating).frame(ctx, Tokens::get().toolbar, Side::Left).inner_margin(0).outer_margin(0)
}

fn safe_inside(bounds: Rect, frame: &Frame) -> Rect {
    let corners = frame.corner_radius;
    let radius = f32::from(corners.nw.max(corners.ne).max(corners.sw).max(corners.se));
    let line = frame.stroke.width.max(0.0);
    let cut = line + (radius - line).max(0.0) * (1.0 - FRAC_1_SQRT_2);
    let clamped = cut.min(bounds.size().min_elem().max(0.0) / 2.0);
    bounds.shrink(clamped)
}

/// Renders a docked or floating workspace panel surface with safe inner clipping and optional scoped tokens.
pub fn panel_host_surface<R>(
    ui: &mut Ui,
    id: Id,
    bounds: Rect,
    floating: bool,
    fill: Color32,
    palette: Option<&Tokens>,
    body: impl FnOnce(&mut Ui, Rect) -> R,
) -> R {
    let _guard = palette.map(|tokens| torno_theme::scoped_panel_tokens(*tokens));
    let container = panel_host_container(ui.ctx(), floating);
    let frame = panel_host_frame(ui.ctx(), floating).fill(fill);
    let clip = ui.clip_rect().intersect(bounds);
    let content_clip = safe_inside(bounds, &frame).intersect(clip);

    let draw = |ui: &mut Ui| {
        let mut panel = ui.new_child(UiBuilder::new().id_salt(id).max_rect(bounds));
        panel.set_clip_rect(clip);
        container.paint_background(panel.painter(), frame, bounds - frame.total_margin());

        if let Some(tokens) = palette {
            let visuals = panel.visuals_mut();
            visuals.override_text_color = Some(tokens.text);
            visuals.weak_text_color = Some(tokens.form_dim);
            visuals.widgets.noninteractive.fg_stroke.color = tokens.text;
            visuals.widgets.inactive.fg_stroke.color = tokens.form_ink;
            visuals.widgets.hovered.fg_stroke.color = tokens.form_ink;
            visuals.widgets.active.fg_stroke.color = tokens.form_ink;
            visuals.widgets.open.fg_stroke.color = tokens.form_ink;
        }

        let out = body(&mut panel, content_clip);
        Container::paint_inset_clipped(panel.painter(), bounds, frame, clip);
        out
    };

    if !floating {
        return draw(ui);
    }

    let area_id = id.with("area");
    Container::bring_to_front(ui.ctx(), LayerId::new(Order::Background, area_id));
    container
        .area(area_id)
        .fixed_pos(bounds.min)
        .movable(false)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.set_min_size(bounds.size());
            draw(ui)
        })
        .inner
}

/// Renders a foreground popup menu host anchored at `bounds`.
pub fn panel_host_popup<R>(ui: &mut Ui, id: Id, bounds: Rect, body: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let clip = ui.clip_rect().intersect(bounds);
    let frame = Container::menu_frame();
    Container::new(ui.ctx(), Surface::Popup)
        .area(id)
        .order(Order::Foreground)
        .fixed_pos(bounds.min)
        .movable(false)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip);
            ui.set_min_size(bounds.size());
            Container::paint_frame(ui.painter(), frame, bounds - frame.total_margin());

            let inside = bounds.shrink(t.space_6);
            let mut menu = ui.new_child(UiBuilder::new().id_salt("content").max_rect(inside).accessibility_role(egui::accesskit::Role::Menu));
            menu.set_clip_rect(inside.intersect(clip));
            body(&mut menu)
        })
        .inner
}

/// Allocates and paints a 6-dot vertical drag grip handle.
pub fn panel_grip(ui: &mut Ui) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.space_10, t.space_16 + t.space_2), Sense::hover());
    let gap = rect.width() / 2.0;
    let painter = ui.painter();
    for row in [-1.0_f32, 0.0, 1.0] {
        for col in [-0.5_f32, 0.5] {
            painter.circle_filled(rect.center() + gap * vec2(col, row), 1.1, t.text_dim);
        }
    }
    response
}
