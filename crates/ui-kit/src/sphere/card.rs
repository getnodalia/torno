//! The card of the material in use.
use super::{Sphere, sphere_thumbnail};
use crate::BackingTooltipExt as _;
#[cfg(any(test, feature = "test-support"))]
use crate::Text;
use egui::{Align, FontId, Label, Layout, Rect, Response, RichText, Sense, Ui, UiBuilder, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

/// The card with two chips that only tell something.
#[cfg(any(test, feature = "test-support"))]
pub fn sphere_preview<R>(ui: &mut Ui, id: &str, sphere: Sphere, name: &str, chips: [&str; 2], action: impl FnOnce(&mut Ui) -> R) -> R {
    let [origin, usage] = chips;
    sphere_preview_with_source(ui, id, sphere, name, usage, |ui| crate::text(ui, origin, Text::Inline), action)
}

/// The card: the ball, the name over where it comes from (`source`) and how much it is used, and
/// at the end what changes it.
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
    crate::reports::list_frame_filled(ui, id, t.dialog_footer, t.space_10, |ui| {
        ui.horizontal(|ui| {
            let height = t.space_16 + t.space_4 + t.control_height;
            sphere_thumbnail(ui, id, sphere, height);
            let width = (ui.available_width() - t.control_height - t.space_16).max(0.0);
            let (words, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let (title, line) = words.split_top_bottom_at_y(words.top() + t.space_16);
            let title_text = RichText::new(name).font(crate::type_face::semibold(t.font_label)).color(t.form_ink);
            within(ui, "sample_name", title, |ui| ui.add(Label::new(title_text).truncate())).backing_on_hover_text(name);

            let line = line.with_min_y(line.bottom() - t.control_height);
            let text = ui.painter().layout_no_wrap(usage.to_owned(), FontId::proportional(t.font_caption), t.form_ink);
            // The source gives way last: it can be pressed.
            let room = (width - t.space_24 - t.space_8).max(0.0);
            let used = line.with_min_x(line.right() - (text.size().x + t.space_12).min(room));
            let from = line.with_max_x((used.left() - t.space_4).max(line.left()));
            let origin = within(ui, "sample_source", from, source);
            publish_rect(&format!("{id}:chip:0"), origin.rect.intersect(from));
            let chip = within(ui, "sample_usage", used, |ui| crate::workspace_chip(ui, usage));
            publish_rect(&format!("{id}:chip:1"), chip.rect.intersect(used));

            let end = ui.vertical(action);
            publish_target(&format!("{id}:replace"), end.response.rect);
            end.inner
        })
        .inner
    })
}

/// Adds something in `rect` and nowhere else, without moving what comes after.
fn within<R>(ui: &mut Ui, id: &str, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut part = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    part.set_clip_rect(ui.clip_rect().intersect(rect));
    add(&mut part)
}
