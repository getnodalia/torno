//! Forms: a column of labels and a column of controls.
//!
//! [`scope`] gives the widgets inside it the look of a form and shares one label column among its
//! rows. A row marks its control with its label, through the UI stack, so that a control knows
//! its name (for assistive tools and handles) without being told.
use crate::metrics::{dimension, indented_label, label_column, label_gap, row_height};
use crate::settings_search as search;
use crate::{BackingTooltipExt as _, fields, paint_text};
use egui::{
    Align, Color32, FontId, Id, Label, Layout, Painter, Rect, Response, RichText, Role, Sense, Stroke, TextStyle, Ui, UiBuilder, UiStackInfo,
    WidgetInfo, pos2, vec2,
};
use torno_theme::{Tokens, contrast_ratio};
use torno_ui_registry::{publish_handle, publish_rect, publish_target};
use torno_ui_text::tr_label;

/// The tags a form leaves in the UI stack.
pub(super) const FORM: &str = "torno_form";
pub(super) const LABEL: &str = "torno_form_label";
pub(super) const FIXED_LABEL: &str = "torno_form_label_width";
pub(super) const GROW_LABEL: &str = "torno_form_label_grow";

fn at(rect: Rect) -> UiBuilder {
    UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center))
}

fn named(label: &str) -> UiStackInfo {
    UiStackInfo::default().with_tag_value(LABEL, label.to_owned())
}

/// The look and the label column of a form for everything drawn in `add`.
pub fn scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    form(ui, UiStackInfo::default(), add)
}

/// [`scope`] in a card that widens for its longest label (#10620). What the labels need beyond
/// the usual column is left under `key` for the card, which reads it the next time it opens.
pub fn scope_grow<R>(ui: &mut Ui, key: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    form(ui, UiStackInfo::default().with_tag_value(GROW_LABEL, key), add)
}

fn form<R>(ui: &mut Ui, tags: UiStackInfo, add: impl FnOnce(&mut Ui) -> R) -> R {
    let dressed = |ui: &mut Ui| {
        dress(ui);
        add(ui)
    };
    ui.scope_builder(UiBuilder::new().ui_stack_info(tags.with_tag(FORM)), dressed).inner
}

/// Gives egui's own widgets the sizes and colours of a form.
fn dress(ui: &mut Ui) {
    let t = Tokens::get();
    let style = ui.style_mut();
    style.wrap_mode = Some(egui::TextWrapMode::Truncate);
    let fonts = [
        (TextStyle::Body, FontId::proportional(t.font_label)),
        (TextStyle::Button, FontId::proportional(t.font_label)),
        (TextStyle::Monospace, FontId::monospace(t.font_body)),
    ];
    style.text_styles.extend(fonts);
    style.spacing.item_spacing = vec2(t.space_4, t.form_gap_y);
    style.spacing.button_padding = vec2(t.space_8, t.space_4);
    style.spacing.interact_size.y = row_height();
    let visuals = &mut style.visuals;
    visuals.weak_text_color = Some(t.form_dim);
    visuals.selection.bg_fill = t.selected_bg;
    visuals.selection.stroke = Stroke::new(1.0, selection_ink(&t));
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = t.tertiary_border(t.dialog_rule);
    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        (state.bg_fill, state.weak_bg_fill) = (t.control_fill, t.control_fill);
        state.bg_stroke = t.control_border_stroke(t.control_border);
        state.fg_stroke.color = t.form_ink;
        state.corner_radius = t.control_radius.into();
        state.expansion = 0.0;
    }
}

/// A form whose labels have a width of the caller's, for settings in columns.
pub fn settings_form<R>(ui: &mut Ui, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tags = UiStackInfo::default().with_tag_value(FIXED_LABEL, dimension(label_width));
    ui.scope_builder(UiBuilder::new().ui_stack_info(tags), add).inner
}

/// The ink of selected text and of a focused field: the form's own colour, or the ink for
/// selections in a theme whose colour is the selection's fill (#11804).
pub fn selection_ink(t: &Tokens) -> Color32 {
    // Below this the two are one colour to the eye.
    const TOLD_APART: f64 = 1.5;
    if contrast_ratio(t.form_primary, t.selected_bg) < TOLD_APART { t.selected_ink } else { t.form_primary }
}

/// `preferred` where it can be read on `fill`, with a contrast of `floor` or more (4.5 for text, 3
/// for icons and bold words); otherwise the better of the theme's inks.
pub fn ink_on(t: &Tokens, fill: Color32, preferred: Color32, floor: f64) -> Color32 {
    let contrast = |ink| contrast_ratio(ink, fill);
    if contrast(preferred) >= floor {
        preferred
    } else if contrast(t.selected_ink) < contrast(t.form_ink) {
        t.form_ink
    } else {
        t.selected_ink
    }
}

