// SPDX-License-Identifier: MIT OR Apache-2.0
//! A form: a column of labels and a column of controls.

use std::cell::Cell;
use std::sync::Arc;

use egui::{
    Align, Color32, FontId, Id, Label, Layout, Painter, Rect, Response, RichText, Sense, Stroke, TextStyle, TextWrapMode, Ui, UiBuilder, UiKind,
    UiStackInfo, pos2, vec2,
};
use torno_theme::{Tokens, contrast_ratio};
use torno_ui_registry::{publish_rect, publish_target};

use crate::metrics::translated_label;
use crate::preferences::page_card::{self, Place};
use crate::widget::{self, ROW_TAG, RowKind, RowTag};
use crate::{BackingTooltipExt as _, Count, dimension, fields, help_icon, row_height, settings_search, style};

/// Legacy stack tag carrying a row label string for custom preference widgets.
pub const LABEL: &str = "torno_form_label";

/// Publishes the widget rect and visible center handle for the enclosing form row.
pub fn publish_geometry(ui: &Ui, response: &Response) {
    widget::publish_value(ui, response);
}

const FORM_TAG: &str = "torno-kit/form";
/// Labels wider than this are cut even in a card that grows.
const GROWN_SHARE: f32 = 0.7;

#[derive(Clone, Copy)]
struct FormTag {
    fixed: Option<f32>,
    grow: Option<Id>,
}

/// The longest label of the form, this pass and the one before.
#[derive(Clone, Copy, Default)]
struct Longest {
    pass: u64,
    now: f32,
    before: f32,
}

fn form_of(ui: &Ui) -> (Id, FormTag) {
    ui.stack()
        .iter()
        .find_map(|frame| frame.tags().get_downcast::<FormTag>(FORM_TAG).map(|tag| (frame.scope_id, *tag)))
        .unwrap_or((ui.scope_id(), FormTag { fixed: None, grow: None }))
}

/// Where the control column starts, from the left of a row `row_width` wide, and the gap before it.
fn columns(ui: &Ui, row_width: f32, label: f32) -> (f32, f32) {
    let t = Tokens::get();
    let (form, tag) = form_of(ui);
    let wide = row_width >= t.form_card_width + 2.0 * t.space_24;
    if let Some(fixed) = tag.fixed {
        let col = dimension(fixed).min(0.6 * row_width);
        let gap = if col > 0.0 { t.space_14 } else { 0.0 };
        return (col, gap);
    }
    let pass = ui.ctx().cumulative_pass_nr();
    let longest = ui.data_mut(|d| {
        let longest = d.get_temp_mut_or_default::<Longest>(form.with("labels"));
        if longest.pass != pass {
            longest.before = longest.now;
            longest.now = 0.0;
            longest.pass = pass;
        }
        longest.now = longest.now.max(label);
        longest.now.max(longest.before)
    });
    let wanted = longest + t.space_4;
    let least = t.form_label_width + if wide { t.space_24 + t.space_10 } else { 0.0 };
    let usual = (1.6 * least).min(0.5 * row_width);
    let column = wanted.max(least).min(usual);
    let column = if let Some(card) = tag.grow {
        let grown = wanted.max(least).min(GROWN_SHARE * row_width);
        let extra = (grown - column).max(0.0);
        let before = ui.data(|d| d.get_temp::<f32>(card)).unwrap_or(0.0);
        if extra > before + 0.5 {
            ui.data_mut(|d| d.insert_temp(card, extra));
            ui.ctx().request_discard("a form label needs a wider card");
        }
        grown
    } else {
        column
    };
    (column, if wide { t.space_10 } else { t.space_8 })
}

fn restyle(ui: &mut Ui) {
    let t = Tokens::get();
    let ink = selection_ink(&t);
    let height = row_height();
    let border = t.control_border_stroke(t.control_border);
    let style = ui.style_mut();
    style.wrap_mode = Some(TextWrapMode::Truncate);
    style.text_styles.insert(TextStyle::Body, FontId::proportional(t.font_label));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(t.font_label));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(t.font_body));
    style.spacing.item_spacing = vec2(t.space_4, t.form_gap_y);
    style.spacing.button_padding = vec2(t.space_8, t.space_4);
    style.spacing.interact_size.y = height;
    let radius = style::control_radius(&t);
    let visuals = &mut style.visuals;
    let widgets = &mut visuals.widgets;
    for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        w.corner_radius = radius;
        w.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = t.borders.stroke(torno_theme::BorderRole::Secondary, Stroke::new(style::LINE, t.dialog_rule));
    widgets.inactive.bg_fill = t.control_fill;
    widgets.inactive.weak_bg_fill = t.control_fill;
    widgets.inactive.bg_stroke = border;
    visuals.selection.bg_fill = t.selected_bg;
    visuals.selection.stroke = Stroke::new(style::LINE, ink);
}

