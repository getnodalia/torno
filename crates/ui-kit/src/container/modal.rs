//! Dialogs that have to be answered.
use super::{Container, Ground, ledger};
use egui::{Color32, Context, Frame, Id, LayerId, Modal, ModalResponse, Order, Ui};

/// A dialog that takes all the input from [`Self::show`] on, also in the pass it opens.
#[must_use]
pub struct ModalHost {
    id: Id,
    modal: Modal,
}

impl Container {
    pub fn modal(self, id: Id) -> ModalHost {
        ModalHost { id, modal: Modal::new(id).area(Modal::default_area(id).fade_in(false)) }
    }
}

impl ModalHost {
    /// What the rest of the window is dimmed with.
    pub fn backdrop_color(self, color: Color32) -> Self {
        Self { modal: self.modal.backdrop_color(color), ..self }
    }

    pub fn frame(self, frame: Frame) -> Self {
        Self { modal: self.modal.frame(frame), ..self }
    }

    pub fn show<T>(self, ctx: &Context, content: impl FnOnce(&mut Ui) -> T) -> ModalResponse<T> {
        ledger::modal_opens(ctx);
        let layer = LayerId::new(Order::Foreground, self.id);
        let ground = Ground::on_layer(ctx, layer);
        if !ground.is_kept() {
            return self.modal.show(ctx, content);
        }
        // The window is blurred before it is dimmed, and what the dialog covers after.
        let dimmed = Frame::NONE.fill(self.modal.backdrop_color);
        ground.fill(&ctx.layer_painter(layer), dimmed, ctx.content_rect());
        let frame = self.modal.frame.unwrap_or_else(|| Frame::popup(&ctx.global_style()));
        self.modal.frame(Frame::NONE).show(ctx, |ui| Container::show_backing(ui, frame, content).inner)
    }
}
