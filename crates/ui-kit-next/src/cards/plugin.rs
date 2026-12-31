// SPDX-License-Identifier: MIT OR Apache-2.0
//! Plugin settings card with icon tile, versioned title, folder shortcut, enable checkbox, and host actions.

use egui::{CursorIcon, FontId, InnerResponse, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::FADED;
use crate::{Container, Surface, checks, dimension, frame::Side, icons, type_face};

/// Localized button and checkbox labels for [`settings_plugin_card_with_actions`].
pub struct PluginCardLabels<'a> {
    pub show_in_folder: &'a str,
    pub enabled: &'a str,
}

/// Content metadata for one installed plugin card.
pub struct PluginCardContent<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub version: &'a str,
    pub description: &'a str,
}

fn paint_face(ui: &mut Ui, content: &PluginCardContent<'_>, enabled: &mut bool, labels: &PluginCardLabels<'_>) -> (Response, Response) {
    let t = Tokens::get();
    let width = dimension(ui.available_width());
    let icon = t.space_24 + t.space_12;

    let folder_words = ui.painter().layout_no_wrap(labels.show_in_folder.to_owned(), FontId::proportional(t.font_body), t.form_dim);
    let folder_size = vec2(t.space_8 + t.space_14 + t.space_6 + folder_words.size().x + t.space_8, t.space_24);
    let actions_w = folder_size.x + t.space_12 + t.space_16;
    let beside = icon + actions_w + 2.0 * t.space_12 + t.form_label_width <= width;
    let taken = if beside { actions_w + t.space_12 } else { 0.0 };
    let room = (width - icon - t.space_12 - taken).max(1.0);

    let version = ui.painter().layout_no_wrap(content.version.to_owned(), FontId::proportional(t.font_small), t.form_dim);
    let name_room = (room - version.size().x - t.space_8).max(1.0);
    let name = ui.painter().layout(content.name.to_owned(), type_face::semibold(t.font_button), t.form_ink, name_room);
    let about = ui.painter().layout(content.description.to_owned(), FontId::proportional(t.font_body), t.form_dim, room);
    let about_height = if content.description.is_empty() { 0.0 } else { t.space_2 + about.size().y };

    let words_h = name.size().y + about_height;
    let top = words_h.max(icon);
    let below = if beside { 0.0 } else { t.space_8 + folder_size.y };
    let (rect, _) = ui.allocate_exact_size(vec2(width, top + below), Sense::hover());

    let middle = rect.top() + top / 2.0;
    let ground = Rect::from_center_size(pos2(rect.left() + icon / 2.0, middle), Vec2::splat(icon));
    ui.painter().rect_filled(ground, t.radius_lg, t.selected_bg);
    icons::paint_ink(ui.painter(), ground.shrink(t.space_8), "settings_plug", t.form_primary);
    publish_rect(&format!("prefs:plugin:{}:icon", content.key), ground);

    let title = Rect::from_min_size(pos2(ground.right() + t.space_12, middle - words_h / 2.0), name.size());
    publish_rect(&format!("prefs:plugin:{}:title", content.key), title);
    ui.painter().galley(title.min, name, t.form_ink);
    ui.painter().galley(pos2(title.right() + t.space_8, title.center().y - version.size().y / 2.0), version, t.form_dim);
    if about_height > 0.0 {
        ui.painter().galley(title.left_bottom() + vec2(0.0, t.space_2), about, t.form_dim);
    }

    let line = if beside { middle } else { rect.bottom() - folder_size.y / 2.0 };
    let check_rect = Rect::from_center_size(pos2(rect.right() - t.space_8, line), Vec2::splat(t.space_16));
    let folder_rect = Rect::from_min_size(pos2(check_rect.left() - t.space_12 - folder_size.x, line - folder_size.y / 2.0), folder_size);

    let folder = ui.interact(folder_rect, ui.make_persistent_id("plugin_folder"), Sense::click());
    if folder.hovered() {
        ui.painter().rect_filled(folder_rect, t.control_radius, t.hover);
    }
    if folder.has_focus() {
        ui.painter().rect_stroke(folder_rect, t.control_radius, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
    }
    let mark = Rect::from_center_size(pos2(folder_rect.left() + t.space_8 + t.space_14 / 2.0, line), Vec2::splat(t.space_14));
    icons::paint_ink(ui.painter(), mark, "folder", t.form_dim);
    ui.painter().galley(pos2(mark.right() + t.space_6, line - folder_words.size().y / 2.0), folder_words, t.form_dim);

    let ui_enabled = ui.is_enabled();
    folder.widget_info(|| WidgetInfo::labeled(Role::Button, ui_enabled, labels.show_in_folder));
    let folder = folder.on_hover_cursor(CursorIcon::PointingHand);
    let checkbox = checks::checkbox_at(ui, check_rect, &format!("{}: {}", content.name, labels.enabled), enabled);
    (folder, checkbox)
}

/// Renders a Navigation-backed plugin card with folder button, enable checkbox, and custom host actions.
pub fn settings_plugin_card_with_actions<R>(
    ui: &mut Ui,
    content: PluginCardContent<'_>,
    enabled: &mut bool,
    labels: &PluginCardLabels<'_>,
    host_actions: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<((Response, Response), R)> {
    let t = Tokens::get();
    let container = Container::new(ui.ctx(), Surface::Navigation);
    let frame = container.frame(ui.ctx(), t.control_fill, Side::Left).stroke(Stroke::NONE).corner_radius(t.radius_lg).inner_margin(t.space_12);
    container.show_frame(ui, frame, ui.max_rect(), |ui| {
        crate::widget::in_owned_card(ui, |ui| {
            ui.set_min_width(dimension(ui.available_width()));
            if !*enabled {
                ui.multiply_opacity(FADED);
            }
            let controls = paint_face(ui, &content, enabled, labels);
            let extra = host_actions(ui);
            (controls, extra)
        })
    })
}
