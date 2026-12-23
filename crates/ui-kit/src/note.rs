//! Text of a form: notes, reports, cells of a table, and rows that name something.
use crate::metrics::{dimension, row_height};
use crate::settings_search as search;
use crate::{BackingTooltipExt as _, Container, paint_text, type_face};
use egui::{
    Align, Color32, FontId, Frame, Galley, Label, Layout, Margin, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, vec2,
};
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

/// What a text of a form is. The ones with a name are found by it (`dialog:note:<name>`).
#[derive(Clone, Copy)]
pub enum Text<'a> {
    Hint(&'a str),
    Note(&'a str),
    MonoNote(&'a str),
    /// A result, which may be an error.
    Report(&'a str, bool),
    Error(&'a str),
    Heading(&'a str),
    Inline,
    Cell,
    /// The name in a table, in bold or not.
    NameCell(bool),
    SelectedNameCell,
    MonoCell,
    /// A value in a table, which may be an error.
    Value(&'a str, bool),
}

/// How a text takes its room.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// One row of a table, cut to its cell.
    Cell,
    /// A paragraph across the form, with this much above and below.
    Paragraph(u8),
    /// A paragraph on a tinted card.
    Card,
    /// A line as long as its words.
    Line,
    Wrapped,
}

impl Text<'_> {
    fn shape(self) -> Shape {
        match self {
            Self::Cell | Self::NameCell(_) | Self::SelectedNameCell | Self::MonoCell | Self::Value(..) => Shape::Cell,
            Self::Hint(_) => Shape::Paragraph(0),
            Self::Note(_) | Self::MonoNote(_) => Shape::Paragraph(Tokens::get().space_4 as u8),
            Self::Error(_) => Shape::Card,
            Self::Inline => Shape::Line,
            Self::Report(..) | Self::Heading(_) => Shape::Wrapped,
        }
    }

    fn ink(self, ui: &Ui) -> Color32 {
        let t = Tokens::get();
        match self {
            Self::Error(_) | Self::Report(_, true) | Self::Value(_, true) => t.form_error,
            Self::Hint(_) | Self::Note(_) | Self::MonoNote(_) => t.form_dim,
            Self::Inline if crate::catalog::in_catalog(ui) => t.form_dim,
            Self::SelectedNameCell => t.selected_ink,
            _ => t.form_ink,
        }
    }

    fn font(self, ui: &Ui) -> FontId {
        let t = Tokens::get();
        match self {
            Self::Heading(_) => type_face::semibold(t.font_button),
            Self::NameCell(true) | Self::SelectedNameCell => type_face::semibold(t.font_label),
            Self::NameCell(false) => type_face::medium(t.font_label),
            Self::Inline if crate::catalog::in_catalog(ui) => type_face::semibold(t.font_small),
            Self::MonoCell | Self::Value(..) => FontId::monospace(t.font_body),
            Self::MonoNote(_) => FontId::monospace(t.font_small),
            Self::Note(_) => FontId::proportional(t.font_small),
            Self::Hint(_) | Self::Error(_) => FontId::proportional(t.font_body),
            Self::Report(..) | Self::Inline | Self::Cell => FontId::proportional(t.font_label),
        }
    }

    /// The handle of `text`, without its prefix.
    fn handle(self, text: &str) -> String {
        match self {
            Self::Hint(key) => format!("hint:{key}"),
            Self::Note(key) | Self::MonoNote(key) => format!("note:{key}"),
            Self::Report(key, _) | Self::Value(key, _) | Self::Error(key) | Self::Heading(key) => format!("report:{key}"),
            Self::Inline => format!("inline:{text}"),
            Self::Cell | Self::MonoCell | Self::NameCell(_) | Self::SelectedNameCell => format!("cell:{text}"),
        }
    }
}

/// Text that can only be read.
pub fn text(ui: &mut Ui, text: &str, style: Text<'_>) -> Response {
    shown(ui, text, style, None)
}

/// The name of something in a table, with what a click on it does as its tooltip.
pub fn name_cell_with_hint(ui: &mut Ui, name: &str, strong: bool, hint: &str) -> Response {
    shown(ui, name, Text::NameCell(strong), Some(hint))
}

/// A value in a table that a click copies (#12218). `name` says what it is to assistive tools.
/// Returns whether it was copied.
pub fn copy_cell(ui: &mut Ui, value: &str, name: &str, mono: bool, hint: &str) -> bool {
    let style = if mono { Text::MonoCell } else { Text::Cell };
    let response = shown(ui, value, style, Some(hint));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    if response.has_focus() {
        let t = Tokens::get();
        ui.painter().rect_stroke(response.rect, t.control_radius, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
    }
    if response.clicked() {
        ui.copy_text(value.to_owned());
    }
    response.clicked()
}

fn shown(ui: &mut Ui, text: &str, style: Text<'_>, hint: Option<&str>) -> Response {
    let heading = matches!(style, Text::Heading(_));
    if search::querying(ui) && !found(ui, text, heading) {
        return search::hidden_response(ui);
    }
    let (ink, font) = (style.ink(ui), style.font(ui));
    let response = match style.shape() {
        Shape::Cell => cell(ui, text, font, ink, matches!(style, Text::Value(..)), hint),
        Shape::Paragraph(margin) => paragraph(ui, text, font, ink, f32::from(margin)),
        Shape::Card => card(ui, RichText::new(text).font(font).color(ink)),
        Shape::Line => ui.add(Label::new(RichText::new(text).font(font).color(ink)).truncate()),
        Shape::Wrapped => ui.add(Label::new(RichText::new(text).font(font).color(ink)).wrap()),
    };
    let response = if matches!(style, Text::Hint(_)) { response.backing_on_hover_text(text) } else { response };
    let handle = format!("dialog:{}", style.handle(text));
    publish_rect(&handle, response.rect);
    if heading {
        search::remember(ui, text, response.rect);
        search::follow(ui, text, response.rect);
    }
    if !matches!(style, Text::Note(_) | Text::MonoNote(_)) {
        publish_handle(&handle, response.rect.center());
    }
    response
}

/// Whether a search of the Preferences leaves `text` in sight. A heading it finds shows all that
/// comes under it.
fn found(ui: &mut Ui, text: &str, heading: bool) -> bool {
    let hit = search::texts_hit(ui, &[text]);
    if heading {
        search::set_heading_open(ui, hit);
    }
    if !hit && search::suppress_chrome(ui) {
        return false;
    }
    if hit && (heading || !search::shows_all(ui)) {
        search::reveal(ui);
    }
    true
}

fn cell(ui: &mut Ui, text: &str, font: FontId, ink: Color32, inert: bool, hint: Option<&str>) -> Response {
    let sense = if inert { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height()), sense);
    paint_text(ui, rect, text, font.clone(), ink, false);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), text));
    let Some(hint) = hint else { return response.backing_on_hover_text(text) };
    // The whole text is worth repeating only where the cell cuts it.
    let cut = ui.painter().layout_no_wrap(text.to_owned(), font, ink).size().x > rect.width();
    if cut { response.backing_on_hover_text(format!("{text}\n{hint}")) } else { response.backing_on_hover_text(hint) }
}

fn lines(ui: &Ui, text: &str, font: FontId, ink: Color32) -> Arc<Galley> {
    ui.painter().layout(text.to_owned(), font, ink, dimension(ui.available_width()))
}

fn paragraph(ui: &mut Ui, text: &str, font: FontId, ink: Color32, margin: f32) -> Response {
    let words = lines(ui, text, font, ink);
    let size = vec2(dimension(ui.available_width()), words.size().y + 2.0 * margin);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().galley(rect.min + vec2(0.0, margin), words, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), text));
    response
}