fn tagged_scope<R>(ui: &mut Ui, tag: FormTag, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = UiBuilder::new().ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(FORM_TAG, tag));
    ui.scope_builder(builder, |ui| {
        restyle(ui);
        if page_card::inside(ui) {
            ui.spacing_mut().item_spacing.y = page_card::row_gap(&Tokens::get());
        }
        add(ui)
    })
    .inner
}

/// Draws `add` as a form.
pub fn scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    tagged_scope(ui, FormTag { fixed: None, grow: None }, add)
}

/// A [`scope`] in a card that widens for long labels: the extra width is kept under `key`.
pub fn scope_grow<R>(ui: &mut Ui, key: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    tagged_scope(ui, FormTag { fixed: None, grow: Some(key) }, add)
}

/// A [`scope`] with a label column of a given width.
pub fn settings_form<R>(ui: &mut Ui, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    tagged_scope(ui, FormTag { fixed: Some(label_width), grow: None }, add)
}

/// The ink of a selected thing's words.
pub fn selection_ink(t: &Tokens) -> Color32 {
    if contrast_ratio(t.form_primary, t.selected_bg) < 1.5 { t.selected_ink } else { t.form_primary }
}

/// `preferred` if its contrast on `fill` is at least `floor`, else the theme's ink that reads best.
pub fn ink_on(t: &Tokens, fill: Color32, preferred: Color32, floor: f64) -> Color32 {
    if contrast_ratio(preferred, fill) >= floor {
        preferred
    } else if contrast_ratio(t.selected_ink, fill) >= contrast_ratio(t.form_ink, fill) {
        t.selected_ink
    } else {
        t.form_ink
    }
}

/// The label of the row `ui` is in, or "" outside one.
pub fn label(ui: &Ui) -> &str {
    widget::row_label(ui)
}

fn tagged_child(ui: &mut Ui, tag: RowTag, builder: UiBuilder) -> Ui {
    ui.new_child(builder.ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, tag)))
}

/// Draws `add` as part of a row labelled `label`, which names its controls.
pub fn named_control<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let kind = widget::row_tag(ui).map_or(RowKind::Form, |tag| tag.kind);
    let tag = RowTag { label: Arc::from(label), kind };
    let builder = UiBuilder::new().id_salt(("named", label)).ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, tag));
    ui.scope_builder(builder, add).inner
}

/// What a row may have besides its label and control.
#[derive(Clone, Copy, Default)]
pub(crate) struct RowExtras<'a> {
    /// A help icon at the end of the label.
    pub help: Option<&'a str>,
    /// Where the label's place is written, for a row whose label is used.
    pub label_at: Option<&'a Cell<Rect>>,
}

