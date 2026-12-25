// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modals: everything else is blocked and dimmed while one is up.

use egui::containers::AreaState;
use egui::epaint::Shape;
use egui::{Color32, Context, Frame, Id, Modal, ModalResponse, Ui};
use torno_theme::Tokens;

use super::Container;

#[must_use]
pub struct ModalHost {
    id: Id,
    backdrop: Color32,
    frame: Frame,
}

impl Container {
    /// A modal dialog of its own, shown in the middle of the window.
    pub fn modal(self, id: Id) -> ModalHost {
        let t = Tokens::get();
        let frame = Container::menu_frame().inner_margin(t.space_12);
        ModalHost { id, backdrop: t.overlay, frame }
    }
}

impl ModalHost {
    pub fn backdrop_color(mut self, color: Color32) -> Self {
        self.backdrop = color;
        self
    }

    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = frame;
        self
    }

    pub fn show<T>(self, ctx: &Context, content: impl FnOnce(&mut Ui) -> T) -> ModalResponse<T> {
        let Self { id, backdrop, frame } = self;
        super::ledger::modal_opened(ctx);
        let area = Modal::default_area(id).fade_in(false);
        let blur = crate::blur::enabled();
        // Under the dimming, the window behind is blurred; not on the invisible sizing pass.
        if blur && AreaState::load(ctx, id).is_some() {
            let painter = ctx.layer_painter(area.layer());
            let shape = crate::blur::decorate(&painter, Frame::new().fill(backdrop), ctx.content_rect(), Shape::Noop);
            painter.add(shape);
        }
        let outer = if blur { Frame::NONE } else { frame };
        Modal::new(id)
            .area(area)
            .backdrop_color(backdrop)
            .frame(outer)
            .show(ctx, |ui| if blur { Container::show_backing(ui, frame, content).inner } else { content(ui) })
    }
}
