//! The layout of the pages of the Preferences: their spacing, a setting with its label at the
//! left and as many controls as it needs at the right, and controls of a width of their own.
use crate::settings_search as search;
use crate::{Text, dimension, text};
use egui::{Align, Layout, Rect, Response, Ui, UiBuilder, UiStackInfo, emath::Numeric, vec2};
use std::ops::RangeInclusive;
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

const PAGE: &str = "torno_settings_page";
/// The tag that gives the row inside it a help icon.
pub(super) const ROW_HELP: &str = "torno_settings_row_help";

/// The most of its width a setting gives its label.
const LABEL_SHARE: f32 = 0.45;

fn tagged<R>(ui: &mut Ui, tags: UiStackInfo, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().ui_stack_info(tags), add).inner
}

/// A page of the Preferences. What is drawn in it is spaced and titled as one.
pub fn settings_page<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    tagged(ui, UiStackInfo::default().with_tag(PAGE), |ui| {
        ui.spacing_mut().item_spacing.y = Tokens::get().space_10;
        add(ui)
    })
}

/// Whether `ui` is in a [`settings_page`].
pub fn settings_page_active(ui: &Ui) -> bool {
    ui.stack().iter().any(|level| level.tags().contains(PAGE))
}

/// A row with a help icon at the end of its label.
pub fn settings_row_help<R>(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tags = UiStackInfo::default().with_tag_value(ROW_HELP, help.to_owned());
    tagged(ui, tags, |ui| crate::row(ui, label, add))
}

/// One of the controls of a compound setting, under a short caption.
pub fn settings_compound_field<R>(ui: &mut Ui, label: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let height = t.space_16 + t.space_4 + t.control_height;
    let control = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = t.space_4;
        crate::settings_inline_note(ui, caption);
        ui.horizontal(add).inner
    };
    crate::settings_form(ui, 0.0, |ui| crate::form::sized_row(ui, label, height, |ui| ui.vertical(control).inner))
}

/// A setting with its label at the left and its controls, in rows of their own, at the right.
pub fn settings_block<R>(ui: &mut Ui, label: &str, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    settings_block_hint(ui, label, None, label_width, add)
}

/// [`settings_block`] with a few words under its label.
pub fn settings_block_hint<'a, R>(ui: &mut Ui, label: &str, hint: impl Into<Option<&'a str>>, label_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let block = Block { label, hint: hint.into(), label_width };
    let Some(gate) = search::block_gate(ui, label, block.hint) else {
        let (inner, rect) = block.show(ui, add);
        search::follow(ui, label, rect);
        return inner;
    };
    let hits = search::hits(ui);
    if !gate.show {
        // Drawn out of sight, so that the search learns what its controls can be set to.
        let inner = search::run_hidden(ui, label, add);
        search::block_finish(ui, &gate, false, hits);
        return inner;
    }
    if gate.matched {
        // Some controls, as a number, do not count as a result by themselves.
        search::reveal(ui);
    }
    let stops = search::nav_len(ui);
    let (inner, rect) = block.show(ui, add);
    if search::nav_len(ui) == stops {
        // No control in it is a stop of the arrow keys, so the block is.
        search::remember_matched(ui, label, block.hint, rect);
    }
    search::block_finish(ui, &gate, true, hits);
    inner
}

struct Block<'a> {
    label: &'a str,
    hint: Option<&'a str>,
    label_width: f32,
}

impl Block<'_> {
    fn show<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
        let t = Tokens::get();
        let width = dimension(ui.available_width());
        let label_width = self.label_width.min(width * LABEL_SHARE);
        let control_width = (width - label_width - t.space_14).max(0.0);
        let shown = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = t.space_14;
            ui.allocate_ui_with_layout(vec2(label_width, t.control_height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(label_width);
                ui.spacing_mut().item_spacing.y = t.space_2;
                // Puts the label on the line of the first control.
                ui.add_space(t.form_gap_y);
                text(ui, self.label, Text::Inline);
                if let Some(hint) = self.hint {
                    text(ui, hint, Text::Hint(self.label));
                }
            });
            let place = Rect::from_min_size(ui.next_widget_position(), vec2(control_width, 0.0));
            let name = UiStackInfo::default().with_tag_value(crate::form::LABEL, self.label.to_owned());
            // The salt keeps the controls of two blocks laid out alike from sharing ids (#14121).
            let controls = UiBuilder::new().id_salt(("settings_block", self.label)).max_rect(place).ui_stack_info(name);
            ui.scope_builder(controls.layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_width(control_width);
                ui.spacing_mut().text_edit_width = control_width;
                add(ui)
            })
            .inner
        });
        publish_rect(&format!("dialog:row:{}", self.label), shown.response.rect);
        (shown.inner, shown.response.rect)
    }
}

/// Gives a control `width`, or the room there is when that is less.
pub fn settings_control_width<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(dimension(width).min(dimension(ui.available_width())), Tokens::get().control_height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), add).inner
}

/// Draws a number field as wide as those of a form's label column.
fn short_number(ui: &mut Ui, field: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.scope(|ui| {
        let t = Tokens::get();
        ui.spacing_mut().interact_size.x = t.form_label_width - t.space_6;
        field(ui)
    })
    .inner
}

/// A number.
pub fn settings_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64) -> Response {
    short_number(ui, |ui| crate::number_field(ui, value, range, speed, ""))
}

/// A whole number, with arrows to step it (#11829).
pub fn settings_whole_number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>) -> Response {
    short_number(ui, |ui| crate::whole_number_field(ui, value, range, ""))
}
