//! What the keyboard finds where it lands.
//!
//! Tab into a box selects its text, so typing replaces the value; a click leaves the caret where
//! it fell. In a table Enter and Tab go from cell to cell, and the cell they reach is drawn,
//! scrolled into view and selected even when it was out of sight.
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Context, Event, EventFilter, Id, Key, Modifiers, Plugin, RawInput, Response, Ui, ViewportId};
use std::collections::HashMap;

/// Selects all of `text` in the box `id`, the caret at its end.
pub fn select_all_text(ctx: &Context, id: Id, text: &str) {
    select_chars(ctx, id, text.chars().count());
}

fn select_chars(ctx: &Context, id: Id, chars: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(chars))));
    state.store(ctx, id);
}

/// Adds to `ctx`, once however often it is called, what makes Tab select the box it reaches.
pub fn install_keyboard_focus(ctx: &Context) {
    let done = Id::unique("torno_tab_selects");
    let first = ctx.data_mut(|data| !std::mem::replace(data.get_temp_mut_or(done, false), true));
    if first {
        ctx.add_plugin(TabSelects::default());
    }
}

/// The text box that has the keyboard, as it was drawn in a pass.
#[derive(Clone, Copy)]
struct FocusedBox {
    pass: u64,
    id: Id,
    chars: usize,
}

impl FocusedBox {
    fn key() -> Id {
        Id::unique("torno_focused_box")
    }
}

/// Told by the box that has the keyboard: how long its text is.
pub(crate) fn note_focused_text(ctx: &Context, id: Id, chars: usize) {
    let noted = FocusedBox { pass: ctx.cumulative_pass_nr(), id, chars };
    ctx.data_mut(|data| data.insert_temp(FocusedBox::key(), noted));
}

/// What is known of a window between passes.
#[derive(Default)]
struct Window {
    focus: Option<Id>,
    /// The frame Tab was last pressed in.
    tab: Option<u64>,
}

#[derive(Default)]
struct TabSelects {
    tab: bool,
    windows: HashMap<ViewportId, Window>,
}

impl Plugin for TabSelects {
    fn debug_name(&self) -> &'static str {
        "torno_tab_selects"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        // Here, since a box may take the key for itself later.
        self.tab |= input.events.iter().any(|event| matches!(plain_key(event), Some((Key::Tab, _))));
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let window = self.windows.entry(ctx.viewport_id()).or_default();
        let frame = ctx.cumulative_frame_nr();
        if std::mem::take(&mut self.tab) {
            window.tab = Some(frame);
        }
        let focus = ctx.memory(|memory| memory.focused());
        if std::mem::replace(&mut window.focus, focus) == focus {
            return;
        }
        // Going back, the focus arrives a frame after the key.
        let by_key = window.tab.is_some_and(|tab| frame - tab <= 1);
        let by_pointer = ctx.input(|input| input.pointer.any_down() || input.pointer.any_pressed() || input.pointer.any_released());
        if !by_key || by_pointer {
            return;
        }
        let drawn = ctx.data(|data| data.get_temp::<FocusedBox>(FocusedBox::key()));
        if let Some(text) = drawn.filter(|text| Some(text.id) == focus && text.pass == ctx.cumulative_pass_nr()) {
            select_chars(&ctx, text.id, text.chars);
        }
    }
}

/// A key pressed alone, or with Shift and nothing else.
fn plain_key(event: &Event) -> Option<(Key, bool)> {
    match event {
        Event::Key { key, pressed: true, modifiers, .. } => {
            let shift = modifiers.shift_only();
            (shift || *modifiers == Modifiers::NONE).then_some((*key, shift))
        }
        _ => None,
    }
}

/// Where a key takes the keyboard from a cell. Enter keeps the value first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKey {
    /// Enter: the cell below.
    Down,
    /// Shift+Enter: the cell above.
    Up,
    /// Tab: the next cell, or the first of the next row.
    Next,
    /// Shift+Tab: the cell before, or the last of the row above.
    Previous,
}

/// The move asked for in this pass, if the cell has the keyboard or has just had it. A key that is
/// held down asks once.
pub fn cell_key(ui: &Ui, focused: bool) -> Option<CellKey> {
    if !focused {
        return None;
    }
    // The raw events: the box itself has already taken the key from the others.
    ui.input(|input| {
        let fresh = input.raw.events.iter().filter(|event| !matches!(event, Event::Key { repeat: true, .. }));
        fresh.filter_map(plain_key).find_map(|key| match key {
            (Key::Enter, false) => Some(CellKey::Down),
            (Key::Enter, true) => Some(CellKey::Up),
            (Key::Tab, false) => Some(CellKey::Next),
            (Key::Tab, true) => Some(CellKey::Previous),
            _ => None,
        })
    })
}

/// The row and column of the cell the keyboard is on its way to.
type Target = (String, String);

fn target_id(table: Id) -> Id {
    table.with("torno_cell_target")
}

fn target(ctx: &Context, table: Id) -> Option<Target> {
    ctx.data(|data| data.get_temp(target_id(table)))
}

/// Sends the keyboard to a cell of `table`, which takes it when it is next drawn ([`landing`]).
pub fn land_in_cell(ctx: &Context, table: Id, row: &str, column: &str) {
    let to: Target = (row.to_owned(), column.to_owned());
    ctx.data_mut(|data| data.insert_temp(target_id(table), to));
}

/// Whether the keyboard is on its way to `row`, which then has to be drawn wherever it is.
pub fn landing_in_row(ctx: &Context, table: Id, row: &str) -> bool {
    target(ctx, table).is_some_and(|(to, _)| to == row)
}

/// Asked by every cell once its box is drawn. The one the keyboard was sent to takes it, with its
/// `text` selected, and comes into view.
pub fn landing(ui: &Ui, table: Id, row: &str, column: &str, response: &Response, text: &str) -> bool {
    let here = target(ui.ctx(), table).is_some_and(|to| to.0 == row && to.1 == column);
    if here {
        ui.ctx().data_mut(|data| data.remove::<Target>(target_id(table)));
        response.request_focus();
        response.scroll_to_me(None);
        select_all_text(ui.ctx(), response.id, text);
    }
    here
}

/// Leaves Tab to the cell that has the keyboard, so that the table moves it and egui does not.
pub fn keep_tab_in_cell(ui: &Ui, response: &Response) {
    if response.has_focus() {
        let mine = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, mine));
    }
}

#[cfg(test)]
#[path = "keyboard_focus_tests.rs"]
mod tests;
