// SPDX-License-Identifier: MIT OR Apache-2.0
//! Popups of egui with the kit's blurred backing behind them.

use egui::{Frame, InnerResponse, Popup, PopupAnchor, PopupCloseBehavior, Pos2, RectAlign, Response, SetOpenCommand, Ui, Vec2};

use super::Container;

/// An `egui::Popup` whose settings pass straight through.
pub struct BackingPopup<'a>(Popup<'a>, Option<Frame>);

impl<'a> BackingPopup<'a> {
    pub(crate) fn new(popup: Popup<'a>) -> Self {
        Self(popup, None)
    }

    fn with(self, change: impl FnOnce(Popup<'a>) -> Popup<'a>) -> Self {
        Self(change(self.0), self.1)
    }

    pub fn open(self, open: bool) -> Self {
        self.with(|p| p.open(open))
    }

    pub fn open_bool(self, open: &'a mut bool) -> Self {
        self.with(|p| p.open_bool(open))
    }

    pub fn open_memory(self, change: impl Into<Option<SetOpenCommand>>) -> Self {
        self.with(|p| p.open_memory(change))
    }

    pub fn close_behavior(self, when: PopupCloseBehavior) -> Self {
        self.with(|p| p.close_behavior(when))
    }

    pub fn at_position(self, at: Pos2) -> Self {
        self.with(|p| p.at_position(at))
    }

    pub fn at_pointer_fixed(self) -> Self {
        self.with(Popup::at_pointer_fixed)
    }

    pub fn anchor(self, anchor: impl Into<PopupAnchor>) -> Self {
        self.with(|p| p.anchor(anchor))
    }

    pub fn align(self, align: RectAlign) -> Self {
        self.with(|p| p.align(align))
    }

    pub fn align_alternatives(self, others: &'a [RectAlign]) -> Self {
        self.with(|p| p.align_alternatives(others))
    }

    pub fn gap(self, gap: f32) -> Self {
        self.with(|p| p.gap(crate::dimension(gap)))
    }

    pub fn width(self, width: f32) -> Self {
        self.with(|p| p.width(crate::dimension(width)))
    }

    pub fn frame(mut self, frame: Frame) -> Self {
        self.1 = Some(frame);
        self
    }

    pub fn get_id(&self) -> egui::Id {
        self.0.get_id()
    }

    pub fn is_open(&self) -> bool {
        self.0.is_open()
    }

    pub fn get_expected_size(&self) -> Option<Vec2> {
        self.0.get_expected_size()
    }

    pub fn show<R>(self, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        let Self(popup, frame) = self;
        if crate::blur::enabled() {
            // The popup paints nothing; its surface is painted inside, behind the content.
            return popup.frame(Frame::NONE).show(|ui| {
                let frame = frame.unwrap_or_else(|| Frame::popup(ui.style()));
                Container::show_backing(ui, frame, body).inner
            });
        }
        match frame {
            Some(frame) => popup.frame(frame).show(body),
            None => popup.show(body),
        }
    }
}

impl Container {
    /// A popup a click on `response` opens.
    pub fn menu<'a>(self, response: &Response) -> BackingPopup<'a> {
        BackingPopup::new(Popup::menu(response))
    }

    /// A popup a right click on `response` opens.
    pub fn context_menu<'a>(self, response: &Response) -> BackingPopup<'a> {
        BackingPopup::new(Popup::context_menu(response))
    }
}
