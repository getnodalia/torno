// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material preview card with thumbnail, title, source control, usage chip, and trailing action.

use egui::{Align, Color32, FontId, Label, Layout, Rect, Response, RichText, Sense, Ui, UiBuilder, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use super::{Sphere, sphere_thumbnail};
use crate::{BackingTooltipExt as _, reports, type_face, workspace_chip};

/// Renders a preview card showing a material sphere, title, origin/usage chips, and action widget.
#[cfg(any(test, feature = "test-support"))]
pub fn sphere_preview<R>(ui: &mut Ui, id: &str, sphere: Sphere, name: &str, chips: [&str; 2], action: impl FnOnce(&mut Ui) -> R) -> R {
    let [origin, usage] = chips;
    sphere_preview_with_source(ui, id, sphere, name, usage, |ui| crate::text(ui, origin, crate::Text::Inline), action)
}

/// Renders a preview card with a custom interactive source control alongside the usage chip.
pub fn sphere_preview_with_source<R>(
    ui: &mut Ui,
    id: &str,
    sphere: Sphere,
    name: &str,
    usage: &str,
    source: impl FnOnce(&mut Ui) -> Response,
    action: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = Tokens::get();
    reports::list_frame_filled(ui, id, t.dialog_footer, t.space_10, |ui| {
        ui.horizontal(|ui| {
            let height = t.space_16 + t.space_4 + t.control_height;
            sphere_thumbnail(ui, id, sphere, height);

            let width = (ui.available_width() - t.control_height - t.space_16).max(0.0);
            let (words, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

            let (title, rest) = words.split_top_bottom_at_y((words.top() + t.space_16).min(words.bottom()));
            let mut title_ui = ui.new_child(UiBuilder::new().id_salt("sample_name").max_rect(title).layout(Layout::left_to_right(Align::Center)));
            title_ui.set_clip_rect(ui.clip_rect().intersect(title));
            title_ui
                .add(Label::new(RichText::new(name).font(type_face::semibold(t.font_label)).color(t.form_ink)).truncate())
                .backing_on_hover_text(name);

            let line = rest.with_min_y((rest.bottom() - t.control_height).max(rest.top()));
            let usage_width = ui.painter().layout_no_wrap(usage.to_owned(), FontId::proportional(t.font_caption), Color32::PLACEHOLDER).size().x;
            let room = (width - t.space_24 - t.space_8).max(0.0);
            let used_w = (usage_width + t.space_12).min(room);
            let used = Rect::from_min_max(egui::pos2((line.right() - used_w).max(line.left()), line.top()), line.max);
            let from = line.with_max_x((used.left() - t.space_4).max(line.left()));

            let mut source_ui = ui.new_child(UiBuilder::new().id_salt("sample_source").max_rect(from).layout(Layout::left_to_right(Align::Center)));
            source_ui.set_clip_rect(ui.clip_rect().intersect(from));
            let origin = source(&mut source_ui);
            publish_rect(&format!("{id}:chip:0"), origin.rect.intersect(from));

            let mut usage_ui = ui.new_child(UiBuilder::new().id_salt("sample_usage").max_rect(used).layout(Layout::left_to_right(Align::Center)));
            usage_ui.set_clip_rect(ui.clip_rect().intersect(used));
            let chip = workspace_chip(&mut usage_ui, usage);
            publish_rect(&format!("{id}:chip:1"), chip.rect.intersect(used));

            let end = ui.vertical(action);
            publish_target(&format!("{id}:replace"), end.response.rect);
            end.inner
        })
        .inner
    })
}
