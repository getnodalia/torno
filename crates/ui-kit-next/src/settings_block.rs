// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings page scopes, two-column preference blocks, compound fields, and numeric inputs.

use std::ops::RangeInclusive;
use std::sync::Arc;

use egui::emath::Numeric;
use egui::{Align, FontId, Layout, Rect, Response, Ui, UiBuilder, UiKind, UiStackInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use crate::form::{RowExtras, at_right, row_with};
use crate::preferences::page_card;
use crate::widget::{ROW_TAG, RowKind, RowTag};
use crate::{dimension, row_height, settings_search, widget};

const PAGE_STACK_TAG: &str = "torno-kit/settings-page";
const MAX_LABEL_FRACTION: f32 = 0.45;
/// The most of a card's row the words under its label run to.
const CARD_HINT_SHARE: f32 = 0.6;
const FALLBACK_DRAG_SPEED: f64 = 1.0;

/// Opens a vertical preferences page scope with standard inter-block spacing.
pub fn settings_page<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let spacing = Tokens::get().space_10;
    let info = UiStackInfo::new(UiKind::GenericArea).with_tag_value(PAGE_STACK_TAG, true);
    let mut scope = ui.new_child(UiBuilder::new().ui_stack_info(info));
    scope.spacing_mut().item_spacing.y = spacing;
    let output = add(&mut scope);
    let bounds = scope.min_rect();
    if bounds.is_finite() {
        ui.advance_cursor_after_rect(bounds);
    }
    output
}

/// Returns true while drawing inside a [`settings_page`] container.
pub fn settings_page_active(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().get_downcast::<bool>(PAGE_STACK_TAG).copied().unwrap_or(false))
}

/// Renders a single form row carrying contextual help text beside its label.
pub fn settings_row_help<R>(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    row_with(ui, label, row_height(), RowExtras { help: Some(help), ..RowExtras::default() }, add)
}

/// Renders a stacked caption-over-control field that participates in preferences search.
pub fn settings_compound_field<R>(ui: &mut Ui, label: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tokens = Tokens::get();
    let height = tokens.space_16 + tokens.space_4 + tokens.control_height;
    let translated_caption = torno_ui_text::tr_label(caption);
    crate::form::settings_form(ui, 0.0, |ui| {
        crate::form::sized_row(ui, label, height, |ui| {
            ui.vertical(|col_ui| {
                col_ui.spacing_mut().item_spacing.y = tokens.space_4;
                if !settings_search::suppress_chrome(col_ui) {
                    let caption_galley = widget::wrapped(
                        col_ui,
                        translated_caption,
                        FontId::proportional(tokens.font_small),
                        tokens.form_dim,
                        widget::available(col_ui),
                    );
                    let (cap_rect, _) = col_ui.allocate_exact_size(caption_galley.size(), egui::Sense::hover());
                    if col_ui.is_rect_visible(cap_rect) {
                        col_ui.painter().galley(cap_rect.min, caption_galley, tokens.form_dim);
                    }
                }
                col_ui.horizontal(add).inner
            })
            .inner
        })
    })
}

/// Draws a two-column settings block without a secondary hint line.
pub fn settings_block<R>(ui: &mut Ui, label: &str, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    settings_block_hint(ui, label, None, label_width, add)
}