fn card(ui: &mut Ui, text: RichText) -> Response {
    let t = Tokens::get();
    let margin = Margin::symmetric(t.form_inset as i8, t.space_6 as i8);
    let frame = Frame::NONE.fill(t.form_error_fill).corner_radius(t.control_radius).inner_margin(margin);
    let words = |ui: &mut Ui| {
        ui.set_min_width(dimension(ui.available_width()));
        ui.add(Label::new(text).wrap())
    };
    Container::show_backing(ui, frame, words).inner
}

/// The height a [`Text::Note`] takes.
#[cfg(any(test, feature = "test-support"))]
pub fn note_height(ui: &Ui, text: &str) -> f32 {
    let t = Tokens::get();
    lines(ui, text, FontId::proportional(t.font_small), t.form_dim).size().y + 2.0 * t.space_4
}

/// A long text to read, such as a licence. Only the lines in sight are laid out, and one that
/// does not fit is whole in its tooltip.
pub fn text_lines(ui: &mut Ui, id: &str, text: &str) {
    let t = Tokens::get();
    let font = FontId::monospace(t.font_small);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    let lines: Vec<&str> = text.lines().collect();
    let list = ScrollArea::vertical().id_salt(id).max_height(15.0 * t.control_height);
    let shown = list.show_rows(ui, height, lines.len(), |ui, seen| {
        for line in lines.iter().take(seen.end).skip(seen.start) {
            let words = RichText::new(*line).font(font.clone()).color(t.form_ink);
            let _ = ui.add(Label::new(words).truncate()).backing_on_hover_text(*line);
        }
    });
    publish_rect(&format!("dialog:lines:{id}"), shown.inner_rect);
}