/// The label of the row a control is in, or nothing.
pub fn label(ui: &Ui) -> &str {
    ui.stack().iter().find_map(|level| level.tags().get_downcast::<String>(LABEL)).map_or("", String::as_str)
}

/// Gives a control inside a row a name of its own.
pub fn named_control<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().id_salt(label).ui_stack_info(named(label)), add).inner
}

/// What every control does once drawn: its bevel in the themes with one, its name and handles.
pub(super) fn publish(ui: &Ui, response: &Response, kind: Role) {
    let t = Tokens::get();
    match kind {
        Role::TextInput => {
            t.input_bevel(ui, response);
            if response.has_focus() {
                search::note_key_sink(ui.ctx());
            }
        }
        Role::Button | Role::ComboBox => t.button_bevel(ui, response, false),
        _ => {}
    }
    let name = tr_label(label(ui));
    response.widget_info(|| WidgetInfo::labeled(kind, ui.is_enabled(), name));
    publish_geometry(ui, response);
}

/// The handles of a control, for one that names itself.
pub(super) fn publish_geometry(ui: &Ui, response: &Response) {
    let label = label(ui);
    publish_rect(&format!("dialog:widget:{label}"), response.rect);
    // Only what shows can be clicked: under the foot of its card is another button.
    let seen = response.rect.intersect(ui.clip_rect());
    if seen.is_positive() {
        publish_handle(&format!("dialog:{label}"), seen.center());
    }
}

/// A label and its control.
pub fn row<R>(ui: &mut Ui, text: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    sized_row(ui, text, row_height(), control)
}

/// [`row`] with a height of the caller's.
pub fn sized_row<R>(ui: &mut Ui, text: &str, height: f32, control: impl FnOnce(&mut Ui) -> R) -> R {
    Row { text, height, scrub: false }.show(ui, |ui, _| control(ui))
}

struct Row<'a> {
    text: &'a str,
    height: f32,
    /// Its label can be dragged to change the value.
    scrub: bool,
}

impl Row<'_> {
    /// Shows it, unless a search of the Preferences hides it. The control gets the drag of the
    /// label, when there is one.
    fn show<R>(&self, ui: &mut Ui, control: impl FnOnce(&mut Ui, Option<&Response>) -> R) -> R {
        if !search::querying(ui) {
            return self.draw(ui, control);
        }
        // Without a label, the words to look for are the ones in the control (#9265).
        let nameless = self.text.is_empty();
        if nameless {
            search::set_unlabelled_control(ui)
        } else {
            search::set_control(ui, self.text)
        }
        if search::visible(ui, &[self.text]) {
            search::push_passthrough(ui);
            let inner = self.draw(ui, control);
            search::pop_passthrough(ui);
            return inner;
        }
        if nameless {
            search::push_unlabelled(ui);
        }
        let inner = search::run_hidden(ui, self.text, |ui| control(ui, None));
        if nameless {
            search::pop_unlabelled(ui);
        }
        search::recheck(ui, &[self.text]);
        inner
    }

    fn draw<R>(&self, ui: &mut Ui, control: impl FnOnce(&mut Ui, Option<&Response>) -> R) -> R {
        let width = dimension(ui.available_width());
        let (rect, _) = ui.allocate_exact_size(vec2(width, self.height), Sense::hover());
        search::remember(ui, self.text, rect);
        search::follow(ui, self.text, rect);
        let column = label_column(ui, self.text, width);
        let gap = if column > 0.0 { label_gap(ui, width) } else { 0.0 };
        let caption = Rect::from_min_size(rect.min, vec2(column, rect.height()));
        let place = Rect::from_min_max(pos2((caption.right() + gap).min(rect.right()), rect.top()), rect.max);
        // The label is drawn first, so that the drag is over it and leaves the help icon alone.
        let words = if column > 0.0 { self.caption(ui, caption) } else { caption };
        let id = ui.scope_id().with(("form_row_drag", self.text));
        let drag = (self.scrub && words.width() > 0.0).then(|| ui.interact(words, id, Sense::drag()));
        let inner = ui
            .scope_builder(at(place).id_salt(self.text).ui_stack_info(named(self.text)), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(place));
                ui.spacing_mut().text_edit_width = place.width();
                control(ui, drag.as_ref())
            })
            .inner;
        for (part, area) in [("row", rect), ("label", caption), ("control", place)] {
            publish_rect(&format!("dialog:{part}:{}", self.text), area);
        }
        publish_handle(&format!("dialog:row:{}", self.text), rect.center());
        inner
    }

    /// Draws the label, with the help icon of the row at its end. Returns the part that is words.
    fn caption(&self, ui: &mut Ui, area: Rect) -> Rect {
        let t = Tokens::get();
        let help = ui.stack().iter().find_map(|level| level.tags().get_downcast::<String>(crate::settings_block::ROW_HELP)).cloned();
        let kept = if help.is_some() { t.space_16 + t.space_4 } else { 0.0 };
        let words = area.with_max_x((area.right() - kept).max(area.left()));
        ui.scope_builder(at(area), |ui| {
            ui.spacing_mut().item_spacing.x = t.space_4;
            let shown = indented_label(self.text);
            let label = |ui: &mut Ui| {
                let label = Label::new(RichText::new(&shown).size(t.font_label).color(t.dialog_label)).truncate();
                ui.add(label).backing_on_hover_text(&shown).rect
            };
            let drawn = ui.scope_builder(at(words), label).inner;
            if let Some(help) = &help {
                let icon = crate::help_icon(ui, help);
                publish_rect(&format!("dialog:row_label:{}", self.text), drawn);
                publish_rect(&format!("dialog:row_help:{}", self.text), icon.rect);
            }
        });
        words
    }
}

