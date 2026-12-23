//! The keys of the search. Typing anywhere in the window searches, the arrows go through the
//! results and Enter opens the one they are at.
use super::{Host, State};
use crate::settings_search as search;
use egui::text::{CCursor, CCursorRange};
use egui::{Context, Event, Id, Key, Modifiers, TextEdit};

fn pressed(ctx: &Context, modifiers: Modifiers, key: Key) -> bool {
    ctx.input_mut(|input| input.consume_key(modifiers, key))
}

fn focus(ctx: &Context, field: Id) {
    ctx.memory_mut(|memory| memory.request_focus(field));
}

fn leave(ctx: &Context, field: Id) {
    ctx.memory_mut(|memory| memory.surrender_focus(field));
}

/// Takes what was typed in this frame, if it is not part of a shortcut.
fn take_text(ctx: &Context) -> String {
    let mut typed = String::new();
    ctx.input_mut(|input| {
        if input.modifiers.command || input.modifiers.ctrl || input.modifiers.alt {
            return;
        }
        input.events.retain(|event| match event {
            Event::Text(text) if !text.contains(char::is_control) => {
                typed.push_str(text);
                false
            }
            _ => true,
        });
    });
    typed
}

/// Reads the keys before the search `field` is drawn. Returns whether they wrote in it.
pub(super) fn read<S: Host>(ctx: &Context, host: &mut S, field: Id, prefix: &str) -> bool {
    if host.keys_captured() {
        return false;
    }
    if pressed(ctx, Modifiers::COMMAND, Key::F) {
        focus(ctx, field);
    }
    let typed = if search::key_sink(ctx) { String::new() } else { take_text(ctx) };
    if !typed.is_empty() {
        host.window().filter.push_str(&typed);
        focus(ctx, field);
    }
    if host.window_ref().searching() {
        choose(ctx, host, field, prefix);
        if host.window_ref().searching() && pressed(ctx, Modifiers::NONE, Key::Escape) {
            host.window().filter.clear();
            leave(ctx, field);
        }
    }
    !typed.is_empty()
}

/// Goes through the results, or opens one.
fn choose<S: Host>(ctx: &Context, host: &mut S, field: Id, prefix: &str) {
    let down = pressed(ctx, Modifiers::NONE, Key::ArrowDown);
    let up = !down && pressed(ctx, Modifiers::NONE, Key::ArrowUp);
    let (query, at, results) = search::nav(ctx);
    // The results are those of the last frame, maybe of something else.
    let Some(last) = results.len().checked_sub(1).filter(|_| query == host.window_ref().filter.trim().to_lowercase()) else {
        search::set_cursor(ctx, 0);
        return;
    };
    let at = at.min(last);
    if down || up {
        search::set_cursor(ctx, if down { last.min(at + 1) } else { at.saturating_sub(1) });
    } else if let Some(result) = results.get(at)
        && pressed(ctx, Modifiers::NONE, Key::Enter)
    {
        host.result_opened(result.page);
        let window = host.window();
        window.clear_search();
        window.section = result.page;
        window.reveal = Some(search::reveal_for(result.page, &result.label, prefix));
        leave(ctx, field);
    } else {
        search::set_cursor(ctx, at);
    }
}

/// Puts the caret of `field` after its `letters`, for the next ones typed.
pub(super) fn caret_to_end(ctx: &Context, field: Id, letters: usize) {
    if let Some(mut edit) = TextEdit::load_state(ctx, field) {
        edit.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(letters))));
        edit.store(ctx, field);
    }
}

/// Goes back to the page the search was started from once there is nothing to search for.
pub(super) fn follow_filter<H>(window: &mut State<H>) {
    if window.searching() {
        window.search_from.get_or_insert(window.section);
    } else if window.reveal.is_none()
        && let Some(page) = window.search_from.take()
    {
        window.section = page;
    }
}
