// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keyboard bookkeeping of text boxes: select all on Tab, and moving between table cells.

use egui::text::{CCursor, CCursorRange};
use egui::{Align, Context, Event, EventFilter, Id, Key, Modifiers, Response, Ui, ViewportId, text_edit::TextEditState};

/// Selects the whole text of the box `id`, caret at the end.
pub fn select_all_text(ctx: &Context, id: Id, text: &str) {
    select_chars(ctx, id, text.chars().count());
}

fn select_chars(ctx: &Context, id: Id, chars: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(chars))));
    state.store(ctx, id);
}

#[derive(Clone, Default)]
struct Tabbing {
    installed: bool,
    /// The pass in which Tab was last pressed, per viewport.
    tab_pass: std::collections::HashMap<ViewportId, u64>,
    /// The box that last held focus, per viewport.
    focused: std::collections::HashMap<ViewportId, Id>,
}

fn tabbing_id() -> Id {
    Id::unique("torno-kit/tabbing")
}

/// After this, Tab or Shift+Tab into a box of the kit selects its whole text. A click leaves the
/// caret where it was put. Calling it again does nothing.
pub fn install_keyboard_focus(ctx: &Context) {
    let first = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Tabbing>(tabbing_id());
        !std::mem::replace(&mut state.installed, true)
    });
    if !first {
        return;
    }
    ctx.on_begin_pass(
        "torno-kit keyboard focus",
        std::sync::Arc::new(|ui: &mut Ui| {
            let ctx = ui.ctx();
            let tab = ctx.input(|i| {
                i.events.iter().any(|e| matches!(e, Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.ctrl && !modifiers.command && !modifiers.alt))
            });
            if tab {
                let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
                ctx.data_mut(|d| d.get_temp_mut_or_default::<Tabbing>(tabbing_id()).tab_pass.insert(viewport, pass));
            }
        }),
    );
}

/// Text boxes of the kit report themselves every pass they hold focus.
#[allow(dead_code, reason = "called by the fields of the controls package")]
pub(crate) fn report_focused_box(ctx: &Context, id: Id, chars: usize) {
    let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
    let select = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Tabbing>(tabbing_id());
        let arrived = state.focused.insert(viewport, id) != Some(id);
        // Backwards traversal delivers focus one pass after the key.
        arrived && state.installed && state.tab_pass.get(&viewport).is_some_and(|at| pass.saturating_sub(*at) <= 1)
    });
    if select {
        select_chars(ctx, id, chars);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKey {
    Down,
    Up,
    Next,
    Previous,
}

/// The move asked of a focused cell. Reads the raw events, since the box has consumed the keys.
pub fn cell_key(ui: &Ui, focused: bool) -> Option<CellKey> {
    if !focused {
        return None;
    }
    ui.input(|input| {
        input.raw.events.iter().find_map(|event| {
            // egui has marked held keys as repeats in the raw events too.
            let Event::Key { key: key @ (Key::Enter | Key::Tab), pressed: true, repeat: false, modifiers, .. } = event else { return None };
            let shift = *modifiers == Modifiers::SHIFT;
            if !(shift || modifiers.is_none()) {
                return None;
            }
            Some(match (key, shift) {
                (Key::Enter, false) => CellKey::Down,
                (Key::Enter, true) => CellKey::Up,
                (_, false) => CellKey::Next,
                (_, true) => CellKey::Previous,
            })
        })
    })
}

#[derive(Clone, PartialEq, Eq)]
struct Landing {
    table: Id,
    row: String,
    column: String,
}

fn landing_id() -> Id {
    Id::unique("torno-kit/landing")
}

fn target(ctx: &Context) -> Option<Landing> {
    ctx.data(|d| d.get_temp(landing_id()))
}

/// Asks the cell at `row`, `column` of `table` to take the keyboard when it is next drawn.
pub fn land_in_cell(ctx: &Context, table: Id, row: &str, column: &str) {
    ctx.data_mut(|d| d.insert_temp(landing_id(), Landing { table, row: row.to_owned(), column: column.to_owned() }));
    ctx.request_repaint();
}

/// Whether a virtualised table must draw `row` even though it is scrolled away.
pub fn landing_in_row(ctx: &Context, table: Id, row: &str) -> bool {
    target(ctx).is_some_and(|t| t.table == table && t.row == row)
}

/// Each cell calls this after drawing its box. The cell asked for takes focus and returns true.
pub fn landing(ui: &Ui, table: Id, row: &str, column: &str, response: &Response, text: &str) -> bool {
    let ctx = ui.ctx();
    if !target(ctx).is_some_and(|t| t.table == table && t.row == row && t.column == column) {
        return false;
    }
    response.request_focus();
    response.scroll_to_me(Some(Align::Center));
    select_all_text(ctx, response.id, text);
    ctx.data_mut(|d| d.remove::<Landing>(landing_id()));
    true
}

/// Keeps Tab and the arrows inside the focused box (not Escape).
pub fn keep_tab_in_cell(ui: &Ui, response: &Response) {
    if response.has_focus() {
        let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
    }
}
