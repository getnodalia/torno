// SPDX-License-Identifier: MIT OR Apache-2.0
//! Progress, steps, check results and long status tips.

use egui::{FontId, Id, Rect, Response, Role, Sense, Spinner, Stroke, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect};

use crate::actions::{Tone, paint_button};
use crate::widget;
use crate::{BackingTooltipExt as _, checks, row_height, style, type_face};

/// A share of the whole: 0 to 1, and 0 for a number that is not one.
fn share(fraction: f32) -> f32 {
    if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 }
}

fn rect_named(ui: &Ui, name: &str, rect: Rect) {
    if ui.is_visible() {
        publish_rect(name, rect);
    }
}

/// The track and its filled part.
fn bar(ui: &Ui, rect: Rect, fraction: f32) {
    let t = Tokens::get();
    let radius = style::pill(rect.height());
    ui.painter().rect_filled(rect, radius, t.control_fill);
    if fraction > 0.0 {
        let filled = Rect::from_min_size(rect.min, vec2((rect.width() * fraction).max(rect.height()).min(rect.width()), rect.height()));
        ui.painter().rect_filled(filled, radius, t.accent);
    }
}

fn percent_info(response: &Response, enabled: bool, fraction: f32, name: &str) {
    let spoken = format!("{name} {:.0} %", fraction * 100.0);
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, enabled, spoken.trim()));
}

/// A thin bar of how much is done.
pub fn progress(ui: &mut Ui, key: &str, fraction: f32) -> Response {
    let t = Tokens::get();
    let fraction = share(fraction);
    let (rect, response) = ui.allocate_exact_size(vec2(widget::available(ui), t.space_6), Sense::hover());
    percent_info(&response, ui.is_enabled(), fraction, "");
    if ui.is_rect_visible(rect) {
        bar(ui, rect, fraction);
    }
    rect_named(ui, &format!("dialog:progress:{key}"), rect);
    response
}

/// The head of a long task: its icon, name, state and bar.
pub struct StatusHeader<'a> {
    pub icon: &'a str,
    pub text: &'a str,
    pub complete: bool,
    pub fraction: f32,
}

pub fn status_header(ui: &mut Ui, key: &str, name: &str, status: StatusHeader<'_>) -> Response {
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, row_height() + t.space_8), Sense::hover());
    let fraction = share(status.fraction);
    percent_info(&response, ui.is_enabled(), fraction, name);
    let meter = Rect::from_min_max(pos2(rect.left(), rect.bottom() - t.space_4), rect.max);
    if ui.is_rect_visible(rect) {
        let line = Rect::from_min_size(rect.min, vec2(width, row_height()));
        let icon = Rect::from_min_size(pos2(line.left(), line.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
        crate::icons::paint_icon(ui.painter(), icon, status.icon, 1.0);
        let ink = if status.complete { t.form_success } else { t.form_dim };
        let state = widget::line(ui, status.text, FontId::proportional(t.font_small), ink, width / 2.0);
        let state_left = (line.right() - state.size().x).max(icon.right());
        let words = Rect::from_min_max(pos2(icon.right() + t.space_8, line.top()), pos2((state_left - t.space_8).max(icon.right()), line.bottom()));
        let title = widget::line(ui, name, type_face::semibold(t.font_label), t.form_ink, words.width());
        widget::paint_left(ui.painter(), words, title, t.form_ink);
        widget::paint_left(ui.painter(), Rect::from_min_max(pos2(state_left, line.top()), line.max), state, ink);
        bar(ui, meter, fraction);
    }
    rect_named(ui, key, rect);
    rect_named(ui, &format!("{key}:meter"), meter);
    response
}

/// The steps of a task: the done ones ticked, the current one turning.
pub fn steps(ui: &mut Ui, key: &str, labels: &[&str], current: usize, detail: Option<&str>) {
    let t = Tokens::get();
    for (i, label) in labels.iter().enumerate() {
        let width = widget::available(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
        let (state, ink, font) = match i.cmp(&current) {
            std::cmp::Ordering::Less => ("done", t.form_ink, FontId::proportional(t.font_label)),
            std::cmp::Ordering::Equal => ("current", t.form_ink, type_face::semibold(t.font_label)),
            std::cmp::Ordering::Greater => ("next", t.form_dim, FontId::proportional(t.font_label)),
        };
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Label, enabled, i == current, *label));
        // The mark is centred on the capitals, which sit a little above the middle of the line.
        let cap = font.size * 0.04;
        let mark = Rect::from_center_size(pos2(rect.left() + style::ICON / 2.0, rect.center().y - cap), vec2(style::ICON, style::ICON));
        let start = mark.right() + t.space_8;
        if ui.is_rect_visible(rect) {
            match i.cmp(&current) {
                std::cmp::Ordering::Less => checks::paint_check_glyph(ui.painter(), mark, false, t.form_success),
                std::cmp::Ordering::Equal => Spinner::new().color(t.accent).paint_at(ui, mark.shrink(1.0)),
                std::cmp::Ordering::Greater => {
                    ui.painter().circle_stroke(mark.center(), mark.width() / 4.0, Stroke::new(style::LINE, t.form_dim));
                }
            }
            let words = Rect::from_min_max(pos2(start, rect.top()), rect.max);
            let galley = widget::line(ui, label, font, ink, words.width());
            let used = galley.size().x;
            widget::paint_left(ui.painter(), words, galley, ink);
            if let Some(detail) = detail.filter(|_| i == current) {
                let galley = widget::unwrapped(ui, detail, FontId::proportional(t.font_small), t.form_dim);
                let left = rect.right() - galley.size().x;
                if left >= start + used + t.space_8 {
                    widget::paint_left(ui.painter(), Rect::from_min_max(pos2(left, rect.top()), rect.max), galley, t.form_dim);
                }
            }
        }
        rect_named(ui, &format!("dialog:step:{key}:{i}:{state}"), rect);
        rect_named(ui, &format!("dialog:step_mark:{key}:{i}"), mark);
    }
}

