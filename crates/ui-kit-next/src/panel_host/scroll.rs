// SPDX-License-Identifier: MIT OR Apache-2.0
//! Accessible resize sashes and custom scrollbars for the universal panel host.

use egui::accesskit::{Orientation, Role as AccessRole};
use egui::{CursorIcon, EventFilter, Id, Key, Modifiers, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, pos2};
use torno_theme::Tokens;

use crate::BackingTooltipExt as _;

/// Renders an interactive resize sash with AccessKit splitter metadata and hover/focus highlight.
pub fn panel_host_sash(ui: &mut Ui, id: Id, bounds: Rect, name: &str, horizontal: bool, extent: f32) -> Response {
    let t = Tokens::get();
    let response = ui.interact(bounds, id, Sense::click_and_drag());
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: bounds.height() >= bounds.width(),
                    vertical_arrows: bounds.width() >= bounds.height(),
                    ..Default::default()
                },
            );
        });
    }

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Unknown, enabled, name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(AccessRole::Splitter);
        node.set_orientation(if horizontal { Orientation::Horizontal } else { Orientation::Vertical });
        node.set_numeric_value(f64::from(extent));
    });

    if response.hovered() || response.dragged() || response.has_focus() {
        let visible = bounds.intersect(ui.clip_rect());
        ui.painter().rect_filled(visible, t.radius_sm, t.form_primary);
    }

    let cursor = if horizontal { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal };
    response.on_hover_cursor(cursor).backing_on_hover_text(name)
}

/// Renders a pointer- and keyboard-accessible panel host scrollbar, returning any new scroll offset.
#[allow(clippy::too_many_arguments, reason = "matches the public panel_host_scrollbar contract")]
pub fn panel_host_scrollbar(
    ui: &mut Ui,
    id: Id,
    bounds: Rect,
    horizontal: bool,
    visible: f32,
    total: f32,
    offset: f32,
    name: &str,
) -> (Response, Option<f32>) {
    let t = Tokens::get();
    let response = ui.interact(bounds, id, Sense::click_and_drag());
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: horizontal, vertical_arrows: !horizontal, ..Default::default() });
        });
    }

    let most = (total - visible).max(0.0);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::SpinButton, enabled, name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(AccessRole::ScrollBar);
        node.set_orientation(if horizontal { Orientation::Horizontal } else { Orientation::Vertical });
        node.set_numeric_value(f64::from(offset));
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(f64::from(most));
    });

    let (start, length) = if horizontal { (bounds.left(), bounds.width()) } else { (bounds.top(), bounds.height()) };
    if length <= 0.0 || most <= 0.0 {
        return (response.backing_on_hover_text(name), None);
    }

    let bar = (length * visible / total).max(t.control_height).min(length);
    let travel = length - bar;
    let from = start + travel * offset.clamp(0.0, most) / most;

    let thumb = if horizontal {
        Rect::from_min_max(pos2(from, bounds.top()), pos2(from + bar, bounds.bottom()))
    } else {
        Rect::from_min_max(pos2(bounds.left(), from), pos2(bounds.right(), from + bar))
    };

    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(bounds));
    painter.rect_filled(bounds, t.radius_sm, t.panel_header);
    let thumb_fill = if response.dragged() || response.hovered() { t.form_primary } else { t.form_dim };
    painter.rect_filled(thumb, t.radius_sm, thumb_fill);

    let mut next = None;
    let held_key = id.with("held_at");
    let pointer_coord = ui.input(|i| i.pointer.interact_pos()).map(|p| if horizontal { p.x } else { p.y });

    if response.drag_started()
        && let Some(ptr) = pointer_coord
    {
        ui.data_mut(|d| d.insert_temp(held_key, (ptr - from).clamp(0.0, bar)));
    }
    if (response.dragged() || response.clicked())
        && let Some(ptr) = pointer_coord
        && travel > 0.0
    {
        let held = ui.data(|d| d.get_temp::<f32>(held_key)).unwrap_or(bar / 2.0);
        next = Some(((ptr - start - held) / travel).clamp(0.0, 1.0) * most);
    }
    if response.drag_stopped() {
        ui.data_mut(|d| d.remove::<f32>(held_key));
    }

    if response.has_focus() {
        painter.rect_stroke(bounds.shrink(t.space_2), t.radius_sm, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
        let (back, forward) = if horizontal { (Key::ArrowLeft, Key::ArrowRight) } else { (Key::ArrowUp, Key::ArrowDown) };
        let delta = ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, back) {
                -t.control_height
            } else if i.consume_key(Modifiers::NONE, forward) {
                t.control_height
            } else {
                0.0
            }
        });
        if delta != 0.0 {
            next = Some((offset + delta).clamp(0.0, most));
        }
    }

    (response.backing_on_hover_text(name), next)
}