/// Draws a two-column settings block with an optional hint beneath the left-hand label.
pub fn settings_block_hint<'a, R>(ui: &mut Ui, label: &str, hint: impl Into<Option<&'a str>>, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let hint_text = hint.into().filter(|text| !text.is_empty());
    let hits_before = settings_search::hits(ui);
    let nav_before = settings_search::nav_len(ui);
    let gate = settings_search::block_gate(ui, label, hint_text);

    if let Some(ref active_gate) = gate
        && !active_gate.show
    {
        let out = settings_search::run_hidden(ui, label, |hidden_ui| {
            let info = UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, RowTag { label: Arc::from(label), kind: RowKind::Block });
            let mut body = hidden_ui.new_child(UiBuilder::new().id_salt(("block", label)).ui_stack_info(info));
            add(&mut body)
        });
        settings_search::block_finish(ui, active_gate, false, hits_before);
        return out;
    }

    if let Some(ref active_gate) = gate
        && active_gate.matched
    {
        settings_search::reveal(ui);
    }

    let tokens = Tokens::get();
    let place = page_card::across(ui);
    if let Some(place) = &place {
        page_card::rule(ui, place);
    }
    let origin = ui.cursor().min;
    let total_width = widget::available(ui);
    let requested_col = if label_width.is_finite() && label_width > 0.0 { label_width } else { tokens.form_label_width };
    let tag = RowTag { label: Arc::from(label), kind: RowKind::Block };
    let builder = UiBuilder::new().id_salt(("block", label)).layout(Layout::top_down(Align::Min));
    let (result, left_bottom, right_bottom) = if place.is_some() {
        // In a card the controls end at the right, and the label takes what they leave.
        let gap = tokens.space_16;
        let words = widget::unwrapped(ui, torno_ui_text::tr_label(label), FontId::proportional(tokens.font_label), tokens.dialog_label).size().x;
        let least = requested_col.max(words.ceil()).min(total_width * MAX_LABEL_FRACTION);
        let row = Rect::from_min_size(origin, vec2(total_width, row_height()));
        let (result, at) = at_right(ui, builder, tag, row, dimension(total_width - least - gap), add);
        let left = dimension(at.left() - origin.x - gap).min(total_width * CARD_HINT_SHARE).max(least);
        let left_bottom = paint_block_label_column(ui, origin, left, label, hint_text, &tokens);
        (result, left_bottom, at.bottom())
    } else {
        let left_width = dimension(requested_col.min(total_width * MAX_LABEL_FRACTION));
        let gap = tokens.space_10;
        let left_bottom = paint_block_label_column(ui, origin, left_width, label, hint_text, &tokens);
        let right_origin = pos2(origin.x + left_width + gap, origin.y);
        let right_bounds = Rect::from_min_size(right_origin, vec2(dimension(total_width - left_width - gap), dimension(ui.available_height())));
        let right_info = UiStackInfo::new(UiKind::GenericArea).with_tag_value(ROW_TAG, tag);
        let mut controls_ui = ui.new_child(builder.max_rect(right_bounds).ui_stack_info(right_info));
        let result = add(&mut controls_ui);
        (result, left_bottom, controls_ui.min_rect().bottom())
    };

    let min_bottom = origin.y + row_height();
    let combined_bottom = left_bottom.max(right_bottom).max(min_bottom);
    let block_height = dimension(combined_bottom - origin.y);
    let full_rect = Rect::from_min_size(origin, vec2(total_width, block_height));
    ui.advance_cursor_after_rect(full_rect);

    if let Some(ref active_gate) = gate {
        settings_search::block_finish(ui, active_gate, true, hits_before);
        if active_gate.matched && settings_search::nav_len(ui) == nav_before {
            settings_search::remember_matched(ui, label, hint_text, full_rect);
        }
    }

    if ui.is_visible() {
        publish_rect(&format!("dialog:row:{label}"), full_rect);
    }
    settings_search::follow(ui, label, full_rect);
    result
}

fn paint_block_label_column(ui: &mut Ui, origin: egui::Pos2, width: f32, label: &str, hint: Option<&str>, tokens: &Tokens) -> f32 {
    let bounds = Rect::from_min_size(origin, vec2(width, dimension(ui.available_height())));
    let mut col_ui = ui.new_child(UiBuilder::new().id_salt(("block-label", label)).max_rect(bounds).layout(Layout::top_down(Align::Min)));
    let translated_label = torno_ui_text::tr_label(label);
    let ink = if page_card::inside(ui) { tokens.form_ink } else { tokens.dialog_label };
    let label_galley = widget::wrapped(&col_ui, translated_label, FontId::proportional(tokens.font_label), ink, width);
    let label_height = label_galley.size().y.max(row_height());
    let (label_rect, heading) = col_ui.allocate_exact_size(vec2(width, label_height), egui::Sense::hover());
    heading.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, col_ui.is_enabled(), translated_label));
    if col_ui.is_rect_visible(label_rect) {
        widget::paint_left(col_ui.painter(), label_rect, label_galley, ink);
    }

    if let Some(hint_str) = hint {
        let translated_hint = torno_ui_text::tr_label(hint_str);
        let hint_galley = widget::wrapped(&col_ui, translated_hint, FontId::proportional(tokens.font_small), tokens.form_dim, width);
        let (hint_rect, _) = col_ui.allocate_exact_size(hint_galley.size(), egui::Sense::hover());
        if col_ui.is_rect_visible(hint_rect) {
            col_ui.painter().galley(hint_rect.min, hint_galley, tokens.form_dim);
        }
    }
    col_ui.min_rect().bottom()
}

/// Constrains an inline settings control to at most `width` points (clamped to available space).
pub fn settings_control_width<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let clamped = dimension(width).min(widget::available(ui));
    ui.allocate_ui_with_layout(vec2(clamped, row_height()), Layout::left_to_right(Align::Center), |slot| {
        slot.set_max_width(clamped);
        add(slot)
    })
    .inner
}

/// Renders a bounded numeric drag input sized for preferences pages.
pub fn settings_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64) -> Response {
    if widget::left_out(ui, &[]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let safe_speed = if speed.is_finite() && speed >= 0.0 { speed } else { FALLBACK_DRAG_SPEED };
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.x = t.form_label_width - t.space_6;
        crate::fields::number_field(ui, value, range, safe_speed, "")
    })
    .inner
}

/// Renders an integer-precision numeric drag input sized for preferences pages.
pub fn settings_whole_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>) -> Response {
    if widget::left_out(ui, &[]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    ui.scope(|ui| {
        // The box and its arrows take the width of the other settings fields.
        ui.set_max_width(t.form_label_width - t.space_6);
        crate::fields::whole_number_field(ui, value, range, "")
    })
    .inner
}
