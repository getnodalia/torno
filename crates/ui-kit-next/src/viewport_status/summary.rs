// SPDX-License-Identifier: MIT OR Apache-2.0
//! Collapsed viewport status summary pill and overflow popup list.

use egui::{Align2, Context, FontId, Margin, Rect, Response, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};

use super::{StatusAction, StatusItem, StatusKind, StatusPresentation, line_height, paint_kind_disc, parts, pill_frame, show_card, status_area};
use crate::{Button, Container, Menu, MenuItem, icons, type_face};

fn summary_button(ui: &mut Ui, latest: &StatusItem, items: &[StatusItem], open: bool) -> Response {
    let t = Tokens::get();
    let count = items.len().saturating_sub(1).to_string();
    let more = torno_ui_text::format("ui.viewport_status_summary_more", &[("count", count.as_str())]);
    let attention = items.iter().any(|item| item.kind == StatusKind::Attention);

    let disc = t.space_24 - t.space_4;
    let dot = t.space_6;
    let mark = t.space_16;

    let name_galley = ui.painter().layout_no_wrap(latest.name.clone(), type_face::semibold(t.font_label), t.text);
    let more_galley = ui.painter().layout_no_wrap(more, FontId::monospace(t.font_small), t.text_dim);

    let slot_count = if attention { 5.0 } else { 4.0 };
    let total_width = disc + name_galley.size().x + more_galley.size().x + if attention { dot } else { 0.0 } + mark + (slot_count + 1.0) * t.space_8;
    let height = line_height(ui);

    let (rect, _) = ui.allocate_exact_size(vec2(total_width, height), Sense::hover());
    let response = crate::button_at(ui, "viewport_status_summary_button", rect, "", Button::Ghost);
    if response.clicked() {
        response.request_focus();
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.control_radius, ui.visuals().selection.stroke, StrokeKind::Outside);
    }

    let painter = ui.painter();
    let cy = rect.center().y;
    let mut x = rect.left() + t.space_8;

    let disc_rect = Rect::from_center_size(pos2(x + disc / 2.0, cy), Vec2::splat(disc));
    paint_kind_disc(painter, disc_rect, latest.kind);
    x += disc + t.space_8;

    let name_w = name_galley.size().x;
    let name_pos = Align2::LEFT_CENTER.anchor_size(pos2(x, cy), name_galley.size()).min;
    painter.galley(name_pos, name_galley, t.text);
    x += name_w + t.space_8;

    let more_w = more_galley.size().x;
    let more_pos = Align2::LEFT_CENTER.anchor_size(pos2(x, cy), more_galley.size()).min;
    painter.galley(more_pos, more_galley, t.text_dim);
    x += more_w + t.space_8;

    if attention {
        let dot_rect = Rect::from_center_size(pos2(x + dot / 2.0, cy), Vec2::splat(dot));
        painter.circle_filled(dot_rect.center(), dot / 2.0, t.warning);
        publish_target("viewport_status:summary:attention", dot_rect);
        x += dot + t.space_8;
    }

    let chevron_rect = Rect::from_center_size(pos2(x + mark / 2.0, cy), Vec2::splat(mark));
    if open {
        icons::paint_ink_flipped(painter, chevron_rect, "chevron", t.text_dim);
    } else {
        icons::paint_icon(painter, chevron_rect, "chevron", 1.0);
    }

    let enabled = ui.is_enabled();
    let accessible = torno_ui_text::format("ui.viewport_status_summary_label", &[("name", latest.name.as_str()), ("count", count.as_str())]);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, accessible.clone()));
    publish_target("viewport_status:summary", rect);
    publish_target(&latest.target("summary"), rect);

    response
}

fn summary_list(ui: &mut Ui, items: &[StatusItem], state: &mut StatusPresentation, actions: &mut Vec<StatusAction>) {
    Menu::heading(ui, torno_ui_text::tr("ui.viewport_status_summary_heading"));

    for item in items {
        let used = ui.push_id(&item.id, |ui| ui.horizontal(|ui| parts(ui, item, state)).inner).inner;
        let key_pressed = used.key.is_some_and(|(_, pressed)| pressed);
        if key_pressed {
            state.open_key = Some(item.id.clone());
        }
        if key_pressed || used.action.is_some() {
            ui.close();
        }
        if let Some(act) = used.action {
            actions.push(act);
        }
    }

    Menu::separator(ui);

    let mut clear_all = MenuItem::new("viewport_status_clear_all", torno_ui_text::tr("ui.viewport_status_summary_clear"), "");
    clear_all.shortcut = "Esc";
    let all = clear_all.show(ui);
    state.owns(all.id);
    if all.clicked() {
        actions.push(StatusAction::ClearAll);
        ui.close();
    }
}

/// Renders the collapsed summary pill for multiple active viewport statuses, its overflow menu,
/// and any opened key/details card.
pub fn viewport_status_summary(
    ctx: &Context,
    free: Rect,
    items: &[StatusItem],
    newest: &str,
    state: &mut StatusPresentation,
    mut key_contents: impl FnMut(&mut Ui, &str),
) -> Vec<StatusAction> {
    let Some(latest) = items.iter().find(|item| item.id == newest) else {
        return Vec::new();
    };

    state.begin(items);
    let was_open = state.popup.is_some_and(|id| egui::Popup::is_id_open(ctx, id));
    let t = Tokens::get();
    let frame = pill_frame(ctx, Margin::same(t.space_4 as i8));
    let mut actions = Vec::new();

    let area = status_area(ctx, "viewport_status_summary", free).show(ctx, |ui| {
        Container::show_backing(ui, frame, |ui| {
            if state.suspended() {
                ui.disable();
            }
            let shown = Menu::button_with(ui, |ui, open| summary_button(ui, latest, items, open), |ui| summary_list(ui, items, state, &mut actions));
            let button = shown.response;
            let popup = egui::Popup::default_response_id(&button);
            state.popup = Some(popup);
            state.owns(button.id);
            if state.open_key.is_some() {
                state.return_to(button.id);
            }
            state.give_back(ctx, button.id);
            if was_open && !egui::Popup::is_id_open(ctx, popup) && actions.is_empty() {
                button.request_focus();
            }
            if button.clicked() {
                state.open_key = None;
            }
        });
    });

    let row_rect = area.response.rect;
    publish_rect("viewport_status:row", row_rect);
    publish_count("viewport_status:count", items.len() as f64);

    if let Some(id) = state.open_key.clone() {
        show_card(ctx, free, row_rect.left_bottom(), row_rect, &id, state, &mut key_contents);
    } else {
        state.card_closed();
    }

    actions
}
