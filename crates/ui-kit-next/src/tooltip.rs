// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tooltips of the kit.
//!
//! Provisional: the containers package (WP3) replaces this with the blurred backing the
//! specification asks for. Hosts call the same method, so only this file changes then.

use egui::{Response, RichText, WidgetText};

/// The one way the kit and its hosts add tooltips.
pub trait BackingTooltipExt: Sized {
    fn on_backed_text(self, text: impl Into<WidgetText>) -> Self;
}

impl BackingTooltipExt for Response {
    fn on_backed_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        self.on_hover_ui(|ui| {
            ui.set_max_width(nodalia_theme::size::TOOLTIP_MAX);
            ui.label(text.clone());
        })
        .on_disabled_hover_ui(|ui| {
            ui.set_max_width(nodalia_theme::size::TOOLTIP_MAX);
            ui.label(RichText::new(text.text()));
        })
    }
}