pub(crate) fn row_with<R>(ui: &mut Ui, text: &str, height: f32, extras: RowExtras<'_>, control: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let height = dimension(height);
    let kind = if text.is_empty() { RowKind::Unlabelled } else { RowKind::Form };
    let tag = RowTag { label: Arc::from(text), kind };
    let querying = settings_search::querying(ui);
    if querying {
        let shown = if text.is_empty() {
            settings_search::set_unlabelled_control(ui);
            settings_search::visible(ui, &[])
        } else {
            settings_search::set_control(ui, text);
            let words = translated_label(text);
            let texts: Vec<&str> = [Some(text), Some(words.trim_start()), extras.help].into_iter().flatten().collect();
            settings_search::visible(ui, &texts)
        };
        if !shown {
            let inner = settings_search::run_hidden(ui, "form-row", |ui| {
                let mut child = tagged_child(ui, tag, UiBuilder::new().id_salt(("form-row", text)));
                control(&mut child)
            });
            return inner;
        }
    }

    // A form with no column of labels draws whole rows: a table's.
    let columnless = form_of(ui).1.fixed == Some(0.0);
    if !text.is_empty()
        && !columnless
        && let Some(place) = page_card::across(ui)
    {
        return card_row(ui, text, height, extras, tag, &place, control);
    }

    let width = widget::available(ui);
    let words = translated_label(text);
    let font = FontId::proportional(t.font_label);
    let help_room = extras.help.map_or(0.0, |_| nodalia_theme::size::ICON_MEDIUM + t.space_4);
    let wanted = if text.is_empty() { 0.0 } else { widget::unwrapped(ui, &words, font.clone(), t.dialog_label).size().x.ceil() + help_room };
    let (column, gap) = columns(ui, width, wanted);
    let top = ui.cursor().min;
    let left = top.x + column + gap;
    let control_rect = Rect::from_min_size(pos2(left, top.y), vec2((width - column - gap).max(0.0), height));

    let builder = UiBuilder::new().id_salt(("form-row", text)).max_rect(control_rect).layout(Layout::left_to_right(Align::Center));
    let mut child = tagged_child(ui, tag, builder);
    let sideways = control_rect.x_range();
    let clip = child.clip_rect();
    child.set_clip_rect(Rect::from_x_y_ranges((sideways.min - style::RING)..=(sideways.max + style::RING), clip.y_range()).intersect(clip));
    child.spacing_mut().text_edit_width = control_rect.width();
    if querying {
        settings_search::push_force(&child);
    }
    let marks = settings_search::reveal_marks(ui);
    let inner = control(&mut child);
    if querying {
        settings_search::pop_force(&child);
    }
    let used = (child.min_rect().bottom() - top.y).max(height);
    let row = Rect::from_min_size(top, vec2(width, used));
    ui.advance_cursor_after_rect(row);

    let mut label_rect = Rect::from_min_size(top, vec2(column, height));
    if !text.is_empty() && column > 0.0 {
        let id = child.scope_id().with("label");
        let label_response = ui.interact(label_rect, id, Sense::hover());
        label_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), words.trim_start()));
        label_response.on_backed_text(words.trim_start().to_owned());
        if ui.is_rect_visible(row) {
            let galley = widget::line(ui, &words, font, t.dialog_label, (column - help_room).max(0.0));
            let size = galley.size();
            widget::paint_left(ui.painter(), label_rect, galley, t.dialog_label);
            if let Some(help) = extras.help {
                let at = pos2(label_rect.left() + size.x + t.space_4, label_rect.center().y - nodalia_theme::size::ICON_MEDIUM / 2.0);
                let square = Rect::from_min_size(at, vec2(nodalia_theme::size::ICON_MEDIUM, nodalia_theme::size::ICON_MEDIUM));
                let mut icon = ui.new_child(UiBuilder::new().id_salt(("row-help", text)).max_rect(square));
                help_icon(&mut icon, help);
                if ui.is_visible() {
                    publish_rect(&format!("dialog:row_help:{text}"), square);
                }
            }
        }
    }
    label_rect.max.y = top.y + used;
    if let Some(label_at) = extras.label_at
        && !text.is_empty()
    {
        label_at.set(label_rect);
    }
    if !text.is_empty() && ui.is_visible() {
        publish_target(&format!("dialog:row:{text}"), row);
        publish_rect(&format!("dialog:label:{text}"), label_rect);
        publish_rect(&format!("dialog:control:{text}"), Rect::from_min_size(control_rect.min, vec2(control_rect.width(), used)));
        if extras.help.is_some() {
            publish_rect(&format!("dialog:row_label:{text}"), label_rect);
        }
    }
    if !text.is_empty() {
        if querying {
            settings_search::remember(ui, text, row);
        }
        // A control that marked itself is what was looked for, not the whole row.
        if settings_search::reveal_marks(ui) == marks {
            settings_search::follow(ui, text, row);
        }
    }
    inner
}

/// The most of a card's row its label takes.
const CARD_LABEL_SHARE: f32 = 0.55;