/// A row of a value that can only be read. It grows to show all its lines.
pub fn value_row(ui: &mut Ui, text: &str, value: &str) -> Response {
    let t = Tokens::get();
    let width = dimension(ui.available_width());
    let column = label_column(ui, text, width);
    let gap = if column > 0.0 { label_gap(ui, width) } else { 0.0 };
    let lines = ui.painter().layout(value.to_owned(), FontId::proportional(t.font_label), t.form_ink, dimension(width - column - gap));
    let height = row_height().max(lines.size().y + t.space_8);
    sized_row(ui, text, height, |ui| ui.add(Label::new(RichText::new(value).size(t.font_label).color(t.form_ink)).wrap()))
}

/// What a message of a form says.
#[derive(Clone, Copy)]
pub enum StatusTone {
    Dim,
    Warning,
    Error,
}

/// A message across the form. It goes outside the rows, which are one line high.
pub fn status_line(ui: &mut Ui, text: &str, tone: StatusTone) -> Response {
    let t = Tokens::get();
    let ink = match tone {
        StatusTone::Dim => t.text_dim,
        StatusTone::Warning => t.warning,
        StatusTone::Error => t.error,
    };
    let response = ui.add(Label::new(RichText::new(tr_label(text)).size(t.font_label).color(ink)).wrap());
    publish_rect(&format!("dialog:status:{text}"), response.rect);
    response
}

/// A row for an expression. Dragging its label changes a plain number, down to zero when it is
/// `positive`; `hint` shows while it is empty.
fn value_field(ui: &mut Ui, label: &str, value: &mut String, hint: Option<&str>, positive: bool) -> bool {
    Row { text: label, height: row_height(), scrub: true }.show(ui, |ui, drag| {
        if let Some(drag) = drag {
            fields::scrub(ui, drag, value, positive);
        }
        match hint {
            Some(hint) => crate::hint_field(ui, value, hint),
            None => crate::field(ui, value),
        }
    })
}

/// A row for an expression. Like the others of its kind, it returns whether Enter accepted it.
pub fn expr_row(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    value_field(ui, label, value, None, false)
}

/// [`expr_row`] for what can't be negative, such as a radius.
pub fn expr_row_positive(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    value_field(ui, label, value, None, true)
}

/// [`expr_row`] with a hint for when it is empty.
pub fn hint_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> bool {
    value_field(ui, label, value, Some(hint), false)
}

/// [`hint_row`] for what can't be negative.
pub fn hint_row_positive(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> bool {
    value_field(ui, label, value, Some(hint), true)
}

/// [`hint_row`] for a value the form checks: a `warning` colours the field and is written under
/// it. Returns whether Enter accepted it, and the field.
pub fn checked_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str, warning: Option<&str>) -> (bool, Response) {
    let checked = row(ui, label, |ui| crate::checked_field(ui, value, hint, warning.is_some()));
    if let Some(warning) = warning {
        warning_caption(ui, label, warning);
    }
    checked
}

/// A row for a whole number, with arrows.
pub fn count_row(ui: &mut Ui, label: &str, value: &mut String, limits: &crate::Count<'_>) -> bool {
    row(ui, label, |ui| crate::count_field(ui, value, limits))
}

/// A row for text.
pub fn text_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> (bool, bool) {
    row(ui, label, |ui| crate::text_field(ui, value, hint))
}

/// A row for one of several choices.
pub fn choice_row(ui: &mut Ui, label: &str, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    row(ui, label, |ui| crate::dropdown(ui, id, selected, options))
}

