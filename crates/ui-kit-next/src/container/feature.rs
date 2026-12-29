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
    closed: bool,
}

impl<'a> FeatureWindow<'a> {
    pub fn new(window: Window<'a>, id: Id, frame: Frame) -> Self {
        Self { window: window.id(id).frame(frame), id, frame, closed: false }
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
        let Self { window, id, frame, .. } = self;
        let closed = !*open;
        let window: Window<'open> = window;
        FeatureWindow { window: window.open(open), id, frame, closed }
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
        let Self { window, id, frame, closed } = self;
        let painter = ctx.layer_painter(LayerId::new(Order::Middle, id));
        let needs_slot = background.is_some() || crate::blur::enabled();
        // Reserved before the window so it lies under everything the window paints.
        let slot = needs_slot.then(|| painter.add(Shape::Noop));
        if closed {
            return None;
        }
        let measured = AreaState::load(ctx, id).is_some_and(|state| state.size.is_some());
        let visible = Cell::new(true);
        let shown = window.show(ctx, |ui| {
            visible.set(ui.is_visible() && !ui.is_sizing_pass());
            body(ui)
        })?;
        if measured && visible.get() {
            let rect = shown.response.rect;
            let content = rect - frame.total_margin();
            if let Some(slot) = slot {
                ground::marker_slot(&painter, slot, frame, content, background);
            }
            Container::record_host_window(ctx, id, Some(rect));
        }
        Some(shown)
    }
}
