//! Where a docked dialog stands, and dragging it from there by its title.
//!
//! What is remembered is how far each dialog was taken from its corner, so it keeps its place
//! when the window or the panels beside it change size.
use egui::{Context, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2, pos2};

/// The least and the most width of a docked command dialog.
pub const DIALOG_MIN_W: f32 = 260.0;
pub const DIALOG_MAX_W: f32 = 380.0;

/// How much of a dialog's top has to stay in the view, to take hold of it again.
const GRIP: f32 = 40.0;

/// The edge of the view a dialog stands at. A dialog opened in a sketch goes to the left, since
/// the palette of the sketch is at the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

impl Side {
    /// The key all the command dialogs of this side share their place under.
    pub fn dialog_offset_key(self) -> &'static str {
        if self == Side::Left { "torno_command_dialog_left" } else { "torno_command_dialog_right" }
    }

    /// Where that edge of `viewport` is.
    pub fn anchor_x(self, viewport: Rect) -> f32 {
        if self == Side::Left { viewport.left() } else { viewport.right() }
    }
}

fn offset_id(key: &str) -> Id {
    Id::unique(("torno_dock_offset", key))
}

fn drag_id() -> Id {
    Id::unique("torno_dock_drag")
}

fn grab_id() -> Id {
    Id::unique("torno_dock_grab")
}

/// How far the dialog of this key was taken from its corner.
pub fn dock_offset(ctx: &Context, key: &str) -> Vec2 {
    ctx.data(|data| data.get_temp(offset_id(key))).unwrap_or_default()
}

/// Whether a dialog is being dragged, even while the pointer is ahead of it.
pub fn dock_dragging(ctx: &Context) -> bool {
    // The view can be drawn before the dialog: what counts then is the frame before.
    let since = ctx.cumulative_frame_nr().saturating_sub(1);
    let dragged = ctx.data(|data| data.get_temp::<u64>(drag_id())).is_some_and(|frame| frame >= since);
    dragged && ctx.input(|input| input.pointer.any_down())
}

/// The corner at `docked` moved by `offset`, as far as the view `vp` lets its title in sight.
pub fn offset_anchor(docked: Pos2, offset: Vec2, vp: Rect, side: Side) -> Pos2 {
    let to = docked + offset;
    let (left, right) = if side == Side::Left { (0.0, DIALOG_MIN_W) } else { (DIALOG_MIN_W, 0.0) };
    pos2(within(to.x, vp.left() + left, vp.right() - right).unwrap_or(docked.x), within(to.y, vp.top(), vp.bottom() - GRIP).unwrap_or(docked.y))
}

/// `value` between two limits, or nothing when there is no room between them.
fn within(value: f32, least: f32, most: f32) -> Option<f32> {
    (least <= most).then(|| value.clamp(least, most))
}

/// Lets the title at `band` drag the dialog of `key`. `moved` is how far it was taken and
/// `applied` how much of that the view allowed. The buttons of the title go after this, on top.
pub fn drag_dock(ui: &Ui, band: Rect, key: &str, moved: Vec2, applied: Vec2) {
    drag_dock_named(ui, "dialog:title", band, key, moved, applied);
}

/// [`drag_dock`] for a panel that is open beside a dialog, with a `handle` of its own.
pub fn drag_dock_named(ui: &Ui, handle: &str, band: Rect, key: &str, moved: Vec2, applied: Vec2) {
    torno_ui_registry::publish_handle(handle, band.center());
    let ctx = ui.ctx();
    let title = ui.interact(band, ui.scope_id().with("torno_dock_title"), Sense::drag());
    let (pressed, now) = ui.input(|input| (input.pointer.press_origin(), input.pointer.latest_pos()));
    // The distance is taken from the press, not from when egui knew it for a drag: the first
    // points count too, and so does the frame it ends in.
    if let Some(pressed) = pressed.filter(|_| title.drag_started()) {
        ctx.data_mut(|data| data.insert_temp(grab_id(), pressed - applied));
    }
    let offset = if title.dragged() || title.drag_stopped() {
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        let grab = ctx.data(|data| data.get_temp::<Pos2>(grab_id()));
        Some(grab.zip(now).map_or(applied + title.drag_delta(), |(grab, now)| now - grab))
    } else if title.hovered() {
        ctx.set_cursor_icon(CursorIcon::Grab);
        None
    } else {
        // What the view did not allow is forgotten, so a later drag starts from what is seen.
        (moved != applied).then_some(applied)
    };
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        if title.dragged() {
            data.insert_temp(drag_id(), frame);
        }
        if let Some(offset) = offset {
            data.insert_temp(offset_id(key), offset);
        }
    });
}
