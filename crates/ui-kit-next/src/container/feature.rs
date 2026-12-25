// SPDX-License-Identifier: MIT OR Apache-2.0
//! A window of a feature: egui's window with the kit's frame and backing, its region recorded in
//! the ledger.

use std::cell::Cell;

use egui::containers::AreaState;
use egui::epaint::Shape;
use egui::{Context, Frame, Id, InnerResponse, LayerId, Order, Ui, Vec2, Window};

use super::Container;
use super::ground::{self, Background};

pub struct FeatureWindow<'a> {
    window: Window<'a>,
    id: Id,
    frame: Frame,
}

impl<'a> FeatureWindow<'a> {
    pub fn new(window: Window<'a>, id: Id, frame: Frame) -> Self {
        Self { window: window.id(id).frame(frame), id, frame }
    }

    pub fn fixed_size(mut self, size: Vec2) -> Self {
        self.window = self.window.fixed_size(Vec2::new(crate::dimension(size.x), crate::dimension(size.y)));
        self
    }

    /// Closes with the title bar's button, and is not shown while `open` is false.
    pub fn open<'open>(self, open: &'open mut bool) -> FeatureWindow<'open>
    where
        'a: 'open,
    {
        let Self { window, id, frame } = self;
        let window: Window<'open> = window;
        FeatureWindow { window: window.open(open), id, frame }
    }

    pub fn show<R>(self, ctx: &Context, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        self.show_background(ctx, None, body)
    }

    /// As [`Self::show`]; `background` replaces the shape of the frame.
    pub fn show_background<R>(
        self,
        ctx: &Context,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let Self { window, id, frame } = self;
        let painter = ctx.layer_painter(LayerId::new(Order::Middle, id));
        // Reserved before the window so it lies under everything the window paints.
        let slot = painter.add(Shape::Noop);
        let measured = AreaState::load(ctx, id).is_some_and(|state| state.size.is_some());
        let window = if background.is_some() { window.frame(ground::hollow(frame)) } else { window };
        let visible = Cell::new(true);
        let shown = window.show(ctx, |ui| {
            visible.set(ui.is_visible() && !ui.is_sizing_pass());
            body(ui)
        })?;
        if measured && visible.get() {
            let rect = shown.response.rect;
            let content = rect - frame.total_margin();
            if background.is_some() {
                ground::fill_slot(&painter, slot, frame, content, background);
            } else if content.is_finite() {
                painter.set(slot, crate::blur::decorate(&painter, frame, content, Shape::Noop));
            }
            Container::record_host_window(ctx, id, Some(rect));
        }
        Some(shown)
    }
}
