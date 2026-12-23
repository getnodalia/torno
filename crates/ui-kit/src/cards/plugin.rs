//! The card of a plug-in: what it says of itself and what the application lets one do with it.
use super::FADED;
use crate::type_face::semibold;
use crate::{Container, Surface, dimension, icons};
use egui::{CursorIcon, FontId, InnerResponse, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

/// The words of the application on the card.
pub struct PluginCardLabels<'a> {
    pub show_in_folder: &'a str,
    pub enabled: &'a str,
}

/// What the plug-in says of itself. It is only shown.
pub struct PluginCardContent<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub version: &'a str,
    pub description: &'a str,
}

/// Draws the card, with `host_actions` under it. Returns the button of the folder and the check
/// box, and what `host_actions` returned.
pub fn settings_plugin_card_with_actions<R>(
    ui: &mut Ui,
    content: PluginCardContent<'_>,
    enabled: &mut bool,
    labels: &PluginCardLabels<'_>,
    host_actions: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<((Response, Response), R)> {
    let t = Tokens::get();
    let container = Container::new(ui.ctx(), Surface::Navigation);
    let frame = container.frame(ui.ctx(), t.control_fill, crate::frame::Side::Left).stroke(Stroke::NONE);
    let frame = frame.corner_radius(t.radius_lg).inner_margin(t.space_12);
    container.show_frame(ui, frame, ui.max_rect(), |ui| {
        ui.set_min_width(dimension(ui.available_width()));
        if !*enabled {
            ui.multiply_opacity(FADED);
        }
        (face(ui, &content, enabled, labels), host_actions(ui))
    })
}

/// The icon and the words at the left, the folder and the check box at the right or, where they
/// would leave the words no room, below.
fn face(ui: &mut Ui, content: &PluginCardContent<'_>, enabled: &mut bool, labels: &PluginCardLabels<'_>) -> (Response, Response) {
    let t = Tokens::get();
    let width = dimension(ui.available_width());
    let icon = t.space_24 + t.space_12;
    let small = |ui: &Ui, text: &str, size: f32| ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(size), t.form_dim);

    let folder_words = small(ui, labels.show_in_folder, t.font_body);
    let folder_size = vec2(t.space_8 + t.space_14 + t.space_6 + folder_words.size().x + t.space_8, t.space_24);
    let actions = folder_size.x + t.space_12 + t.space_16;
    let beside = icon + actions + 2.0 * t.space_12 + t.form_label_width <= width;
    let taken = if beside { actions + t.space_12 } else { 0.0 };
    let room = (width - icon - t.space_12 - taken).max(1.0);

    let version = small(ui, content.version, t.font_small);
    let name_room = (room - version.size().x - t.space_8).max(1.0);
    let name = ui.painter().layout(content.name.to_owned(), semibold(t.font_button), t.form_ink, name_room);
    let about = ui.painter().layout(content.description.to_owned(), FontId::proportional(t.font_body), t.form_dim, room);
    let about_height = if content.description.is_empty() { 0.0 } else { t.space_2 + about.size().y };
    let words = name.size().y + about_height;
    let top = words.max(icon);
    let below = if beside { 0.0 } else { t.space_8 + folder_size.y };
    let (rect, _) = ui.allocate_exact_size(vec2(width, top + below), Sense::hover());

    let middle = rect.top() + top / 2.0;
    let ground = Rect::from_center_size(pos2(rect.left() + icon / 2.0, middle), Vec2::splat(icon));
    ui.painter().rect_filled(ground, t.radius_lg, t.selected_bg);
    icons::paint_ink(ui.painter(), ground.shrink(t.space_8), "settings_plug", t.form_primary);
    publish_rect(&format!("prefs:plugin:{}:icon", content.key), ground);

    let title = Rect::from_min_size(pos2(ground.right() + t.space_12, middle - words / 2.0), name.size());
    publish_rect(&format!("prefs:plugin:{}:title", content.key), title);
    ui.painter().galley(title.min, name, t.form_ink);
    let after = pos2(title.right() + t.space_8, title.center().y - version.size().y / 2.0);
    ui.painter().galley(after, version, t.form_dim);
    if about_height > 0.0 {
        ui.painter().galley(title.left_bottom() + vec2(0.0, t.space_2), about, t.form_dim);
    }

    let line = if beside { middle } else { rect.bottom() - folder_size.y / 2.0 };
    let check = Rect::from_center_size(pos2(rect.right() - t.space_8, line), Vec2::splat(t.space_16));
    let place = Rect::from_min_size(pos2(check.left() - t.space_12 - folder_size.x, line - folder_size.y / 2.0), folder_size);
    let folder = ui.interact(place, ui.make_persistent_id("plugin_folder"), Sense::click());
    if folder.hovered() {
        ui.painter().rect_filled(place, t.control_radius, t.hover);
    }
    if folder.has_focus() {
        ui.painter().rect_stroke(place, t.control_radius, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
    }
    let mark = Rect::from_center_size(pos2(place.left() + t.space_8 + t.space_14 / 2.0, line), Vec2::splat(t.space_14));
    icons::paint_ink(ui.painter(), mark, "folder", t.form_dim);
    ui.painter().galley(pos2(mark.right() + t.space_6, line - folder_words.size().y / 2.0), folder_words, t.form_dim);
    folder.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), labels.show_in_folder));
    let folder = folder.on_hover_cursor(CursorIcon::PointingHand);
    let name = format!("{}: {}", content.name, labels.enabled);
    (folder, crate::checkbox_at(ui, check, &name, enabled))
}
