//! How things are going: progress, the steps of a job, checks, and the state of a sketch.
use crate::BackingTooltipExt as _;
use crate::checks::paint_check_glyph;
use crate::metrics::{dimension, row_height};
use crate::type_face::{self, RichTextExt as _};
use crate::{Text, paint_text, text};
use egui::{
    Align, Align2, Color32, FontId, Frame, Galley, Label, Layout, Margin, Painter, Pos2, Rect, Response, RichText, Role, Sense, Shape, Stroke,
    TextWrapMode, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::cmp::Ordering;
use std::f32::consts::TAU;
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};

fn share(fraction: f32) -> f32 {
    if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 }
}

/// A bar filled up to `fraction` in `ink`.
fn meter(ui: &mut Ui, fraction: f32, ink: Color32) -> Response {
    let t = Tokens::get();
    let (bar, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_6), Sense::hover());
    ui.painter().rect_filled(bar, t.space_3, t.dialog_rule);
    if fraction > 0.0 {
        let (done, _) = bar.split_left_right_at_fraction(fraction);
        ui.painter().rect_filled(done, t.space_3, ink);
    }
    response
}

/// What a card says of its subject.
pub struct StatusHeader<'a> {
    pub icon: &'a str,
    pub text: &'a str,
    pub complete: bool,
    /// How much of it is done, from 0 to 1.
    pub fraction: f32,
}

/// The head of a card about something with a state: its name, the state and a bar.
pub fn status_header(ui: &mut Ui, key: &str, name: &str, status: StatusHeader<'_>) -> Response {
    let t = Tokens::get();
    let done = share(status.fraction);
    let inset = Margin::symmetric(t.space_10 as i8, t.space_8 as i8);
    let shown = Frame::NONE.inner_margin(inset).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(t.space_4);
        ui.spacing_mut().interact_size.y = t.form_icon_size;
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(t.form_icon_size), Sense::hover());
            crate::icons::paint_icon(ui.painter(), icon, status.icon, f32::from(t.icon.a()) / 255.0);
            let name_label = Label::new(RichText::new(name).semibold().size(t.font_label)).truncate();
            ui.add(name_label).backing_on_hover_text(name);
        });
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(t.space_10), Sense::hover());
            let ink = if status.complete { t.form_ink } else { t.form_primary };
            ui.painter().circle_filled(dot.center(), dot.width() / 2.0, ink);
            ui.add(Label::new(RichText::new(status.text).size(t.font_label).color(t.form_dim)).wrap());
        });
        let bar = meter(ui, done, t.form_ink).rect;
        publish_rect(&format!("{key}:meter"), bar);
        publish_count(&format!("{key}:constrained_fraction"), f64::from(done));
    });
    t.secondary_hline(ui.painter(), ui.max_rect().x_range(), ui.cursor().top(), t.dialog_rule);
    publish_target(&format!("{key}:status_header"), shown.response.rect);
    shown.response
}

/// How much of a job is done.
pub fn progress(ui: &mut Ui, key: &str, fraction: f32) -> Response {
    let done = share(fraction);
    let response = meter(ui, done, Tokens::get().form_primary);
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, ui.is_enabled(), format!("{:.0}%", done * 100.0)));
    publish_rect(&format!("dialog:progress:{key}"), response.rect);
    response
}

/// The steps of a job: done, under way or to come. `detail` says how far the current one is.
pub fn steps(ui: &mut Ui, key: &str, labels: &[&str], current: usize, detail: Option<&str>) {
    for (index, label) in labels.iter().enumerate() {
        let state = index.cmp(&current);
        let detail = detail.filter(|_| state == Ordering::Equal);
        let (row, mark) = step(ui, label, state, detail);
        let name = match state {
            Ordering::Less => "done",
            Ordering::Equal => "current",
            Ordering::Greater => "next",
        };
        publish_rect(&format!("dialog:step:{key}:{index}:{name}"), row);
        publish_rect(&format!("dialog:step_mark:{key}:{index}"), mark);
    }
}

