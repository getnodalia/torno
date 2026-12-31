// SPDX-License-Identifier: MIT OR Apache-2.0
//! Flyouts: a submenu the host opens beside a row of its own menu.

use egui::{Context, Id, InnerResponse, Order, Pos2, Rect, Response, Ui, Vec2, pos2, vec2};

use super::{LIST_W, Menu, rows};
use crate::container::{Container, Surface};
use crate::dimension;

/// How long the pointer is away before a flyout closes, in seconds.
pub const SUBMENU_CLOSE_DELAY: f64 = 0.3;

/// `value` within `[low, high]`; `low` when that is no range.
fn within(value: f32, low: f32, high: f32) -> f32 {
    let value = if value.is_nan() { low } else { value };
    value.min(high).max(low)
}

impl Menu {
    /// Whether the pointer came onto `row`: a menu appearing under a still pointer must not
    /// open.
    pub fn flyout_hover(row: &Response) -> bool {
        row.hovered() && row.ctx.input(|i| i.pointer.delta() != Vec2::ZERO)
    }

    /// Call while the pointer is away from a flyout and its row; true when it should close.
    /// Set `leave` to `None` when the pointer comes back.
    pub fn flyout_leaving(ctx: &Context, leave: &mut Option<f64>) -> bool {
        let now = ctx.input(|i| i.time);
        let since = *leave.get_or_insert(now);
        let left = SUBMENU_CLOSE_DELAY - (now - since);
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.min(SUBMENU_CLOSE_DELAY)));
            return false;
        }
        true
    }

    /// Where a flyout of `size` goes: beside `row`, on the right unless `leftward`, on the other
    /// side when there is no room, inside `screen`, its first row level with `row`.
    pub fn flyout_at(screen: Rect, row: Rect, size: Vec2, leftward: bool) -> Pos2 {
        let margin = Menu::frame().total_margin();
        let size = vec2(dimension(size.x), dimension(size.y));
        let right = row.right() + margin.right;
        let left = row.left() - margin.left - size.x;
        let x = if leftward {
            if left < screen.left() && right + size.x <= screen.right() { right } else { left }
        } else if right + size.x > screen.right() && left >= screen.left() {
            left
        } else {
            right
        };
        let y = row.top() - margin.top;
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        pos2(finite(within(x, screen.left(), screen.right() - size.x)), finite(within(y, screen.top(), screen.bottom() - size.y)))
    }

    /// Shows a flyout beside `row`; `height` is that of its rows.
    pub fn submenu<R>(ctx: &Context, id: Id, row: Rect, height: f32, leftward: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let frame = Menu::frame();
        let size = vec2(LIST_W, dimension(height)) + frame.total_margin().sum();
        let at = Self::flyout_at(ctx.content_rect(), row, size, leftward);
        let shown = Container::new(ctx, Surface::Popup).area(id).order(Order::Foreground).fixed_pos(at).constrain(true);
        // Measured whole: without this a first pass is only as tall as egui's default area.
        let shown = shown.default_size(size).show(ctx, |ui| {
            Container::show_backing(ui, frame, |ui| {
                ui.set_width(LIST_W);
                rows(ui, add)
            })
            .inner
        });
        InnerResponse::new(shown.inner, shown.response)
    }
}
