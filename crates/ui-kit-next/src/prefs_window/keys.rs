// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keyboard routing, type-to-search, result navigation, and caret placement for the preferences window.

use egui::text::{CCursor, CCursorRange};
use egui::{Context, Event, Id, Key, Modifiers, TextEdit, Ui};
use torno_ui_registry::publish_handle;

use super::{Host, State};
use crate::settings_search as search;

fn choose<S: Host>(ctx: &Context, host: &mut S, field_id: Id, prefix: &str) {
    let (down, up) = ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            (true, false)
        } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            (false, true)
        } else {
            (false, false)
        }
    });

    let (query, at, results) = search::nav(ctx);
    let expected = host.window_ref().filter.trim().to_lowercase();
    if results.is_empty() || query != expected {
        search::set_cursor(ctx, 0);
        return;
    }

    let last = results.len() - 1;
    let at = at.min(last);

    if down || up {
        let next = if down { last.min(at + 1) } else { at.saturating_sub(1) };
        search::set_cursor(ctx, next);
    } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
        && let Some(result) = results.get(at)
    {
        let page = result.page;
        let label = result.label.clone();
        host.result_opened(page);
        let window = host.window();
        window.clear_search();
        window.section = page;
        window.reveal = Some(search::reveal_for(page, &label, prefix));
        ctx.memory_mut(|m| m.surrender_focus(field_id));
    } else {
        search::set_cursor(ctx, at);
    }
}

/// Processes Cmd+F, type-to-search, search navigation arrows/Enter, and Escape-clears-search.
/// Returns `true` when printable text was appended into the filter via type-to-search.
pub(super) fn read<S: Host>(ctx: &Context, host: &mut S, field_id: Id, prefix: &str) -> bool {
    if host.keys_captured() {
        return false;
    }

    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
        ctx.memory_mut(|m| m.request_focus(field_id));
    }

    let mut typed = String::new();
    // Typing belongs to whichever text box has the keyboard, such as a slider's number.
    if !search::key_sink(ctx) && !ctx.text_edit_focused() {
        ctx.input_mut(|i| {
            if !(i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt) {
                let mut kept = Vec::with_capacity(i.events.len());
                for event in i.events.drain(..) {
                    match &event {
                        Event::Text(text) if !text.contains(char::is_control) => typed.push_str(text),
                        _ => kept.push(event),
                    }
                }
                i.events = kept;
            }
        });
        if !typed.is_empty() {
            host.window().filter.push_str(&typed);
            ctx.memory_mut(|m| m.request_focus(field_id));
        }
    }

    if host.window_ref().searching() {
        choose(ctx, host, field_id, prefix);
        if host.window_ref().searching() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            host.window().filter.clear();
            ctx.memory_mut(|m| m.surrender_focus(field_id));
        }
    }

    !typed.is_empty()
}

/// Renders the header search field, moves caret to the end after type-to-search, and syncs reveal state.
pub(super) fn heading<S: Host>(ui: &mut Ui, host: &mut S, field_id: Id, hint: &str, prefix: &str) {
    let ctx = ui.ctx().clone();
    crate::actions::settings_window_shown(ui);
    let typed = read(&ctx, host, field_id, prefix);
    let field = crate::preferences_search_field(ui, field_id, &mut host.window().filter, hint, prefix);
    publish_handle(&format!("{prefix}:search"), field.rect.center());

    if typed {
        let end = host.window_ref().filter.chars().count();
        if let Some(mut state) = TextEdit::load_state(&ctx, field_id) {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(end))));
            TextEdit::store_state(&ctx, field_id, state);
        }
    }

    if field.has_focus() {
        search::note_key_sink(&ctx);
    }

    let window = host.window();
    follow_filter(window);
    search::set_force_scroll(&ctx, window.searching());
    search::set_reveal(&ctx, window.reveal.clone());
}

fn follow_filter<H>(window: &mut State<H>) {
    if window.searching() {
        window.search_from.get_or_insert(window.section);
    } else if window.reveal.is_none()
        && let Some(page) = window.search_from.take()
    {
        window.section = page;
    }
}
