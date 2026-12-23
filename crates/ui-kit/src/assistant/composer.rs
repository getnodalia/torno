//! Where a message is written, at the foot of the conversation.
use super::wide;
use crate::{BackingTooltipExt as _, Container, fields, icons, text_menu};
use egui::text::{LayoutJob, TextWrapping};
use egui::text_edit::TextEditOutput;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Id, InnerResponse, Margin, Response, Role, Sense, Stroke, TextBuffer, TextEdit,
    Ui, Vec2, WidgetInfo, vec2,
};
use std::sync::Arc;
use torno_theme::Tokens;

/// The foot of the panel. The place to write fills it, so it has no margins of its own.
pub fn assistant_composer_footer<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let foot = Container::show_backing(ui, Frame::NONE.fill(t.dialog_footer).corner_radius(foot_corners()), add);
    let rect = foot.response.rect;
    t.secondary_hline(ui.painter(), rect.x_range(), rect.top(), t.dialog_rule);
    foot
}

/// The place to write, with a line around it when it has the keyboard.
pub fn assistant_composer<R>(ui: &mut Ui, focused: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let line = Stroke::new(1.0, if focused { t.form_primary } else { Color32::TRANSPARENT });
    let margin = Margin::symmetric(t.space_10 as i8, t.space_8 as i8);
    wide(ui, Frame::NONE.fill(t.control_fill).stroke(line).corner_radius(foot_corners()).inner_margin(margin), t.space_6, add)
}

/// Square against the conversation, and round where the panel ends.
fn foot_corners() -> CornerRadius {
    let round = Tokens::get().radius_xl.saturating_sub(1);
    CornerRadius { nw: 0, ne: 0, sw: round, se: round }
}

/// The field for the message, as high as its text. `layouter` lays the text out, with the files
/// and things it names.
pub fn assistant_input_laid_out(
    ui: &mut Ui,
    id: Id,
    value: &mut String,
    hint: &str,
    layouter: &mut dyn FnMut(&Ui, &dyn TextBuffer, f32) -> Arc<Galley>,
) -> TextEditOutput {
    let t = Tokens::get();
    let edit = fields::text_input(TextEdit::multiline(value)).id(id).frame(Frame::NONE).background_color(Color32::TRANSPARENT);
    let edit = edit.desired_rows(2).desired_width(f32::INFINITY).min_size(vec2(0.0, t.control_height + t.space_8));
    let mut output = edit.layouter(layouter).show(ui);
    text_menu::menu(ui, &mut output.response.response, value, text_menu::Field::LINES);
    if value.is_empty() {
        // A field of many lines would break its own hint in several.
        let rect = output.response.response.rect.shrink2(vec2(t.form_inset, 0.0));
        let hint = assistant_hint_galley(ui, hint, rect.width().max(0.0));
        let at = Align2::LEFT_CENTER.align_size_within_rect(hint.size(), rect).min;
        ui.painter().galley(at, hint, ui.visuals().weak_text_color());
    }
    output
}

/// The hint of the field in one line, cut to `width`.
pub fn assistant_hint_galley(ui: &Ui, hint: &str, width: f32) -> Arc<Galley> {
    let font = FontId::proportional(Tokens::get().font_label);
    let mut job = LayoutJob::simple_singleline(hint.to_owned(), font, ui.visuals().weak_text_color());
    job.wrap = TextWrapping { break_anywhere: true, ..TextWrapping::truncate_at_width(width) };
    ui.painter().layout_job(job)
}

/// The button that sends the message, or stops the answer while there is one.
pub fn assistant_send(ui: &mut Ui, enabled: bool, busy: bool, label: &str) -> Response {
    let t = Tokens::get();
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.control_height + t.space_2), Sense::click());
        let radius = rect.width() / 2.0;
        let ground = t.form_primary.gamma_multiply(if response.hovered() { 0.9 } else { 1.0 });
        ui.painter().circle_filled(rect.center(), radius, ground);
        // The accent is a choice of the person: on a light one white is not seen.
        let ink = if torno_theme::contrast_ratio(t.on_accent, ground) < 4.5 { t.tab_on_fill_dark } else { t.on_accent };
        icons::paint_ink(ui.painter(), rect.shrink(t.space_6), if busy { "stop" } else { "send" }, ink);
        if response.has_focus() {
            ui.painter().circle_stroke(rect.center(), radius + t.space_2, Stroke::new(1.0, t.form_primary));
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
        response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(label)
    })
    .inner
}
