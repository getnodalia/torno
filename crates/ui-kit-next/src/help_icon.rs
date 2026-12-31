// SPDX-License-Identifier: MIT OR Apache-2.0
//! The small "i" that explains a setting.

use egui::{Align, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use crate::icons::paint_ink;
use crate::{BackingTooltipExt as _, container, row_height, settings_search, style, widget};

/// An icon that shows `text` when hovered, and keeps it open when pressed.
pub fn help_icon(ui: &mut Ui, text: &str) -> Response {
    if settings_search::follows_hidden(ui) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let layout = ui.layout();
    // In a top-aligned row it sits on the first line.
    let top_aligned = layout.is_horizontal() && layout.cross_align() == Align::Min;
    let height = if top_aligned { row_height() } else { style::ICON };
    let (slot, _) = ui.allocate_exact_size(vec2(style::ICON, height), Sense::hover());
    let rect = Rect::from_center_size(slot.center(), vec2(style::ICON, style::ICON));
    let id = ui.make_persistent_id(("help", text));
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let ink = if response.hovered() || response.has_focus() { t.form_ink } else { t.form_dim };
        paint_ink(ui.painter(), rect, "ndl:info", ink);
        widget::focus_ring(ui.painter(), rect, style::pill(rect.height()), &response, &t);
    }
    if ui.is_visible() {
        publish_target("prefs:help_icon", rect);
    }
    let shown = container::toggle(&response, |ui| {
        ui.set_max_width(2.0 * t.form_label_width);
        ui.label(text);
    });
    match shown {
        Some(popup) => {
            publish_rect("prefs:help_icon:popover", popup.response.rect);
            response
        }
        None => response.on_backed_text(text.to_owned()),
    }
}
