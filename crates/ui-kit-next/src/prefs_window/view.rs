// SPDX-License-Identifier: MIT OR Apache-2.0
//! Paged preferences window shell, two-pass cross-page search rendering, and prefix registry mirroring.

use egui::{Context, RichText, Ui};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target, rect_of};

use super::keys;
use super::{Button, Host, Options, Page, search_id};
use crate::actions::Action;
use crate::panel::{PageListHooks, Window, WindowPage};
use crate::{BackingTooltipExt as _, settings_search as search};

const CARDS: f32 = 13.0 / 3.0;

fn page_path<S>(pages: &[Page<S>], index: usize) -> String {
    let Some(page) = pages.get(index) else {
        return String::new();
    };
    let name = torno_ui_text::tr(page.label);
    let group = pages.get(..=index).and_then(|slice| slice.iter().rev().find_map(|p| p.group));
    match group {
        Some(g) => format!("{} > {name}", torno_ui_text::tr(g)),
        None => name.to_owned(),
    }
}

fn over<S: Host>(ui: &mut Ui, host: &mut S, pages: &[Page<S>], at: usize, unseen: bool) {
    let Some(page) = pages.get(at) else {
        return;
    };
    let before = search::hits(ui);
    let mut child = search::detached_child(ui, ("preferences_results", at, unseen), unseen);
    search::begin_page(&child, at, &page_path(pages, at));
    (page.draw)(&mut child, host);
    if !unseen {
        search::commit_search_child(ui, &child, before);
    }
}

fn draw_body<S: Host>(ui: &mut Ui, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>) {
    if let Some(notices) = options.above_page {
        notices(ui, host);
    }

    let filter = host.window_ref().filter.clone();
    let _guard = search::begin(ui, &filter, options.prefix);

    if !search::querying(ui) {
        let at = host.window_ref().section;
        if let Some(page) = pages.get(at) {
            search::begin_page(ui, at, &page_path(pages, at));
            (page.draw)(ui, host);
        }
    } else {
        let mut found = Vec::new();
        for at in 0..pages.len() {
            let before = search::hits(ui);
            over(ui, host, pages, at, true);
            if search::hits(ui) > before {
                found.push(at);
            }
        }
        search::rewind_search_layout(ui);
        for at in found {
            over(ui, host, pages, at, false);
        }
        if search::hits(ui) == 0 {
            let t = Tokens::get();
            ui.label(RichText::new(options.labels.no_results).size(t.font_body).color(t.form_dim));
        }
    }

    search::store_nav(ui);
}

pub(super) fn show<S: Host>(ctx: &Context, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>, pending: bool) -> Option<Button> {
    let field_id = search_id(options.id);
    let mut selected = host.window_ref().section;
    let apply_ok = pending && host.window_ref().restore_error().is_none();

    let mut window = Window::new(options.id, options.labels.icon, options.labels.title)
        .cards(CARDS)
        .fields()
        .actions(options.labels.ok, options.labels.cancel, Some(options.labels.apply))
        .apply_enabled(apply_ok);
    if host.keys_captured() {
        window = window.keep_open_on_escape();
    }

    let draw_page = |ui: &mut Ui, host: &mut S| draw_body(ui, host, pages, options);
    let window_pages: Vec<WindowPage<'_, S>> = pages
        .iter()
        .map(|page| WindowPage { icon: page.icon, label: page.label, group: page.group, handle: page.handle, scroll: page.scroll, draw: &draw_page })
        .collect();

    let draw_header = |ui: &mut Ui, host: &mut S| {
        keys::heading(ui, host, field_id, options.labels.search, options.prefix);
    };
    let on_select = |host: &mut S, page: usize| {
        if host.window_ref().section != page {
            host.page_left();
        }
        let w = host.window();
        w.clear_search();
        w.section = page;
    };
    let sidebar_footer_fn = options.sidebar_footer.map(|(_, f)| f);
    let draw_sidebar_footer = |ui: &mut Ui, host: &mut S| {
        if let Some(f) = sidebar_footer_fn {
            f(ui, host);
        }
    };
    let hooks = PageListHooks {
        header: &draw_header,
        on_select: &on_select,
        sidebar_footer: options.sidebar_footer.map(|(h, _)| (h, &draw_sidebar_footer as &dyn Fn(&mut Ui, &mut S))),
    };

    let mut defaults_clicked = false;
    let (closed, action) = window.show_pages_with_header(ctx, &mut selected, &window_pages, host, &hooks, |ui| {
        let restore =
            crate::button(ui, options.labels.restore_defaults, crate::Button::Normal).backing_on_hover_text(options.labels.restore_defaults_hint);
        publish_target(&format!("{}:defaults", options.prefix), restore.rect);
        defaults_clicked = restore.clicked();
    });

    match action {
        Action::Ok => Some(Button::Ok),
        Action::Apply => Some(Button::Apply),
        Action::Cancel => Some(Button::Cancel),
        Action::None if defaults_clicked => Some(Button::Defaults),
        Action::None if closed => Some(Button::Cancel),
        Action::None => None,
    }
}

/// Mirrors `dialog:*` registry entries published by `Window` under `prefix`.
pub(super) fn publish(prefix: &str) {
    for (src, dst) in [("dialog:page_body", "page_body"), ("dialog:footer:actions", "actions")] {
        if let Some(rect) = rect_of(src) {
            publish_rect(&format!("{prefix}:{dst}"), rect);
        }
    }
    for (src, dst) in
        [("dialog:window", "window"), ("dialog:footer", "footer"), ("dialog:ok", "ok"), ("dialog:apply", "apply"), ("dialog:cancel", "cancel")]
    {
        if let Some(rect) = rect_of(src) {
            publish_target(&format!("{prefix}:{dst}"), rect);
        }
    }
}
