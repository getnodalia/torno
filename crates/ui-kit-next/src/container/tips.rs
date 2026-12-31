// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tooltips with the blurred backing. The tip is also what assistive technology reads for the
//! widget.

use egui::{Context, Frame, Id, InnerResponse, Rect, RectAlign, Response, Tooltip, Ui, WidgetText};
use torno_ui_registry::publish_target;

use super::{Container, Surface};

/// The gap between a tooltip and what it stands beside.
const BESIDE_GAP: f32 = 6.0;

/// Makes `text` the description of the widget, and its name when it has none. A label, named by
/// its text, only gains the description.
fn describe(response: &Response, text: &str) {
    if text.is_empty() {
        return;
    }
    response.ctx.accesskit_node_builder(response.id, |node| {
        if node.label().is_none() && node.value().is_none() && node.labelled_by().is_empty() {
            node.set_label(text.to_owned());
        }
        node.set_description(text.to_owned());
    });
}

fn say(ui: &mut Ui, text: WidgetText) {
    ui.set_max_width(nodalia_theme::size::TOOLTIP_MAX);
    ui.label(text);
}

/// The one way the kit and its hosts add tooltips.
pub trait BackingTooltipExt: Sized {
    fn backing_on_hover_ui(self, body: impl FnOnce(&mut Ui)) -> Self;
    fn backing_on_hover_text(self, text: impl Into<WidgetText>) -> Self;
    fn backing_on_disabled_hover_text(self, text: impl Into<WidgetText>) -> Self;
    /// The tip left of `beside`, or on another side when there is no room.
    fn backing_on_hover_text_beside(self, beside: Rect, text: impl Into<WidgetText>) -> Self;
    fn backing_on_hover_status(self, tip: &crate::StatusTip) -> Self;

    /// The tip whether the widget is enabled or not.
    #[doc(hidden)]
    fn on_backed_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        self.backing_on_hover_text(text.clone()).backing_on_disabled_hover_text(text)
    }
}

impl BackingTooltipExt for Response {
    fn backing_on_hover_ui(self, body: impl FnOnce(&mut Ui)) -> Self {
        Container::show_tooltip(self.id, Tooltip::for_enabled(&self), body);
        self
    }

    fn backing_on_hover_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        if self.enabled() {
            describe(&self, text.text());
        }
        Container::show_tooltip(self.id, Tooltip::for_enabled(&self), |ui| say(ui, text));
        self
    }

    fn backing_on_disabled_hover_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        if !self.enabled() {
            describe(&self, text.text());
        }
        Container::show_tooltip(self.id, Tooltip::for_disabled(&self), |ui| say(ui, text));
        self
    }

    fn backing_on_hover_text_beside(self, beside: Rect, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        describe(&self, text.text());
        let mut tip = Tooltip::for_enabled(&self).gap(BESIDE_GAP);
        if beside.is_finite() {
            const OTHERS: &[RectAlign] = &[RectAlign::RIGHT, RectAlign::TOP, RectAlign::BOTTOM];
            tip.popup = tip.popup.anchor(beside).align(RectAlign::LEFT).align_alternatives(OTHERS);
        }
        Container::show_tooltip(self.id, tip, |ui| say(ui, text));
        self
    }

    fn backing_on_hover_status(self, tip: &crate::StatusTip) -> Self {
        describe(&self, &tip.plain());
        let host = if self.enabled() { Tooltip::for_enabled(&self) } else { Tooltip::for_disabled(&self) };
        Container::show_tooltip(self.id, host, |ui| tip.show(ui));
        self
    }
}

impl Container {
    /// Shows `tip` with the blurred backing. `_parent` names the widget it belongs to, which
    /// the tip itself already knows.
    pub fn show_tooltip<R>(_parent: Id, mut tip: Tooltip<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        if !crate::blur::enabled() {
            return tip.show(body);
        }
        tip.popup = tip.popup.frame(Frame::NONE);
        tip.show(|ui| {
            let frame = Frame::popup(ui.style());
            Container::show_backing(ui, frame, body).inner
        })
    }

    /// The tip of `response`, beside it.
    pub fn tooltip(response: &Response, text: &str) {
        if text.is_empty() {
            return;
        }
        describe(response, text);
        Self::tooltip_ui(response, |ui| say(ui, text.into()));
    }

    /// A tip with content of its own, to the right of the widget and level with its top.
    pub fn tooltip_ui(response: &Response, add: impl FnOnce(&mut Ui)) {
        const OTHERS: &[RectAlign] = &[RectAlign::LEFT_START, RectAlign::BOTTOM_START, RectAlign::TOP_START];
        let mut tip = if response.enabled() { Tooltip::for_enabled(response) } else { Tooltip::for_disabled(response) };
        tip.popup = tip.popup.align(RectAlign::RIGHT_START).align_alternatives(OTHERS).gap(BESIDE_GAP);
        // A widget that takes most of the window, like the model view, has no side to hang from.
        let window = response.ctx.content_rect().size();
        if response.rect.width() > window.x / 2.0 && response.rect.height() > window.y / 2.0 {
            tip = tip.at_pointer();
        }
        if let Some(shown) = Self::show_tooltip(response.id, tip, add) {
            publish_target("kit:tooltip", shown.response.rect);
        }
    }

    /// The frame of this container's tooltips.
    pub fn tooltip_frame(self, ctx: &Context) -> Frame {
        let frame = Frame::popup(&ctx.global_style());
        match self.surface {
            Surface::Popup => frame,
            _ => frame.corner_radius(torno_theme::Tokens::get().radius_md),
        }
    }
}
