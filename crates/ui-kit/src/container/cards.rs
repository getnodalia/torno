//! Small cards over the model.
use super::{Container, Surface};
use crate::frame::Side;
use egui::{Align2, Context, Id, InnerResponse, Order, Pos2, Rect, Ui};
use torno_theme::Tokens;

impl Container {
    /// Controls of the view, with the corner `pivot` at `anchor`.
    pub fn navigation_card<R>(ctx: &Context, id: Id, anchor: Pos2, pivot: Align2, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let area = Self::new(ctx, Surface::Navigation).area(id).movable(false);
        area.pivot(pivot).fixed_pos(anchor).order(Order::Middle).show(ctx, |ui| navigation(ui, ctx.content_rect(), add).inner)
    }

    /// The same card as a part of `ui`.
    pub fn navigation_contents<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        navigation(ui, ui.max_rect(), add)
    }

    /// What is left of `bounds` under a navigation card of one row at its top.
    pub fn below_navigation_row(bounds: Rect) -> Rect {
        let t = Tokens::get();
        let card = t.control_height + 2.0 * t.space_8;
        bounds.with_min_y((bounds.top() + card).min(bounds.bottom()))
    }

    /// What can be done with the selection, over `anchor` and kept in `bounds`.
    pub fn selection_card<R>(ctx: &Context, id: Id, anchor: Pos2, bounds: Rect, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let t = Tokens::get();
        let host = Self::new(ctx, Surface::Navigation);
        let frame = host.frame(ctx, t.dialog_body, Side::Left).corner_radius(t.space_24).shadow(t.shell_shadow()).inner_margin(t.space_3);
        let area = host.area(id).movable(false).pivot(Align2::CENTER_BOTTOM).fixed_pos(anchor).constrain_to(bounds);
        area.order(Order::Middle).show(ctx, |ui| host.show_frame(ui, frame, bounds, |ui| crate::scope(ui, add)).inner)
    }
}

fn navigation<R>(ui: &mut Ui, bounds: Rect, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let host = Container::new(ui.ctx(), Surface::Navigation);
    let frame = host.frame(ui.ctx(), t.overlay, Side::Left).inner_margin(t.space_4);
    host.show_frame(ui, frame, bounds, |ui| crate::scope(ui, add))
}