/// A line that says something is finished, ticked when it is.
pub fn completion_text(ui: &mut Ui, label: &str, complete: bool) -> Response {
    let t = Tokens::get();
    let lead = style::ICON + style::ICON_GAP;
    let room = (widget::available(ui) - lead).max(0.0);
    let galley = widget::line(ui, label, FontId::proportional(t.font_label), t.form_ink, room);
    let cut = galley.elided;
    let (rect, response) = ui.allocate_exact_size(vec2(lead + galley.size().x, row_height()), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Label, enabled, complete, label));
    if ui.is_rect_visible(rect) {
        if complete {
            let mark = Rect::from_min_size(pos2(rect.left(), rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
            checks::paint_check_glyph(ui.painter(), mark, false, t.form_success);
        }
        widget::paint_left(ui.painter(), Rect::from_min_max(pos2(rect.left() + lead, rect.top()), rect.max), galley, t.form_ink);
    }
    if cut { response.on_backed_text(label.to_owned()) } else { response }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warning,
    Error,
}

impl CheckStatus {
    /// The mark that says it without colour.
    pub fn text_marker(self) -> &'static str {
        match self {
            Self::Ok => "✓",
            Self::Warning => "!",
            Self::Error => "×",
        }
    }
}

/// The result of one check: its mark and what was checked.
pub fn check_status_line(ui: &mut Ui, key: &str, label: &str, status: CheckStatus) -> Response {
    let t = Tokens::get();
    let ink = match status {
        CheckStatus::Ok => t.form_success,
        CheckStatus::Warning => t.warning,
        CheckStatus::Error => t.form_error,
    };
    let lead = style::ICON + style::ICON_GAP;
    let width = widget::available(ui);
    let galley = widget::wrapped(ui, label, FontId::proportional(t.font_label), t.form_ink, (width - lead).max(0.0));
    let height = (galley.size().y + t.space_4).max(row_height());
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let enabled = ui.is_enabled();
    let spoken = format!("{} {label}", status.text_marker());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, &spoken));
    if ui.is_rect_visible(rect) {
        let y = rect.center().y - galley.size().y / 2.0;
        let mark = widget::unwrapped(ui, status.text_marker(), type_face::bold(t.font_label), ink);
        ui.painter().galley(pos2(rect.left() + (style::ICON - mark.size().x) / 2.0, y), mark, ink);
        ui.painter().galley(pos2(rect.left() + lead, y), galley, t.form_ink);
    }
    rect_named(ui, key, rect);
    response
}

