// SPDX-License-Identifier: MIT OR Apache-2.0
//! Docking of command dialogs: at the right or left edge of the view, dragged by their title
//! band.

use egui::{Context, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2, pos2};
use torno_ui_registry::publish_handle;

pub const DIALOG_MIN_W: f32 = 260.0;
pub const DIALOG_MAX_W: f32 = 380.0;

/// The height of a dialog's title band that always stays reachable.
const REACHABLE_HEIGHT: f32 = 40.0;

/// The edge of the view a dialog is docked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

impl Side {
    /// The key the drag offset of this side is remembered under.
    pub fn dialog_offset_key(self) -> &'static str {
        match self {
            Side::Right => "torno_command_dialog_right",
            Side::Left => "torno_command_dialog_left",
        }
    }

    /// The x of this side of `viewport`.
    pub fn anchor_x(self, viewport: Rect) -> f32 {
        match self {
            Side::Right => viewport.right(),
            Side::Left => viewport.left(),
        }
    }
}

fn offset_id(key: &str) -> Id {
    Id::unique("torno-kit/dock").with(key)
}

fn dragged_id() -> Id {
    Id::unique("torno-kit/dock-dragged")
}

/// The remembered drag offset of `key`, zero by default.
pub fn dock_offset(ctx: &Context, key: &str) -> Vec2 {
    let offset = ctx.data_mut(|d| d.get_persisted::<Vec2>(offset_id(key))).unwrap_or(Vec2::ZERO);
    if offset.x.is_finite() && offset.y.is_finite() { offset } else { Vec2::ZERO }
}

/// Whether a dock was dragged this pass or the one before and the pointer is still down.
pub fn dock_dragging(ctx: &Context) -> bool {
    let last: Option<u64> = ctx.data(|d| d.get_temp(dragged_id()));
    let now = ctx.cumulative_pass_nr();
    last.is_some_and(|last| now.saturating_sub(last) <= 1) && ctx.input(|i| i.pointer.any_down())
}

/// `want` within `[low, high]`, or `docked` when that is no range.
fn reach(want: f32, low: f32, high: f32, docked: f32) -> f32 {
    if low.is_finite() && high.is_finite() && low <= high && !want.is_nan() { want.clamp(low, high) } else { docked }
}

/// The docked point moved by `offset`, kept where the dialog can still be reached.
pub fn offset_anchor(docked: Pos2, offset: Vec2, vp: Rect, side: Side) -> Pos2 {
    let (low, high) = match side {
        Side::Right => (vp.left() + DIALOG_MIN_W, vp.right()),
        Side::Left => (vp.left(), vp.right() - DIALOG_MIN_W),
    };
    pos2(reach(docked.x + offset.x, low, high, docked.x), reach(docked.y + offset.y, vp.top(), vp.bottom() - REACHABLE_HEIGHT, docked.y))
}

/// Makes `band` drag the dialog of `key`. `moved` is what [`dock_offset`] gave and `applied` what
/// of it was used.
pub fn drag_dock(ui: &Ui, band: Rect, key: &str, moved: Vec2, applied: Vec2) {
    drag_dock_named(ui, "dialog:title", band, key, moved, applied);
}

/// [`drag_dock`] publishing `handle`.
pub fn drag_dock_named(ui: &Ui, handle: &str, band: Rect, key: &str, moved: Vec2, applied: Vec2) {
    if !band.is_finite() {
        return;
    }
    let response = ui.interact(band, ui.scope_id().with(("dock", key)), Sense::drag());
    publish_handle(handle, band.center());
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let ctx = ui.ctx();
    let start = response.id.with("start");
    let (origin, at) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
    let finite = |v: Vec2| if v.x.is_finite() && v.y.is_finite() { v } else { Vec2::ZERO };
    if response.drag_started()
        && let Some(origin) = origin
    {
        // From what was applied: movement the limits refused before is forgotten.
        ctx.data_mut(|d| d.insert_temp(start, (origin, finite(applied))));
    }
    if response.dragged() {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(dragged_id(), pass));
        if let (Some((origin, base)), Some(at)) = (ctx.data(|d| d.get_temp::<(Pos2, Vec2)>(start)), at) {
            let offset = finite(base + (at - origin));
            if offset != moved {
                ctx.data_mut(|d| d.insert_persisted(offset_id(key), offset));
                ctx.request_repaint();
            }
        }
    }
    if response.drag_stopped() {
        ctx.data_mut(|d| {
            d.insert_persisted(offset_id(key), finite(applied));
            d.remove::<(Pos2, Vec2)>(start);
        });
    }
}