/// A row across a settings card: the label at the left, and `control`, as wide as it was drawn the
/// pass before, at the right.
fn card_row<R>(ui: &mut Ui, text: &str, height: f32, extras: RowExtras<'_>, tag: RowTag, place: &Place, control: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let marks = settings_search::reveal_marks(ui);
    page_card::rule(ui, place);
    let width = widget::available(ui).min(place.right - place.left);
    let top = ui.cursor().min;
    let words = translated_label(text);
    let words = words.trim_start();
    let font = FontId::proportional(t.font_label);
    let help_room = extras.help.map_or(0.0, |_| nodalia_theme::size::ICON_MEDIUM + t.space_4);
    let natural = widget::unwrapped(ui, words, font.clone(), t.form_ink).size().x.ceil();
    let gap = t.space_16;
    let room = dimension(width - natural.min(CARD_LABEL_SHARE * width) - help_room - gap);

    let builder = UiBuilder::new().id_salt(("form-row", text));
    let (inner, control_rect) = at_right(ui, builder, tag, Rect::from_min_size(top, vec2(width, height)), room, control);

    let label_width = dimension(control_rect.left() - top.x - gap - help_room);
    let galley = widget::wrapped(ui, words, font, t.form_ink, label_width);
    let used = control_rect.height().max(height).max(galley.size().y);
    let row = Rect::from_min_size(top, vec2(width, used));
    ui.advance_cursor_after_rect(row);

    let label_rect = Rect::from_min_size(top, vec2(label_width + help_room, height.max(galley.size().y)));
    let label_response = ui.interact(label_rect, ui.scope_id().with(("card-row-label", text)), Sense::hover());
    label_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), words));
    if ui.is_rect_visible(row) {
        let size = galley.size();
        widget::paint_left(ui.painter(), label_rect, galley, t.form_ink);
        if let Some(help) = extras.help {
            let side = nodalia_theme::size::ICON_MEDIUM;
            let square = Rect::from_min_size(pos2(label_rect.left() + size.x + t.space_4, label_rect.center().y - side / 2.0), vec2(side, side));
            let mut icon = ui.new_child(UiBuilder::new().id_salt(("row-help", text)).max_rect(square));
            help_icon(&mut icon, help);
            if ui.is_visible() {
                publish_rect(&format!("dialog:row_help:{text}"), square);
            }
        }
    }
    if let Some(label_at) = extras.label_at {
        label_at.set(label_rect);
    }
    if ui.is_visible() {
        publish_target(&format!("dialog:row:{text}"), row);
        publish_rect(&format!("dialog:label:{text}"), label_rect);
        publish_rect(&format!("dialog:control:{text}"), control_rect);
        if extras.help.is_some() {
            publish_rect(&format!("dialog:row_label:{text}"), label_rect);
        }
    }
    if settings_search::reveal_marks(ui) == marks {
        settings_search::follow(ui, text, row);
    }
    inner
}

/// Draws `add` against the right end of `row`, in `room` points at most, and returns where it
/// went. What it needs is known from the pass before; a change asks for another pass.
pub(crate) fn at_right<R>(ui: &mut Ui, builder: UiBuilder, tag: RowTag, row: Rect, room: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let t = Tokens::get();
    let layout = builder.layout.unwrap_or(Layout::left_to_right(Align::Center));
    let key = ui.scope_id().with(("at-right", &*tag.label));
    let known = ui.data(|d| d.get_temp::<f32>(key));
    let used = known.unwrap_or(room).min(room);
    // As wide as the room wherever it starts, so that what it holds never sees its own size.
    let area = Rect::from_min_size(pos2(row.right() - used, row.top()), vec2(room, row.height()));
    let mut child = tagged_child(ui, tag, builder.max_rect(area).layout(layout));
    let clip = child.clip_rect();
    let sideways = (area.left() - style::RING)..=(row.right() + style::RING);
    child.set_clip_rect(Rect::from_x_y_ranges(sideways, clip.y_range()).intersect(clip));
    child.spacing_mut().text_edit_width = room.min(page_card::field_width(&t));
    let inner = add(&mut child);
    let drawn = child.min_rect();
    let needs = (drawn.right() - area.left()).ceil().clamp(0.0, room);
    if known.is_none_or(|known| (known - needs).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(key, needs));
        ui.ctx().request_discard("a setting's control moves to the end of its row");
    }
    (inner, Rect::from_min_max(area.min, pos2(row.right(), drawn.bottom().max(row.bottom()))))
}

/// A row: the label, and `control` in the control column.
pub fn row<R>(ui: &mut Ui, text: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    sized_row(ui, text, row_height(), control)
}

/// A [`row`] of a given height.
pub fn sized_row<R>(ui: &mut Ui, text: &str, height: f32, control: impl FnOnce(&mut Ui) -> R) -> R {
    row_with(ui, text, height, RowExtras::default(), control)
}