/// [`check_status_line`] for a check that either passes or warns.
pub fn check_line(ui: &mut Ui, key: &str, label: &str, warning: bool) -> Response {
    check_status_line(ui, key, label, if warning { CheckStatus::Warning } else { CheckStatus::Ok })
}

/// A running task on one line. Returns the response of the cancel button.
pub fn progress_action(ui: &mut Ui, key: &str, name: &str, status: &str, fraction: f32, cancel: &str) -> Response {
    let t = Tokens::get();
    let fraction = share(fraction);
    let width = widget::available(ui);
    let font = FontId::proportional(t.font_label);
    let small = FontId::proportional(t.font_small);
    let status_galley = widget::unwrapped(ui, status, small, t.form_dim);
    let cancel_galley = widget::unwrapped(ui, cancel, type_face::medium(t.font_button), t.form_ink);
    let button_width = cancel_galley.size().x.ceil() + 2.0 * t.space_10;
    let gap = t.space_8;
    let rest = (width - status_galley.size().x - button_width - 3.0 * gap).max(0.0);
    let wanted = widget::unwrapped(ui, name, font.clone(), t.form_ink).size().x.ceil();
    let bar_width = (rest - wanted).clamp(2.0 * t.space_24, 6.0 * t.space_24).min(rest);
    let name_width = (rest - bar_width).max(0.0);

    let (row, _) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
    let name_rect = Rect::from_min_size(row.min, vec2(name_width, row.height()));
    let bar_rect = Rect::from_min_size(pos2(name_rect.right() + gap, row.center().y - t.space_2), vec2(bar_width, t.space_4));
    let button = Rect::from_min_size(pos2(row.right() - button_width, row.top()), vec2(button_width, row.height()));
    let status_rect = Rect::from_min_max(pos2(bar_rect.right() + gap, row.top()), pos2(button.left() - gap, row.bottom()));

    let galley = widget::line(ui, name, font, t.form_ink, name_width);
    let cut = galley.elided;
    let id: Id = ui.make_persistent_id(("progress", key));
    if ui.is_rect_visible(row) {
        widget::paint_left(ui.painter(), name_rect, galley, t.form_ink);
        bar(ui, bar_rect, fraction);
        widget::paint_left(ui.painter(), status_rect, status_galley, t.form_dim);
    }
    let shown = ui.interact(name_rect, id.with("name"), Sense::hover());
    if cut {
        shown.on_backed_text(name.to_owned());
    }
    let progress = ui.interact(bar_rect, id.with("bar"), Sense::hover());
    percent_info(&progress, ui.is_enabled(), fraction, name);
    let response = widget::hand(ui.interact(button, id.with("cancel"), Sense::click()));
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, cancel));
    if ui.is_rect_visible(button) {
        let ink = paint_button(ui, button, &response, Tone::Normal);
        let galley = widget::line(ui, cancel, type_face::medium(t.font_button), ink, button.width());
        widget::paint_centred(ui.painter(), button, galley, ink);
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:progress:{key}"), row);
        publish_rect(&format!("{key}:name"), name_rect);
        publish_rect(&format!("{key}:cancel"), button);
        publish_count(&format!("{key}:name:cut"), f64::from(u8::from(cut)));
    }
    response
}

/// The words of a tooltip that has a heading, a problem and more to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusTip {
    pub head: String,
    pub error: Option<String>,
    pub warning: Option<String>,
    pub tail: String,
}

impl StatusTip {
    fn parts(&self) -> [&str; 4] {
        [&self.head, self.error.as_deref().unwrap_or(""), self.warning.as_deref().unwrap_or(""), &self.tail]
    }

    /// Everything, one part per line.
    pub fn plain(&self) -> String {
        self.parts().into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
    }

    pub fn show(&self, ui: &mut Ui) {
        let t = Tokens::get();
        let width = ui.spacing().tooltip_width;
        ui.set_max_width(width);
        let [head, error, warning, tail] = self.parts();
        for (part, ink) in [(head, t.form_ink), (error, t.error), (warning, t.warning), (tail, t.form_dim)] {
            if !part.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(part).color(ink)).wrap());
            }
        }
    }
}