/// Something picked, with a button to take it out. The button's response is hovered while the
/// pointer is anywhere on the row, which lights the thing up in the view (#3683).
pub fn list_row(ui: &mut Ui, key: &str, text: &str) -> Response {
    let t = Tokens::get();
    let height = row_height();
    let (rect, row) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    let (words, button) = rect.split_left_right_at_x((rect.right() - height).max(rect.left()));
    let words = words.with_max_x((words.right() - t.space_8).max(words.left()));
    paint_text(ui, words, text, FontId::proportional(t.font_label), t.form_ink, false);
    let remove = ui.push_id(key, |ui| crate::icon_button_at(ui, button, "close", "Remove")).inner;
    publish_rect(&format!("dialog:list:{key}"), rect);
    publish_handle(&format!("dialog:list:{key}:remove"), button.center());
    remove.union(row)
}

/// Something that can be turned off, with what it does under its name and its actions at the end.
/// Returns whether it was turned on or off.
pub fn summary_row(ui: &mut Ui, name: &str, summary: &str, enabled: &mut bool, actions_width: f32, actions: impl FnOnce(&mut Ui)) -> bool {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height() + t.space_16), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_lg, t.control_fill);
    let inside = |from: f32, to: f32| Rect::from_x_y_ranges(from..=to.max(from), rect.y_range());
    let check = inside(rect.left() + t.space_6, rect.left() + t.space_6 + t.space_24);
    let tail = inside((rect.right() - dimension(actions_width) - t.space_6).max(check.right()), rect.right());
    let words = inside(check.right() + t.space_4, tail.left() - t.space_8);
    let row = Layout::left_to_right(Align::Center);
    let changed = ui
        .scope_builder(UiBuilder::new().max_rect(check).layout(row), |ui| {
            crate::checkbox(ui, "", enabled).backing_on_hover_text(tr_label("Enable rule")).changed()
        })
        .inner;
    let (title, detail) = words.split_top_bottom_at_fraction(0.5);
    paint_text(ui, title, name, type_face::semibold(t.font_label), t.form_ink, false);
    paint_text(ui, detail, summary, FontId::proportional(t.font_small), t.form_dim, false);
    let about = ui.interact(words, ui.scope_id().with("summary"), Sense::hover()).backing_on_hover_text(summary);
    about.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), format!("{name}: {summary}")));
    publish_rect(&format!("dialog:inline:{name}"), title);
    publish_rect("dialog:report:rule_report", detail);
    ui.scope_builder(UiBuilder::new().max_rect(tail).layout(row), actions);
    changed
}