/// Draws a step. Returns its row and its mark.
fn step(ui: &mut Ui, label: &str, state: Ordering, detail: Option<&str>) -> (Rect, Rect) {
    let t = Tokens::get();
    let plain = FontId::proportional(t.font_label);
    let (font, ink) = match state {
        Ordering::Less => (plain.clone(), t.form_ink),
        Ordering::Equal => (type_face::semibold(t.font_label), t.form_ink),
        Ordering::Greater => (plain.clone(), t.form_dim),
    };
    let (row, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height()), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), label));
    let side = t.font_label;
    let mut words = row.with_min_x((row.left() + side + t.space_8).min(row.right()));
    if let Some(detail) = detail {
        let width = ui.painter().layout_no_wrap(detail.to_owned(), plain.clone(), t.form_dim).size().x;
        // Without room for both, the name of the step matters more.
        if width + 2.0 * t.space_8 < words.width() {
            let (name, tail) = words.split_left_right_at_x(words.right() - width);
            paint_text(ui, tail.expand2(vec2(1.0, 0.0)), detail, plain, t.form_dim, false);
            words = name.with_max_x(name.right() - t.space_8);
        }
    }
    let middle = capitals(ui, label, &font).map_or(row.center().y, |offset| {
        let line = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), ink).size().y;
        crate::text::on_pixel(ui, row.center().y - line / 2.0) + offset
    });
    paint_text(ui, words, label, font, ink, false);
    let mark = Rect::from_center_size(pos2(row.left() + side / 2.0, middle), Vec2::splat(side));
    match state {
        Ordering::Less => paint_check_glyph(ui.painter(), mark, false, ink),
        Ordering::Equal => spinning(ui, mark.shrink(t.space_3)),
        Ordering::Greater => {
            ui.painter().circle_stroke(mark.center(), side / 2.0 - t.space_3, Stroke::new(1.0, ink));
        }
    }
    (row, mark)
}

/// How far below the top of a line of `text` the middle of its first letter is, where a mark
/// beside it looks centred.
fn capitals(ui: &Ui, text: &str, font: &FontId) -> Option<f32> {
    let line: Arc<Galley> = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let row = line.rows.first()?;
    let first = row.row.glyphs.first()?;
    Some(row.pos.y + first.pos.y + first.uv_rect.offset.y + first.uv_rect.size.y / 2.0)
}

/// Three quarters of a ring, turning.
fn spinning(ui: &Ui, area: Rect) {
    const SIDES: usize = 24;
    let t = Tokens::get();
    let turn = ui.input(|input| input.time * 0.8).fract() as f32;
    let point = |side: usize| area.center() + area.height() / 2.0 * Vec2::angled(TAU * (turn + 0.75 * side as f32 / SIDES as f32));
    let ring: Vec<Pos2> = (0..=SIDES).map(point).collect();
    ui.painter().add(Shape::line(ring, Stroke::new(t.space_2, t.form_primary)));
    ui.ctx().request_repaint();
}

/// A result in a strip, with a tick once it is complete.
pub fn completion_text(ui: &mut Ui, label: &str, complete: bool) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_small);
    let ink = if complete { t.form_ink } else { t.form_dim };
    let words = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), ink).size().x;
    let tick = if complete { t.space_14 } else { 0.0 };
    let gap = if complete { t.space_4 } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(tick + gap + words, t.control_height), Sense::hover());
    if complete {
        let mark = Rect::from_center_size(pos2(rect.left() + tick / 2.0, rect.center().y), Vec2::splat(tick));
        paint_check_glyph(ui.painter(), mark, false, t.form_success);
    }
    paint_text(ui, rect.with_min_x(rect.left() + tick + gap), label, font, ink, false);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), label));
    response
}

/// The result of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warning,
    Error,
}

impl CheckStatus {
    /// Its mark in a report copied as text.
    pub fn text_marker(self) -> &'static str {
        match self {
            Self::Ok => "✓",
            Self::Warning => "!",
            Self::Error => "×",
        }
    }

    fn paint(self, painter: &Painter, area: Rect) {
        let t = Tokens::get();
        let ink = match self {
            Self::Ok => return paint_check_glyph(painter, area, false, t.form_success),
            Self::Warning => t.warning,
            Self::Error => t.form_error,
        };
        painter.text(area.center(), Align2::CENTER_CENTER, self.text_marker(), FontId::proportional(t.font_subtitle), ink);
    }
}