/// A button across the column of controls. Returns whether it was clicked.
pub fn action_row(ui: &mut Ui, key: &str, label: &str) -> bool {
    row(ui, "", |ui| {
        let button = crate::button_at(ui, &format!("action_row:{key}"), ui.max_rect(), tr_label(label), crate::Button::Normal);
        publish_target(&format!("dialog:action:{key}"), button.rect);
        button.clicked()
    })
}

/// A line of small words under the control of the row labelled `aligned_to`: what a colour or an
/// icon of it says.
pub fn caption(ui: &mut Ui, aligned_to: &str, text: &str) {
    under_control(ui, aligned_to, text, Tokens::get().form_dim);
}

/// [`caption`] for what is wrong with the value.
pub fn warning_caption(ui: &mut Ui, aligned_to: &str, text: &str) {
    under_control(ui, aligned_to, text, Tokens::get().warning);
}

fn under_control(ui: &mut Ui, aligned_to: &str, text: &str, ink: Color32) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (_, line) = ui.allocate_space(vec2(dimension(ui.available_width()), t.form_icon_size));
    let words = line.with_min_x((line.left() + control_inset(ui, aligned_to, line.width())).min(line.right()));
    paint_text(ui, words, text, FontId::proportional(t.font_small), ink, false);
    publish_rect(&format!("dialog:caption:{aligned_to}"), words);
}

/// How far from the left the controls of the form start.
fn control_inset(ui: &Ui, label: &str, width: f32) -> f32 {
    label_column(ui, label, width) + label_gap(ui, width)
}

/// Contents of any height under the control of the row labelled `label`, up to `width` wide.
pub fn below_row_control<R>(ui: &mut Ui, label: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = dimension(ui.available_width());
    let inset = control_inset(ui, label, room).min(room);
    let line = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(inset);
        ui.allocate_ui_with_layout(vec2(width.min(room - inset), 0.0), Layout::top_down(Align::Min), add).inner
    };
    ui.horizontal_top(line).inner
}

/// A line between two groups that have no headings.
pub fn divider(ui: &mut Ui, key: &str) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (_, line) = ui.allocate_space(vec2(dimension(ui.available_width()), 1.0));
    t.secondary_hline(ui.painter(), line.x_range(), line.top(), t.dialog_rule);
    publish_rect(&format!("dialog:divider:{key}"), line);
}

/// A field of [`figure_rows`], for the painter of its figure.
pub struct FigureSlot {
    pub rect: Rect,
    /// The pointer or the keyboard is on it, so its part of the figure lights up.
    pub hot: bool,
}

/// A picture beside the fields that size its parts, each under its name. `paint` gets the room of
/// the picture and where the fields are, in their order. Returns whether Enter was accepted.
pub fn figure_rows(ui: &mut Ui, id: &str, fields: &mut [(&str, &mut String)], paint: impl FnOnce(&Painter, Rect, &[FigureSlot])) -> bool {
    let t = Tokens::get();
    let above = t.font_small + t.space_2;
    let step = above + row_height() + t.space_4;
    let column = (fields.len() as f32 * step - t.space_4).max(0.0);
    let height = column.max(4.0 * row_height());
    let (_, area) = ui.allocate_space(vec2(dimension(ui.available_width()), height));
    let picture = area.with_max_x(area.left() + (t.form_label_width * 1.4).min(area.width() * 0.45));
    let left = (picture.right() + label_gap(ui, area.width())).min(area.right());
    let first = area.center().y - column / 2.0;
    let focused = ui.memory(|memory| memory.focused()).and_then(|id| ui.ctx().read_response(id));
    let mut accepted = false;
    let mut slots = Vec::with_capacity(fields.len());
    for (index, (name, value)) in fields.iter_mut().enumerate() {
        let top = first + index as f32 * step;
        let words = Rect::from_min_max(pos2(left, top), pos2(area.right(), top + t.font_small));
        paint_text(ui, words, tr_label(name), FontId::proportional(t.font_small), t.form_dim, false);
        let rect = Rect::from_min_max(pos2(left, top + above), pos2(area.right(), top + above + row_height()));
        let field = |ui: &mut Ui| {
            ui.spacing_mut().text_edit_width = rect.width();
            crate::field(ui, value)
        };
        accepted |= ui.scope_builder(at(rect).id_salt((id, *name)).ui_stack_info(named(name)), field).inner;
        let hot = ui.rect_contains_pointer(rect) || focused.as_ref().is_some_and(|on| rect.contains_rect(on.rect));
        slots.push(FigureSlot { rect, hot });
    }
    // A field ends above the foot of the figure, and egui goes on from the last thing drawn.
    ui.advance_cursor_after_rect(area);
    paint(ui.painter(), picture, &slots);
    publish_rect(&format!("dialog:figure:{id}"), area);
    publish_rect(&format!("dialog:figure_picture:{id}"), picture);
    accepted
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;
