// SPDX-License-Identifier: MIT OR Apache-2.0
//! The layout of a settings page: rows with help, captioned groups and blocks of controls.

use std::ops::RangeInclusive;
use std::sync::Arc;

use egui::emath::Numeric;
use egui::{Align, DragValue, FontId, Label, Layout, Rect, Response, RichText, Sense, Ui, UiBuilder, UiKind, UiStackInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use crate::form::{self, RowExtras};
use crate::widget::{self, ROW_TAG, RowKind, RowTag};
use crate::{dimension, row_height, settings_search};

const PAGE_TAG: &str = "torno-kit/settings-page";

/// Draws `add` as a page of settings.
pub fn settings_page<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = UiBuilder::new().ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(PAGE_TAG, true));
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = Tokens::get().space_10;
        add(ui)
    })
    .inner
}

pub fn settings_page_active(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().get_downcast::<bool>(PAGE_TAG) == Some(&true))
}

/// A form row with a help icon beside its label.
pub fn settings_row_help<R>(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    form::row_with(ui, label, row_height(), RowExtras { help: Some(help), ..RowExtras::default() }, add)
}

/// A caption over a group of controls that share one line.
pub fn settings_compound_field<R>(ui: &mut Ui, label: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let words = torno_ui_text::tr_label(caption);
    let hidden = if settings_search::querying(ui) {
        settings_search::set_control(ui, label);
        !settings_search::visible(ui, &[label, torno_ui_text::tr_label(label), words])
    } else {
        false
    };
    let draw = |ui: &mut Ui| {
        ui.label(RichText::new(words).size(t.font_small).color(t.form_dim));
        ui.horizontal(|ui| form::named_control(ui, label, add)).inner
    };
    if hidden {
        return settings_search::run_hidden(ui, label, draw);
    }
    let out = ui.scope_builder(UiBuilder::new().id_salt(("compound", label)), |ui| ui.vertical(draw).inner);
    let rect = out.response.rect;
    settings_search::remember(ui, label, rect);
    settings_search::follow(ui, label, rect);
    out.inner
}

/// The two columns of a block: the label and hint at the left, `add` stacked at the right.
fn block<R>(ui: &mut Ui, label: &str, hint: Option<&str>, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let t = Tokens::get();
    let width = widget::available(ui);
    let wanted = if label_width.is_finite() && label_width > 0.0 { label_width } else { t.form_label_width };
    let column = wanted.min(0.45 * width);
    let gap = t.space_10;
    let top = ui.cursor().min;

    let left = Rect::from_min_size(top, vec2(column, 0.0));
    let mut words = ui.new_child(UiBuilder::new().id_salt(("block-label", label)).max_rect(left).layout(Layout::top_down(Align::Min)));
    words.add(Label::new(RichText::new(torno_ui_text::tr_label(label)).font(FontId::proportional(t.font_label)).color(t.dialog_label)).wrap());
    if let Some(hint) = hint {
        words.add(Label::new(RichText::new(torno_ui_text::tr_label(hint)).size(t.font_small).color(t.form_dim)).wrap());
    }

    let right = Rect::from_min_size(pos2(top.x + column + gap, top.y), vec2(dimension(width - column - gap), 0.0));
    let tag = RowTag { label: Arc::from(label), kind: RowKind::Block };
    let builder = UiBuilder::new()
        .id_salt(("block", label))
        .max_rect(right)
        .layout(Layout::top_down(Align::Min))
        .ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, tag));
    let mut controls = ui.new_child(builder);
    let inner = add(&mut controls);

    let bottom = words.min_rect().bottom().max(controls.min_rect().bottom()).max(top.y + row_height());
    let all = Rect::from_min_size(top, vec2(width, dimension(bottom - top.y)));
    ui.allocate_rect(all, Sense::hover());
    (inner, all)
}

/// A setting with several controls: the label at the left, at most `label_width`, the controls at
/// the right.
pub fn settings_block<R>(ui: &mut Ui, label: &str, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    settings_block_hint(ui, label, None, label_width, add)
}

/// A [`settings_block`] with a hint under the label.
pub fn settings_block_hint<'a, R>(ui: &mut Ui, label: &str, hint: impl Into<Option<&'a str>>, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let hint = hint.into();
    let gate = settings_search::block_gate(ui, label, hint);
    let before = settings_search::hits(ui);
    if gate.as_ref().is_some_and(|gate| !gate.show) {
        let tag = RowTag { label: Arc::from(label), kind: RowKind::Block };
        let inner = settings_search::run_hidden(ui, label, |ui| {
            let builder = UiBuilder::new().ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, tag));
            ui.scope_builder(builder, add).inner
        });
        if let Some(gate) = &gate {
            settings_search::block_finish(ui, gate, false, before);
        }
        return inner;
    }
    let stops = settings_search::nav_len(ui);
    let (inner, rect) = block(ui, label, hint, label_width, add);
    if let Some(gate) = &gate {
        settings_search::block_finish(ui, gate, true, before);
        // The block is what the keyboard can reach when none of its controls is.
        if gate.matched && settings_search::nav_len(ui) == stops {
            settings_search::remember_matched(ui, label, hint, rect);
        }
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:row:{label}"), rect);
    }
    settings_search::follow(ui, label, rect);
    inner
}

/// A slot of a control's height, `width` wide at most.
pub fn settings_control_width<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(dimension(width).min(widget::available(ui)), row_height());
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_max_width(size.x);
        add(ui)
    })
    .inner
}

fn number(ui: &mut Ui, drag: DragValue<'_>) -> Response {
    if widget::left_out(ui, &[]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let width = t.form_label_width.min(widget::available(ui));
    let response = ui.add_sized(vec2(width, row_height()), drag);
    widget::publish_value(ui, &response);
    response
}

/// A number that can be dragged or typed.
pub fn settings_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64) -> Response {
    let speed = if speed.is_finite() { speed } else { 1.0 };
    number(ui, DragValue::new(value).range(range).speed(speed))
}

pub fn settings_whole_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>) -> Response {
    number(ui, DragValue::new(value).range(range).speed(0.1).max_decimals(0))
}
