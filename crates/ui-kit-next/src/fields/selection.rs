// SPDX-License-Identifier: MIT OR Apache-2.0
//! The box that shows what has been picked.

use egui::{Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect, publish_target};

use crate::{style, type_face, widget};

#[derive(Clone, Copy, Default)]
pub struct Selection<'a> {
    /// It is the one that takes picks now.
    pub active: bool,
    pub filled: bool,
    /// How many controls its caller draws over its right end, such as clear and list.
    pub controls: u8,
    /// What it says when the whole text has no room, such as the count alone.
    pub short: Option<&'a str>,
}

pub fn selection_field(ui: &mut Ui, text: &str, options: Selection<'_>) -> Response {
    let t = Tokens::get();
    let width = widget::available(ui).min(ui.spacing().text_edit_width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let response = widget::hand(response);
    let shown = torno_ui_text::tr_label(text);
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let two_colour = t.form_dim == t.form_ink && t.control_fill == t.panel;
        let (fill, edge, ink) = if options.active {
            (t.selected_bg, Stroke::new(style::LINE, t.form_primary), crate::selection_ink(&t))
        } else if options.filled && !two_colour {
            let fill = if t.control_fill != t.input_fill() { t.control_fill } else { widget::mix(t.input_fill(), t.form_ink, 0.06) };
            let border = if t.form_dim != t.control_border { t.form_dim } else { widget::mix(t.control_border, t.form_ink, 0.25) };
            (fill, Stroke::new(style::LINE, border), t.form_ink)
        } else {
            let ink = if options.filled { t.form_ink } else { t.form_dim };
            (t.input_fill(), t.control_border_stroke(t.control_border), ink)
        };
        let fill = if response.hovered() { widget::mix(fill, t.hover, 0.5) } else { fill };
        ui.painter().rect(rect, radius, fill, edge, StrokeKind::Inside);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        let free = if options.controls == 0 { t.space_8 } else { f32::from(options.controls) * t.space_24 };
        let room = crate::dimension(rect.width() - t.form_inset - free);
        let mut galley = widget::line(ui, shown, type_face::medium(t.font_label), ink, room);
        if let Some(short) = options.short.filter(|_| galley.elided) {
            galley = widget::line(ui, short, type_face::medium(t.font_label), ink, room);
        }
        let at = pos2(rect.left() + t.form_inset, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, ink);
    }
    let enabled = response.enabled();
    let row = widget::row_label(ui);
    // In a row the box is named after it, and what is picked is its value.
    response.widget_info(|| {
        let name = if row.is_empty() { shown } else { torno_ui_text::tr_label(row) };
        let mut info = WidgetInfo::selected(Role::Button, enabled, options.active, name);
        info.current_text_value = (!row.is_empty()).then(|| shown.to_owned());
        info
    });
    if ui.is_visible() {
        publish_target(&format!("dialog:button:{row}:{text}"), rect);
        publish_handle(&format!("dialog:field:{row}"), rect.center());
        publish_rect(&format!("dialog:field:{row}"), rect);
        publish_count(&format!("dialog:selection:{row}:filled"), f64::from(u8::from(options.filled)));
        publish_count(&format!("dialog:selection:{row}:active"), f64::from(u8::from(options.active)));
    }
    widget::publish_value(ui, &response);
    widget::remember(ui, text, rect);
    response
}