/// A row that only shows a value.
pub fn value_row(ui: &mut Ui, text: &str, value: &str) -> Response {
    row(ui, text, |ui| ui.add(Label::new(value).wrap()))
}

#[derive(Clone, Copy)]
pub enum StatusTone {
    Dim,
    Warning,
    Error,
}

/// A translated message across the form.
pub fn status_line(ui: &mut Ui, text: &str, tone: StatusTone) -> Response {
    if settings_search::suppress_chrome(ui) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let ink = match tone {
        StatusTone::Dim => t.form_dim,
        StatusTone::Warning => t.warning,
        StatusTone::Error => t.form_error,
    };
    let shown = torno_ui_text::tr_label(text);
    let response = ui.add(Label::new(RichText::new(shown).size(t.font_small).color(ink)).wrap());
    if ui.is_visible() {
        publish_rect(&format!("dialog:status:{text}"), response.rect);
    }
    response
}

/// A row with an expression field whose plain number is changed by dragging the label.
fn expression(ui: &mut Ui, label: &str, value: &mut String, hint: &str, positive: bool) -> bool {
    let label_at = Cell::new(Rect::NOTHING);
    let extras = RowExtras { label_at: Some(&label_at), ..RowExtras::default() };
    let enter = row_with(ui, label, row_height(), extras, |ui| fields::expression(ui, value, hint, false).enter);
    let rect = label_at.get();
    if rect.is_positive() {
        let id = ui.scope_id().with(("scrub", label));
        let tip = translated_label(label);
        if fields::drag_label(ui, id, rect, value, positive, tip.trim_start()) {
            ui.ctx().request_repaint();
        }
    }
    enter
}

/// A row with an expression field; dragging its label changes a plain number. Returns whether
/// Enter accepted the field.
pub fn expr_row(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    expression(ui, label, value, "", false)
}

/// [`expr_row`] whose value is not dragged below zero.
pub fn expr_row_positive(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    expression(ui, label, value, "", true)
}

pub fn hint_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> bool {
    expression(ui, label, value, hint, false)
}

pub fn hint_row_positive(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> bool {
    expression(ui, label, value, hint, true)
}

/// A field that is flagged while there is a warning, with the warning under it.
pub fn checked_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str, warning: Option<&str>) -> (bool, Response) {
    let (enter, response) = row(ui, label, |ui| {
        let out = fields::expression(ui, value, hint, warning.is_some());
        (out.enter, out.response)
    });
    if let Some(warning) = warning {
        warning_caption(ui, label, warning);
    }
    (enter, response)
}

pub fn count_row(ui: &mut Ui, label: &str, value: &mut String, limits: &Count<'_>) -> bool {
    row(ui, label, |ui| fields::count_field(ui, value, limits))
}

/// A row with a text field. Returns whether Enter accepted it, and whether it changed.
pub fn text_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> (bool, bool) {
    row(ui, label, |ui| {
        let out = fields::line_edit(ui, value, hint);
        (out.enter, out.response.changed())
    })
}

pub fn choice_row(ui: &mut Ui, label: &str, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    row(ui, label, |ui| fields::dropdown(ui, id, selected, options))
}

/// A button across the control column.
pub fn action_row(ui: &mut Ui, key: &str, label: &str) -> bool {
    if widget::left_out(ui, &[label, torno_ui_text::tr_label(label)]) {
        return false;
    }
    let t = Tokens::get();
    let width = widget::available(ui);
    let (column, gap) = columns(ui, width, 0.0);
    let top = ui.cursor().min;
    let rect = Rect::from_min_size(pos2(top.x + column + gap, top.y), vec2((width - column - gap).max(0.0), t.form_button_height));
    ui.allocate_rect(Rect::from_min_size(top, vec2(width, t.form_button_height)), Sense::hover());
    let id = ui.scope_id().with(("action-row", key));
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    let shown = torno_ui_text::tr_label(label);
    if ui.is_rect_visible(rect) {
        let ink = crate::actions::paint_button(ui, rect, &response, crate::actions::Tone::Normal);
        let galley = widget::line(ui, shown, crate::type_face::medium(t.font_button), ink, rect.width() - t.space_8);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, shown));
    if ui.is_visible() {
        publish_target(&format!("dialog:action:{key}"), rect);
    }
    widget::remember(ui, label, rect);
    response.clicked()
}

