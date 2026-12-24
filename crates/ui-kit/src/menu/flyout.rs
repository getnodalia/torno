//! When a flyout opens and closes, and where it goes.
use super::Menu;
use egui::{Context, Id, Pos2, Rect, Response, Ui, Vec2, pos2};
use std::time::Duration;

/// How long, in seconds, the pointer may rest on another row before the open flyout closes. The
/// straight way to a flyout often crosses the next row.
pub const SUBMENU_CLOSE_DELAY: f64 = 0.3;

/// The one flyout a menu has open, kept between frames.
#[derive(Clone, Copy, Default)]
struct Open {
    flyout: Option<Id>,
    /// Since when the pointer has been on another row.
    away: Option<f64>,
    /// The pointer has moved since the menu opened. Until then the row that happens to be under
    /// it was not chosen.
    stirred: bool,
    /// The pass this was last kept in.
    pass: u64,
}

fn moved(ctx: &Context) -> bool {
    ctx.input(|input| input.pointer.delta()) != Vec2::ZERO
}

impl Menu {
    /// The pointer moved onto `row`, which should open its flyout. One already lying where the
    /// menu opens, or left there while the keys are used, opens nothing.
    pub fn flyout_hover(row: &Response) -> bool {
        moved(&row.ctx) && row.hovered()
    }

    /// Call it while the pointer is on a row other than the open flyout's, with `leave` the same
    /// variable each frame. True when the flyout has waited [`SUBMENU_CLOSE_DELAY`] and closes.
    pub fn flyout_leaving(ctx: &Context, leave: &mut Option<f64>) -> bool {
        let now = ctx.input(|input| input.time);
        let waited = now - *leave.get_or_insert(now);
        if (0.0..SUBMENU_CLOSE_DELAY).contains(&waited) {
            ctx.request_repaint_after(Duration::from_secs_f64(SUBMENU_CLOSE_DELAY - waited));
            return false;
        }
        *leave = None;
        true
    }

    /// The top left of a flyout for `row`: to its right, with the two first rows level. It goes to
    /// the left when the right has no room, or to follow a flyout that did (`leftward`) so as not
    /// to cover the menus before it, and it stays on the screen.
    pub fn flyout_at(screen: Rect, row: Rect, size: Vec2, leftward: bool) -> Pos2 {
        let edge = Self::frame().total_margin();
        let clear = edge.right + 2.0;
        let (right, left) = (row.right() + clear, row.left() - clear - size.x);
        let right_fits = right + size.x <= screen.right();
        let left_fits = left >= screen.left();
        let x = if right_fits && !(leftward && left_fits) { right } else { left.max(screen.left()) };
        let lowest = screen.bottom() - size.y;
        pos2(x, (row.top() - edge.top).min(lowest).max(screen.top()))
    }
}

/// Whether the flyout of `row`, whose popup is `flyout`, is open in the menu `ui` this frame.
pub(super) fn is_open(ui: &Ui, row: &Response, flyout: Id) -> bool {
    let ctx = ui.ctx();
    let key = ui.scope_id().with("open_flyout");
    let pass = ctx.cumulative_pass_nr();
    let kept = ctx.data(|data| data.get_temp::<Open>(key));
    // A gap in the passes means the menu was closed in between.
    let mut open = kept.filter(|open| open.pass + 1 >= pass).unwrap_or_default();
    open.pass = pass;
    open.stirred |= moved(ctx);
    if open.flyout.is_none() && (row.clicked() || (open.stirred && row.hovered())) {
        open.flyout = Some(flyout);
    }
    if open.flyout == Some(flyout) {
        let on_another_row = ctx.pointer_hover_pos().is_some_and(|at| {
            let on_flyout = ctx.read_response(flyout).is_some_and(|popup| popup.rect.contains(at));
            ui.clip_rect().contains(at) && !row.rect.contains(at) && !on_flyout
        });
        // Only a pointer that came to the other row counts, not one the keys left there.
        let leaving = on_another_row && !row.clicked() && (open.away.is_some() || moved(ctx));
        if !leaving {
            open.away = None;
        } else if Menu::flyout_leaving(ctx, &mut open.away) {
            open.flyout = None;
            // The row pointed at may have been drawn already; it opens its own next frame.
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|data| data.insert_temp(key, open));
    open.flyout == Some(flyout)
}
