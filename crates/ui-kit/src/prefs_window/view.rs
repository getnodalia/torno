//! The drawing of the window.
use super::{Button, Host, Options, Page, apply_pending, hold, keys, press, search_id};
use crate::panel::PageListHooks;
use crate::settings_search as search;
use crate::{Action, BackingTooltipExt as _, Window, WindowPage};
use egui::{Context, RichText, Ui};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect, publish_target, rect_of};
use torno_ui_text::tr;

/// The width of the window, in cards.
const CARDS: f32 = 13.0 / 3.0;

/// Draws the window if it is open, and returns the button pressed. `edited` runs with what the
/// pages changed, before the button does anything.
pub fn show<S: Host>(ctx: &Context, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>, edited: impl FnOnce(&mut S)) -> Option<Button> {
    if !host.window_ref().open {
        let window = host.window();
        window.snapshot = None;
        window.clear_search();
        search::set_reveal(ctx, None);
        return None;
    }
    hold(host);
    let mark = &mut host.window().reveal;
    if mark.as_ref().is_some_and(search::Reveal::expired) {
        *mark = None;
    }
    let field_had_keys = search::shift_key_sink(ctx);
    search::set_key_sink_prev(ctx, field_had_keys);

    let pending = apply_pending(host);
    let pressed = window(ctx, host, pages, options, pending);
    publish(options.prefix);
    edited(host);
    if let Some(button) = pressed
        && let Err(reason) = press(host, pages, button)
    {
        let window = host.window();
        // A field that is wrong can be written again. Any other error has to be taken back.
        if window.confirmation_error.is_none() {
            window.restore_error = Some(reason);
        }
    }
    if host.window_ref().open && apply_pending(host) != pending {
        // Apply was drawn as it was before this frame.
        ctx.request_repaint();
    }
    pressed
}

fn window<S: Host>(ctx: &Context, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>, pending: bool) -> Option<Button> {
    let labels = &options.labels;
    let mut window = Window::new(options.id, labels.icon, labels.title)
        .cards(CARDS)
        .fields()
        .actions(labels.ok, labels.cancel, Some(labels.apply))
        .apply_enabled(pending && host.window_ref().restore_error.is_none());
    if host.keys_captured() {
        window = window.keep_open_on_escape();
    }
    let draw = |ui: &mut Ui, host: &mut S| body(ui, host, pages, options);
    let list: Vec<WindowPage<'_, S>> =
        pages.iter().map(|&Page { icon, label, group, handle, scroll, .. }| WindowPage { icon, label, group, handle, scroll, draw: &draw }).collect();
    let choose = |host: &mut S, page: usize| {
        if host.window_ref().section != page {
            host.page_left();
        }
        let window = host.window();
        window.clear_search();
        window.section = page;
    };
    let hooks = PageListHooks {
        header: &|ui, host| heading(ui, host, options),
        on_select: &choose,
        sidebar_footer: options.sidebar_footer.as_ref().map(|(height, draw)| (*height, draw as _)),
    };
    let mut page = host.window_ref().section;
    let mut defaults = false;
    let (closed, action) = window.show_pages_with_header(ctx, &mut page, &list, host, &hooks, |ui| {
        let restore = crate::button(ui, labels.restore_defaults, crate::Button::Normal).backing_on_hover_text(labels.restore_defaults_hint);
        publish_target(&format!("{}:defaults", options.prefix), restore.rect);
        defaults = restore.clicked();
    });
    match action {
        Action::Ok => Some(Button::Ok),
        Action::Apply => Some(Button::Apply),
        Action::Cancel => Some(Button::Cancel),
        Action::None if defaults => Some(Button::Defaults),
        Action::None => closed.then_some(Button::Cancel),
    }
}

/// Publishes the parts of the dialog as those of this window.
fn publish(prefix: &str) {
    const ROOMS: [(&str, &str); 2] = [("page_body", "page_body"), ("footer:actions", "actions")];
    const TARGETS: [&str; 5] = ["window", "footer", "ok", "apply", "cancel"];
    for (part, name) in ROOMS {
        if let Some(rect) = rect_of(&format!("dialog:{part}")) {
            publish_rect(&format!("{prefix}:{name}"), rect);
        }
    }
    for part in TARGETS {
        if let Some(rect) = rect_of(&format!("dialog:{part}")) {
            publish_target(&format!("{prefix}:{part}"), rect);
        }
    }
}

/// The search, in the heading of the window.
fn heading<S: Host>(ui: &mut Ui, host: &mut S, options: &Options<'_, S>) {
    let id = search_id(options.id);
    let typed = keys::read(ui.ctx(), host, id, options.prefix);
    let field = crate::preferences_search_field(ui, id, &mut host.window().filter, options.labels.search, options.prefix);
    publish_handle(&format!("{}:search", options.prefix), field.rect.center());
    if typed {
        keys::caret_to_end(ui.ctx(), id, host.window_ref().filter.chars().count());
    }
    if field.has_focus() {
        search::note_key_sink(ui.ctx());
    }
    let window = host.window();
    keys::follow_filter(window);
    search::set_force_scroll(ui.ctx(), window.searching());
    search::set_reveal(ui.ctx(), window.reveal.clone());
}

/// The name of a page after that of its group.
fn path<S>(pages: &[Page<S>], page: usize) -> String {
    let Some(name) = pages.get(page).map(|page| tr(page.label)) else { return String::new() };
    match pages.iter().take(page + 1).filter_map(|page| page.group).next_back() {
        Some(group) => format!("{} > {name}", tr(group)),
        None => name.to_owned(),
    }
}

/// The page shown, or what the search finds in all of them.
fn body<S: Host>(ui: &mut Ui, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>) {
    if let Some(notices) = options.above_page {
        notices(ui, host);
    }
    let _search = search::begin(ui, &host.window_ref().filter, options.prefix);
    if search::querying(ui) {
        results(ui, host, pages, options.labels.no_results);
    } else {
        let at = host.window_ref().section;
        if let Some(page) = pages.get(at) {
            search::begin_page(ui, at, &path(pages, at));
            (page.draw)(ui, host);
        }
    }
    search::store_nav(ui);
}

/// Draws the page `at` over the room left. Returns the ui it drew in, and how many results there
/// were before it.
fn over<S: Host>(ui: &mut Ui, host: &mut S, pages: &[Page<S>], at: usize, unseen: bool) -> (Ui, u32) {
    search::begin_page(ui, at, &path(pages, at));
    let before = search::hits(ui);
    let mut child = search::detached_child(ui, ("preferences_results", at, unseen), unseen);
    if let Some(page) = pages.get(at) {
        (page.draw)(&mut child, host);
    }
    (child, before)
}

fn results<S: Host>(ui: &mut Ui, host: &mut S, pages: &[Page<S>], none: &str) {
    // First unseen: a page with no results would paint what is no setting over the next one.
    let mut found = Vec::new();
    for at in 0..pages.len() {
        let (_, before) = over(ui, host, pages, at, true);
        if search::hits(ui) > before {
            found.push(at);
        }
    }
    search::rewind_search_layout(ui);
    for at in found {
        let (child, before) = over(ui, host, pages, at, false);
        search::commit_search_child(ui, &child, before);
    }
    if search::hits(ui) == 0 {
        let t = Tokens::get();
        ui.label(RichText::new(none).size(t.font_body).color(t.form_dim));
    }
}
