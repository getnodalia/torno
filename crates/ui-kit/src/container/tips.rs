//! Tooltips.
use super::{Container, Ground, Surface};
use crate::frame::Side;
use egui::accesskit::Role;
use egui::{Context, Frame, Id, InnerResponse, LayerId, Margin, Order, Rect, RectAlign, Response, Tooltip, Ui, WidgetText};
use torno_theme::Tokens;

/// egui's tooltips, with blur behind them.
pub trait BackingTooltipExt: Sized {
    fn backing_on_hover_ui(self, body: impl FnOnce(&mut Ui)) -> Self;
    fn backing_on_hover_text(self, text: impl Into<WidgetText>) -> Self;
    /// `text` while the widget cannot be used.
    fn backing_on_disabled_hover_text(self, text: impl Into<WidgetText>) -> Self;
    /// `text` at the side of `beside`: the list of a row, whose other rows have to stay in sight.
    fn backing_on_hover_text_beside(self, beside: Rect, text: impl Into<WidgetText>) -> Self;
    fn backing_on_hover_status(self, tip: &crate::StatusTip) -> Self;
}

impl BackingTooltipExt for Response {
    fn backing_on_hover_ui(self, body: impl FnOnce(&mut Ui)) -> Self {
        Container::show_tooltip(self.id, Tooltip::for_enabled(&self), body);
        self
    }

    fn backing_on_hover_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        describe(&self, text.text());
        self.backing_on_hover_ui(|ui| wrapped(ui, text))
    }

    fn backing_on_disabled_hover_text(self, text: impl Into<WidgetText>) -> Self {
        Container::show_tooltip(self.id, Tooltip::for_disabled(&self), |ui| wrapped(ui, text.into()));
        self
    }

    fn backing_on_hover_text_beside(self, beside: Rect, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        describe(&self, text.text());
        let mut tip = Tooltip::for_enabled(&self).gap(6.0);
        let others = &[RectAlign::LEFT_START, RectAlign::RIGHT_END, RectAlign::RIGHT_START];
        tip.popup = tip.popup.anchor(beside).align(RectAlign::LEFT_END).align_alternatives(others);
        Container::show_tooltip(self.id, tip, |ui| wrapped(ui, text));
        self
    }

    fn backing_on_hover_status(self, tip: &crate::StatusTip) -> Self {
        // Its plain text is only worth making for a screen reader.
        if self.ctx.has_accesskit_node(self.id) {
            describe(&self, &tip.plain());
        }
        self.backing_on_hover_ui(|ui| tip.show(ui))
    }
}

fn wrapped(ui: &mut Ui, text: WidgetText) {
    ui.set_max_width(ui.spacing().tooltip_width);
    ui.label(text);
}

/// Gives a screen reader what a tooltip says, as egui does with its own: it describes the widget,
/// and names it when nothing else does.
fn describe(response: &Response, text: &str) {
    if !response.ctx.has_accesskit_node(response.id) {
        return;
    }
    response.ctx.accesskit_node_builder(response.id, |node| {
        if node.description().is_none() {
            node.set_description(text);
        }
        // A label's name is what it says.
        let named = node.role() == Role::Label || !node.labelled_by().is_empty() || node.label().is_some_and(|name| !name.is_empty());
        if !named {
            node.set_label(text);
        }
    });
}

impl Container {
    /// `body` in `tip`, for the widget `parent`.
    pub fn show_tooltip<R>(parent: Id, tip: Tooltip<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        if !tip.popup.is_open() {
            return tip.show(body);
        }
        let ctx = tip.popup.ctx();
        let ground = Ground::on_layer(ctx, LayerId::new(Order::Tooltip, Tooltip::next_tooltip_id(ctx, parent)));
        tip.show(|ui| ground.under(ui, body))
    }

    /// `text` at the pointer.
    pub fn tooltip(response: &Response, text: &str) {
        let tip = Tooltip::for_enabled(response).at_pointer();
        Self::framed_tip(response, tip, |ui| {
            ui.label(text);
        });
    }

    /// What `add` draws, beside `response` so as not to cover what is under it.
    pub fn tooltip_ui(response: &Response, add: impl FnOnce(&mut Ui)) {
        let mut tip = Tooltip::for_enabled(response);
        tip.popup = tip.popup.align(RectAlign::RIGHT_START);
        Self::framed_tip(response, tip, add);
    }

    fn framed_tip(response: &Response, mut tip: Tooltip<'_>, add: impl FnOnce(&mut Ui)) {
        let ctx = &response.ctx;
        tip.popup = tip.popup.frame(Self::new(ctx, Surface::Toast).tooltip_frame(ctx));
        Self::show_tooltip(response.id, tip, |ui| {
            add(ui);
            torno_ui_registry::publish_rect("kit:tooltip", ui.min_rect());
        });
    }

    pub fn tooltip_frame(self, ctx: &Context) -> Frame {
        let t = Tokens::get();
        let frame = self.frame(ctx, t.dialog_body, Side::Right).stroke(t.primary_border(t.dialog_border));
        frame.inner_margin(Margin::symmetric(t.space_8 as i8, t.space_4 as i8))
    }
}
