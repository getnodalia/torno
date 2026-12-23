//! The field that says what is picked in the view.
use crate::text::paint_text;
use crate::{dimension, form, label, row_height, type_face};
use egui::{Response, Role, Sense, Stroke, StrokeKind, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect};

/// How a [`selection_field`] is.
pub struct Selection {
    /// What is picked in the view goes to this one.
    pub active: bool,
    /// It has something, and keeps room at its right for the button that clears it.
    pub filled: bool,
}

/// What was picked, or what to pick. The active field takes the selection's tint and a ring, one
/// that has something stands out a little and an empty one is plain.
pub fn selection_field(ui: &mut Ui, text: &str, options: Selection) -> Response {
    let Selection { active, filled } = options;
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), row_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    // Themes with visible borders have them here too; the others have none.
    let border = t.control_border_stroke(t.control_border);
    // Two colours leave no shade between the ground and the ink.
    let two_colours = t.form_primary_fill != t.form_primary;
    let (fill, stroke, ink) = match (active, filled) {
        (true, _) => (t.selected_bg, Stroke::new(1.0, t.form_primary), t.selected_ink),
        (false, true) if !two_colours => {
            let shade = |color: egui::Color32, by| color.lerp_to_gamma(t.form_ink, by);
            (shade(t.control_fill, 0.08), Stroke::new(border.width, shade(t.control_border, 0.35)), t.form_ink)
        }
        (false, true) => (t.control_fill, border, t.form_ink),
        (false, false) => (t.control_fill, border, t.form_dim),
    };
    ui.painter().rect(rect, t.control_radius, fill, stroke, StrokeKind::Inside);
    let clear = if filled { t.space_24 } else { t.space_8 };
    let left = (rect.left() + t.form_inset).min(rect.right());
    let room = rect.with_min_x(left).with_max_x((rect.right() - clear).max(left));
    paint_text(ui, room, text, type_face::medium(t.font_label), ink, false);
    form::publish(ui, &response, Role::Button);
    let name = label(ui);
    publish_rect(&format!("dialog:field:{name}"), rect);
    for (what, is) in [("filled", filled), ("active", active)] {
        publish_count(&format!("dialog:selection:{name}:{what}"), f64::from(is));
    }
    response
}
