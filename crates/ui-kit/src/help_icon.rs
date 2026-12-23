//! The help beside a setting.
use crate::settings_search as search;
use crate::{BackingTooltipExt as _, Container, Surface};
use egui::{Align, CursorIcon, PopupCloseBehavior, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

/// A small "i" that tells `text`: in a tooltip under the pointer and, after a click or a key, in
/// a popup that stays, so that a finger and the keyboard reach it too.
pub fn help_icon(ui: &mut Ui, text: &str) -> Response {
    if search::follows_hidden(ui) {
        // Its setting is not among what the search found (#16115).
        return search::hidden_response(ui);
    }
    let t = Tokens::get();
    let side = t.space_14;
    let layout = ui.layout();
    let hangs = layout.is_horizontal() && layout.vertical_align() == Align::Min;
    // In a row laid from the top, it goes in the middle of the first line before it.
    let line = if hangs { ui.min_rect().height().min(ui.spacing().interact_size.y).max(side) } else { side };
    let (place, response) = ui.allocate_exact_size(vec2(side, line), Sense::click());
    let disc = Rect::from_center_size(place.center(), Vec2::splat(side));
    let popup = Container::new(ui.ctx(), Surface::Popup).menu(&response);
    let popup = popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(ui.spacing().tooltip_width);
    let open = popup.is_open();
    paint(ui, disc, open || response.hovered(), response.has_focus());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    publish_target("prefs:help_icon", disc);
    popup.show(|ui| publish_rect("prefs:help_icon:popover", ui.label(text).rect));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if open { response } else { response.backing_on_hover_text(text) }
}

/// A filled disc with the "i" cut in it.
fn paint(ui: &Ui, disc: Rect, lit: bool, focused: bool) {
    let t = Tokens::get();
    let (fill, ink) = if lit { (t.form_primary_fill, t.on_accent) } else { (t.hover, t.form_dim) };
    let (center, radius) = (disc.center(), disc.width() / 2.0);
    ui.painter().circle_filled(center, radius, fill);
    ui.painter().circle_filled(center - vec2(0.0, radius * 0.48), 0.9, ink);
    ui.painter().vline(center.x, center.y - radius * 0.1..=center.y + radius * 0.56, Stroke::new(1.4, ink));
    if focused {
        ui.painter().circle_stroke(center, radius + 1.0, Stroke::new(1.0, t.form_primary));
    }
}
