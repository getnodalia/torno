//! One pill for many items: the newest and how many more there are. It opens a list of them all.
use super::{StatusAction, StatusItem, StatusKind, StatusPresentation, line_height, parts, pill, place, publish_row, show_card};
use crate::type_face::semibold;
use crate::{Button, Container, Menu, MenuItem, Surface, icons};
use egui::{Context, FontId, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::{format as text, tr};

/// The pill for all of `items`, which shows the one with the id `newest`.
pub fn viewport_status_summary(
    ctx: &Context,
    free: Rect,
    items: &[StatusItem],
    newest: &str,
    state: &mut StatusPresentation,
    mut key_contents: impl FnMut(&mut Ui, &str),
) -> Vec<StatusAction> {
    let Some(latest) = items.iter().find(|item| item.id == newest) else { return Vec::new() };
    state.begin(items);
    let mut actions = Vec::new();
    let was_open = state.popup.is_some_and(|id| egui::Popup::is_id_open(ctx, id));
    let container = Container::new(ctx, Surface::ViewportStatus);
    let row = place("viewport_status_summary", free)(&container).show(ctx, |ui| {
        let frame = pill(&container, ctx, Tokens::get().space_4);
        container.show_frame(ui, frame, free, |ui| {
            if state.suspended() {
                ui.disable();
            }
            let menu = Menu::button_with(ui, |ui, _| button(ui, latest, items), |ui| list(ui, items, state, &mut actions));
            let button = menu.response;
            let popup = egui::Popup::default_response_id(&button);
            state.popup = Some(popup);
            state.owns(button.id);
            if state.open_key.is_some() {
                state.return_to(button.id);
            }
            state.give_back(ctx, button.id);
            // The list was closed with nothing done in it.
            if was_open && !egui::Popup::is_id_open(ctx, popup) && actions.is_empty() {
                button.request_focus();
            }
            if button.clicked() {
                state.open_key = None;
            }
        });
    });
    let row = row.response.rect;
    publish_row(row, items);
    match state.open_key.clone() {
        Some(id) => show_card(ctx, free, row.left_bottom(), row, &id, state, &mut key_contents),
        None => state.card_closed(),
    }
    actions
}

/// The pill itself: icon, name, how many more, a dot if one of them wants attention, and a mark
/// that it opens.
fn button(ui: &mut Ui, latest: &StatusItem, items: &[StatusItem]) -> Response {
    let t = Tokens::get();
    let count = items.len().saturating_sub(1).to_string();
    let more = text("ui.viewport_status_summary_more", &[("count", &count)]);
    let name = ui.painter().layout_no_wrap(latest.name.clone(), semibold(t.font_label), t.text);
    let more = ui.painter().layout_no_wrap(more, FontId::monospace(t.font_small), t.text_dim);
    let attention = items.iter().any(|item| item.kind == StatusKind::Attention);
    let (disc, dot, mark) = (t.space_24 - t.space_4, t.space_6, t.space_16);
    let widths = [Some(disc), Some(name.size().x), Some(more.size().x), attention.then_some(dot), Some(mark)];
    let shown = widths.iter().flatten().count() as f32;
    let width = widths.iter().flatten().sum::<f32>() + (shown + 1.0) * t.space_8;

    let (rect, _) = ui.allocate_exact_size(vec2(width, line_height(ui)), Sense::hover());
    let response = crate::button_at(ui, "viewport_status_summary_button", rect, "", Button::Ghost);
    if response.clicked() {
        response.request_focus();
    }
    let painter = ui.painter();
    if response.has_focus() {
        painter.rect_stroke(rect, t.control_radius, ui.visuals().selection.stroke, StrokeKind::Outside);
    }
    let mut left = rect.left() + t.space_8;
    let mut next = |size: egui::Vec2| {
        let place = Rect::from_min_size(pos2(left, rect.center().y - size.y / 2.0), size);
        left = place.right() + t.space_8;
        place
    };
    latest.kind.paint(ui, next(vec2(disc, disc)));
    painter.galley(next(name.size()).min, name, t.text);
    painter.galley(next(more.size()).min, more, t.text_dim);
    if attention {
        let place = next(vec2(dot, dot));
        painter.circle_filled(place.center(), dot / 2.0, t.warning);
        publish_target("viewport_status:summary:attention", place);
    }
    let place = next(vec2(mark, mark));
    if egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response)) {
        icons::paint_ink_flipped(painter, place, "chevron", t.text_dim);
    } else {
        icons::paint_icon(painter, place, "chevron", 1.0);
    }
    let label = text("ui.viewport_status_summary_label", &[("name", &latest.name), ("count", &count)]);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label.as_str()));
    publish_target("viewport_status:summary", rect);
    publish_target(&latest.target("summary"), rect);
    response
}

/// The list of all of them and, at its foot, the item that takes them all off.
fn list(ui: &mut Ui, items: &[StatusItem], state: &mut StatusPresentation, actions: &mut Vec<StatusAction>) {
    Menu::heading(ui, tr("ui.viewport_status_summary_heading"));
    for item in items {
        let used = ui.push_id(&item.id, |ui| ui.horizontal(|ui| parts(ui, item, state)).inner).inner;
        let opens = used.key.is_some_and(|(_, pressed)| pressed);
        if opens {
            state.open_key = Some(item.id.clone());
        }
        if opens || used.action.is_some() {
            ui.close();
        }
        actions.extend(used.action);
    }
    Menu::separator(ui);
    let mut all = MenuItem::new("viewport_status_clear_all", tr("ui.viewport_status_summary_clear"), "");
    // Escape takes them off one by one. In the list it only closes it, as in any menu.
    all.shortcut = "Esc";
    let all = all.show(ui);
    state.owns(all.id);
    if all.clicked() {
        actions.push(StatusAction::ClearAll);
        ui.close();
    }
}
