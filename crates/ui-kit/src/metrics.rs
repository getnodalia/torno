//! The measures of a form: its rows and the column its labels share.
use crate::form::{FIXED_LABEL, FORM, GROW_LABEL};
use egui::{FontId, Id, Ui};
use torno_theme::Tokens;
use torno_ui_text::tr_label;

/// The height of a row of a form.
pub fn row_height() -> f32 {
    Tokens::get().control_height
}

/// The height of the heading of a card.
pub fn header_height() -> f32 {
    Tokens::get().form_header_height
}

/// The height of a row of a table, with air around the controls in it.
pub fn table_row_height() -> f32 {
    row_height() + Tokens::get().space_8
}

/// `value` as a size: zero when it is negative or not a number.
pub fn dimension(value: f32) -> f32 {
    if value.is_finite() { value.max(0.0) } else { 0.0 }
}

/// The room a column of a table starts from, in label columns.
pub(super) const TABLE_COLUMN_BASIS: f32 = 3.2;
/// The part of its row a name takes when it has actions beside it.
pub(super) const LABEL_ACTIONS_SHARE: f32 = 0.45;
/// How much the label column can widen for its longest label.
const WIDEST_COLUMN: f32 = 1.6;

/// The words of a label as they are drawn: translated, with the spaces that indent it.
pub(super) fn indented_label(text: &str) -> String {
    let words = text.trim_start();
    let mut shown = " ".repeat(text.chars().count() - words.chars().count());
    shown.push_str(tr_label(words));
    shown
}

fn text_width(ui: &Ui, text: String, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text, font, Tokens::get().form_ink).size().x.ceil()
}

/// The width of a label of a form.
pub(super) fn label_width(ui: &Ui, text: &str) -> f32 {
    text_width(ui, indented_label(text), FontId::proportional(Tokens::get().font_label))
}

/// The least width a cell of a table needs for what is in it.
pub struct ContentWidth;

impl ContentWidth {
    pub fn label(ui: &Ui, text: &str) -> f32 {
        label_width(ui, text)
    }

    /// A name in bold.
    pub fn name(ui: &Ui, text: &str) -> f32 {
        text_width(ui, text.to_owned(), crate::type_face::semibold(Tokens::get().font_label))
    }

    pub fn button(ui: &Ui, label: &str) -> f32 {
        label_width(ui, label) + 2.0 * ui.spacing().button_padding.x
    }

    pub fn dropdown(ui: &Ui, options: &[&str]) -> f32 {
        let longest = options.iter().map(|option| Self::button(ui, option)).reduce(f32::max);
        let arrow = ui.spacing().icon_width + ui.spacing().icon_spacing;
        longest.unwrap_or(2.0 * ui.spacing().button_padding.x) + arrow
    }
}

/// The width of a column of a table for its title.
pub(super) fn header_column(ui: &Ui, text: &str) -> f32 {
    let t = Tokens::get();
    let least = t.form_label_width;
    let most = least * WIDEST_COLUMN.min(TABLE_COLUMN_BASIS / 2.0);
    (label_width(ui, text) + t.space_4).max(least).min(most)
}

/// Whether a row belongs to a wide window rather than to a card.
fn roomy(width: f32) -> bool {
    let t = Tokens::get();
    width >= t.form_card_width + 2.0 * t.space_24
}

fn tagged<T: Copy + 'static + Send + Sync>(ui: &Ui, tag: &str) -> Option<T> {
    ui.stack().iter().find_map(|level| level.tags().get_downcast::<T>(tag)).copied()
}

/// The width of the labels of the form in a row `row_width` wide, one of which is `text`. All
/// the rows of a form have the same: what its longest label needs, within limits.
pub(super) fn label_column(ui: &Ui, text: &str, row_width: f32) -> f32 {
    if let Some(fixed) = tagged::<f32>(ui, FIXED_LABEL) {
        return fixed.min(row_width * 0.6);
    }
    let t = Tokens::get();
    let least = t.form_label_width + if roomy(row_width) { t.space_24 + t.space_10 } else { 0.0 };
    let most = least * WIDEST_COLUMN;
    let needed = longest_label(ui, label_width(ui, text)) + t.space_4;
    let Some(card) = tagged::<Id>(ui, GROW_LABEL) else {
        return needed.clamp(least, most).min(row_width * 0.5);
    };
    // This card widens by what the labels take over the limit, so its controls keep theirs.
    let extra = (needed - most).max(0.0);
    let known = ui.data_mut(|data| data.get_temp_mut_or_default::<f32>(card).to_owned());
    if (extra - known).abs() > 0.5 {
        ui.ctx().request_discard("dialog label column width");
    }
    ui.data_mut(|data| data.insert_temp(card, extra));
    needed.max(least).min(row_width * 0.7)
}

/// The longest label of a form in one pass and in the one before it.
#[derive(Clone, Copy, Default)]
struct Longest {
    pass: u64,
    now: f32,
    before: f32,
}

/// Adds a label to the ones of its form and returns the longest. The rows above a long label are
/// drawn before it is known, so the last pass counts too; that is also why the column narrows
/// again a pass after its long rows are gone.
fn longest_label(ui: &Ui, width: f32) -> f32 {
    let Some(form) = ui.stack().iter().find(|level| level.tags().contains(FORM)) else { return width };
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| {
        let longest = data.get_temp_mut_or_default::<Longest>(form.unique_id.with("label_column"));
        if longest.pass != pass {
            let before = if longest.pass + 1 == pass { longest.now } else { 0.0 };
            *longest = Longest { pass, now: 0.0, before };
        }
        longest.now = longest.now.max(width);
        longest.now.max(longest.before)
    })
}

/// The room between the labels and the controls of a row `width` wide.
pub(super) fn label_gap(ui: &Ui, width: f32) -> f32 {
    let t = Tokens::get();
    if tagged::<f32>(ui, FIXED_LABEL).is_some() {
        t.space_14
    } else if roomy(width) {
        t.space_10
    } else {
        t.space_8
    }
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;