/// Draws `add` from the control column on, `width` wide at most.
pub fn below_row_control<R>(ui: &mut Ui, label: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let whole = widget::available(ui);
    let in_card = page_card::across(ui).is_some();
    // In a card there is no column of controls: it goes under the label.
    let (column, gap) = if in_card { (0.0, 0.0) } else { columns(ui, whole, 0.0) };
    if in_card {
        page_card::follow_row(ui);
    }
    let top = ui.cursor().min;
    let room = (whole - column - gap).max(0.0);
    let area = Rect::from_min_size(pos2(top.x + column + gap, top.y), vec2(dimension(width).min(room), 0.0));
    let tag = RowTag { label: Arc::from(label), kind: RowKind::Form };
    let mut child = tagged_child(ui, tag, UiBuilder::new().id_salt(("below", label)).max_rect(area));
    let inner = add(&mut child);
    let height = dimension(child.min_rect().bottom() - top.y);
    ui.allocate_rect(Rect::from_min_size(top, vec2(whole, height)), Sense::hover());
    inner
}

fn small_line(ui: &mut Ui, aligned_to: &str, text: &str, ink: Color32) {
    if settings_search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let response = below_row_control(ui, aligned_to, f32::MAX, |ui| ui.add(Label::new(RichText::new(text).size(t.font_small).color(ink)).wrap()));
    if ui.is_visible() {
        publish_rect(&format!("dialog:caption:{aligned_to}"), response.rect);
    }
}

/// A small note under a row's control.
pub fn caption(ui: &mut Ui, aligned_to: &str, text: &str) {
    small_line(ui, aligned_to, text, Tokens::get().form_dim);
}

pub fn warning_caption(ui: &mut Ui, aligned_to: &str, text: &str) {
    small_line(ui, aligned_to, text, Tokens::get().warning);
}

/// A hairline between groups of rows.
pub fn divider(ui: &mut Ui, key: &str) {
    // A card draws its own lines.
    if settings_search::suppress_chrome(ui) || page_card::across(ui).is_some() {
        return;
    }
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(widget::available(ui), style::LINE), Sense::hover());
    let stroke = t.borders.stroke(torno_theme::BorderRole::Tertiary, Stroke::new(style::LINE, t.dialog_rule));
    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
    if ui.is_visible() {
        publish_rect(&format!("dialog:divider:{key}"), rect);
    }
}

/// One field of [`figure_rows`], for the picture to point at.
pub struct FigureSlot {
    pub rect: Rect,
    pub hot: bool,
}

/// Fields stacked at the right, each under its name, with a picture of what they mean at the left.
pub fn figure_rows(ui: &mut Ui, id: &str, fields: &mut [(&str, &mut String)], paint: impl FnOnce(&Painter, Rect, &[FigureSlot])) -> bool {
    let t = Tokens::get();
    let texts: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
    if widget::left_out(ui, &texts) {
        return false;
    }
    let width = widget::available(ui);
    let picture = (1.4 * t.form_label_width).min(0.45 * width);
    let top = ui.cursor().min;
    let column = Rect::from_min_size(pos2(top.x + picture + t.space_8, top.y), vec2((width - picture - t.space_8).max(0.0), 0.0));
    let mut child = ui.new_child(UiBuilder::new().id_salt(("figure", id)).max_rect(column).layout(Layout::top_down(Align::Min)));
    child.spacing_mut().text_edit_width = column.width();
    let mut enter = false;
    let mut slots = Vec::with_capacity(fields.len());
    for (name, value) in fields.iter_mut() {
        if !name.is_empty() {
            child.label(RichText::new(torno_ui_text::tr_label(name)).size(t.font_small).color(t.form_dim));
        }
        let out = named_control(&mut child, name, |ui| fields::expression(ui, value, "", false));
        enter |= out.enter;
        let hot = settings_search::querying(ui) || out.response.hovered() || out.response.has_focus();
        slots.push(FigureSlot { rect: out.response.rect, hot: hot && !settings_search::querying(ui) });
    }
    let height = dimension(child.min_rect().bottom() - top.y).max(4.0 * row_height());
    let all = Rect::from_min_size(top, vec2(width, height));
    ui.allocate_rect(all, Sense::hover());
    let area = Rect::from_min_size(top, vec2(picture, height));
    if ui.is_rect_visible(area) {
        paint(&ui.painter_at(area), area, &slots);
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:figure:{id}"), all);
        publish_rect(&format!("dialog:figure_picture:{id}"), area);
    }
    enter
}