/// A line of a report for something that is right or deserves a look.
pub fn check_line(ui: &mut Ui, key: &str, label: &str, warning: bool) -> Response {
    let status = if warning { CheckStatus::Warning } else { CheckStatus::Ok };
    check_status_line(ui, key, label, status)
}

/// A line of a report with its result.
pub fn check_status_line(ui: &mut Ui, key: &str, label: &str, status: CheckStatus) -> Response {
    let line = |ui: &mut Ui| {
        let (mark, _) = ui.allocate_exact_size(Vec2::splat(Tokens::get().form_icon_size), Sense::hover());
        status.paint(ui.painter(), mark);
        text(ui, label, Text::Report(key, false));
    };
    let response = ui.horizontal(line).response;
    publish_rect(key, response.rect);
    response
}

/// A job in one line: its name, its state, a bar and Cancel, whose response is returned. When
/// the line is short the name is cut first and the bar narrows after it; the state and Cancel
/// are always whole.
pub fn progress_action(ui: &mut Ui, key: &str, name: &str, status: &str, fraction: f32, cancel: &str) -> Response {
    let t = Tokens::get();
    let width_of = |ui: &Ui, text: &str| {
        let font = FontId::proportional(t.font_label);
        ui.painter().layout_no_wrap(text.to_owned(), font, t.form_ink).size().x.ceil()
    };
    let line = |ui: &mut Ui| {
        let whole = width_of(ui, name);
        let state = width_of(ui, status);
        let button = width_of(ui, cancel) + 2.0 * ui.spacing().button_padding.x;
        let (longest, shortest) = (6.0 * t.space_24, 2.0 * t.space_24);
        let room = dimension(ui.available_width() - state - button - 3.0 * ui.spacing().item_spacing.x);
        let given = whole.min((room - longest).max(t.space_24));
        let bar = (room - given).min(longest).max(shortest);

        let shown = within(ui, given, |ui| text(ui, name, Text::Inline));
        publish_rect(&format!("{key}:name"), shown.rect);
        publish_count(&format!("{key}:name:cut"), f64::from(u8::from(whole > given + 0.5)));
        within(ui, state, |ui| text(ui, status, Text::Inline));
        within(ui, bar, |ui| progress(ui, key, fraction));
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        let response = crate::button(ui, cancel, crate::Button::Normal);
        publish_rect(&format!("{key}:cancel"), response.rect);
        response
    };
    ui.horizontal(line).inner
}

/// A part of a line, `width` wide.
fn within(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let size = vec2(width, Tokens::get().control_height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), add).inner
}

/// What the mark of a feature says in its tooltip, wherever the mark is. Empty parts are left
/// out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusTip {
    /// The feature: its name and kind.
    pub head: String,
    pub error: Option<String>,
    pub warning: Option<String>,
    /// What comes after the message: how long it took, a hint.
    pub tail: String,
}

impl StatusTip {
    /// The parts to show, in order.
    fn parts(&self) -> [&str; 4] {
        [&self.head, self.error.as_deref().unwrap_or(""), self.warning.as_deref().unwrap_or(""), &self.tail]
    }

    /// All of it as text, for a copy and for assistive tools.
    pub fn plain(&self) -> String {
        self.parts().into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// Draws it, no wider than a tooltip. Only the error is in the colour of errors.
    pub fn show(&self, ui: &mut Ui) {
        ui.set_max_width(ui.spacing().tooltip_width);
        let ink = Tokens::get().error;
        for (index, part) in self.parts().into_iter().enumerate().filter(|(_, part)| !part.is_empty()) {
            let words = RichText::new(part);
            let words = if index == 1 { words.color(ink) } else { words };
            ui.add(Label::new(words).wrap());
        }
    }
}
