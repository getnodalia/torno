// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generic transactional preferences window shell with snapshot/apply/restore, keyboard routing,
//! and cross-page search.

mod keys;
mod view;

use egui::{Context, Id, Ui};

use crate::Icon;
use crate::settings_search::{self as search, Reveal};

/// One page registered in a [`show`] preferences window.
pub struct Page<S> {
    pub icon: Icon<'static>,
    pub label: &'static str,
    pub group: Option<&'static str>,
    pub handle: &'static str,
    pub scroll: bool,
    pub draw: fn(&mut Ui, &mut S),
    pub defaults: fn(&mut S),
}

/// Translated UI strings owned by the host and rendered by the preferences window chrome.
pub struct Labels<'a> {
    pub title: &'a str,
    pub icon: &'a str,
    pub ok: &'a str,
    pub cancel: &'a str,
    pub apply: &'a str,
    pub search: &'a str,
    pub no_results: &'a str,
    pub restore_defaults: &'a str,
    pub restore_defaults_hint: &'a str,
}

/// Per-window configuration passed to [`show`].
pub struct Options<'a, S> {
    pub id: Id,
    pub prefix: &'a str,
    pub labels: Labels<'a>,
    pub sidebar_footer: Option<(f32, fn(&mut Ui, &mut S))>,
    pub above_page: Option<fn(&mut Ui, &mut S)>,
    /// Closing the window keeps what was changed, and its footer says so. Without it the window
    /// is answered with OK, Cancel and Apply.
    pub live: Option<Live<'a>>,
}

/// The words of a window whose changes apply as they are made.
#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub note: &'a str,
    pub undo: &'a str,
}

/// Footer action button pressed by the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Ok,
    Cancel,
    Apply,
    Defaults,
    /// Everything back to how it was when the window opened, with the window still open.
    Undo,
}

/// Host callbacks driving snapshot/apply/restore transactions and lifecycle hooks.
pub trait Host: Sized {
    type Snapshot;

    fn window(&mut self) -> &mut State<Self::Snapshot>;
    fn window_ref(&self) -> &State<Self::Snapshot>;
    fn take_snapshot(&self) -> Self::Snapshot;
    fn matches(&self, snapshot: &Self::Snapshot) -> bool;
    fn restore(&mut self, snapshot: &Self::Snapshot) -> Result<(), String>;

    fn confirm(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn apply(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn keys_captured(&self) -> bool {
        false
    }

    fn page_left(&mut self) {}

    fn result_opened(&mut self, _page: usize) {}

    fn closed(&mut self) {}
}

/// Persistent preferences window state held by the host across frames.
pub struct State<H> {
    pub open: bool,
    pub section: usize,
    pub filter: String,
    search_from: Option<usize>,
    reveal: Option<Reveal>,
    snapshot: Option<H>,
    restore_error: Option<String>,
    confirmation_error: Option<String>,
}

impl<H> Default for State<H> {
    fn default() -> Self {
        Self {
            open: false,
            section: 0,
            filter: String::new(),
            search_from: None,
            reveal: None,
            snapshot: None,
            restore_error: None,
            confirmation_error: None,
        }
    }
}

impl<H> State<H> {
    /// Opens the window at `page`, clamping hostile indices into `0..pages`.
    pub fn open_at(&mut self, page: usize, pages: usize) {
        self.section = page.min(pages.saturating_sub(1));
        self.open = true;
    }

    /// Returns the baseline snapshot captured when the window opened or last applied.
    pub fn snapshot(&self) -> Option<&H> {
        self.snapshot.as_ref()
    }

    /// Returns the active restore/apply failure message blocking commits, if any.
    pub fn restore_error(&self) -> Option<&str> {
        self.restore_error.as_deref()
    }

    /// Clears the active search query, return-page memory, and reveal highlight.
    pub fn clear_search(&mut self) {
        self.filter.clear();
        self.search_from = None;
        self.reveal = None;
    }

    /// Extends an active reveal highlight indefinitely for deterministic headless tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn keep_reveal_visible(&mut self) -> bool {
        if let Some(reveal) = &mut self.reveal {
            reveal.until = f64::INFINITY;
        }
        self.reveal.is_some()
    }

    fn searching(&self) -> bool {
        !self.filter.trim().is_empty()
    }
}

/// Returns the deterministic search text-edit ID associated with `window`.
pub fn search_id(window: Id) -> Id {
    window.with("search")
}

/// Captures a baseline snapshot if the window does not already hold one.
pub fn hold<S: Host>(host: &mut S) {
    if host.window_ref().snapshot.is_none() {
        let snap = host.take_snapshot();
        host.window().snapshot = Some(snap);
    }
}

/// Returns true when the host's live state differs from its held baseline snapshot.
pub fn apply_pending<S: Host>(host: &S) -> bool {
    host.window_ref().snapshot().is_some_and(|before| !host.matches(before))
}

/// Executes a footer button action against `host` and `pages`.
pub fn press<S: Host>(host: &mut S, pages: &[Page<S>], button: Button) -> Result<(), String> {
    host.window().confirmation_error = None;
    let stuck = host.window_ref().restore_error.is_some();

    if !stuck
        && matches!(button, Button::Ok | Button::Apply)
        && let Err(reason) = host.confirm()
    {
        host.window().confirmation_error = Some(reason.clone());
        return Err(reason);
    }

    match button {
        Button::Ok => {
            close(host, false);
            Ok(())
        }
        Button::Cancel => {
            close(host, true);
            Ok(())
        }
        Button::Apply if stuck => Ok(()),
        Button::Apply => {
            host.apply()?;
            let snap = host.take_snapshot();
            host.window().snapshot = Some(snap);
            Ok(())
        }
        Button::Undo => {
            let Some(before) = host.window().snapshot.take() else {
                return Ok(());
            };
            let undone = host.restore(&before);
            host.window().snapshot = Some(before);
            undone
        }
        Button::Defaults => {
            let section = host.window_ref().section;
            if let Some(page) = pages.get(section) {
                (page.defaults)(host);
            }
            Ok(())
        }
    }
}

/// Closes the preferences window, optionally reverting to the held snapshot.
pub fn close<S: Host>(host: &mut S, revert: bool) {
    let should_revert = revert || host.window_ref().restore_error.is_some();
    let before = host.window().snapshot.take();

    if should_revert
        && let Some(snap) = before
        && let Err(reason) = host.restore(&snap)
    {
        let window = host.window();
        window.open = true;
        window.snapshot = Some(snap);
        window.restore_error = Some(reason);
        return;
    }

    let last_section = host.window_ref().section;
    *host.window() = State { section: last_section, ..State::default() };
    host.closed();
}

/// Renders the preferences window when open, runs live `edited` hook, and dispatches any clicked button.
pub fn show<S: Host>(ctx: &Context, host: &mut S, pages: &[Page<S>], options: &Options<'_, S>, edited: impl FnOnce(&mut S)) -> Option<Button> {
    if !host.window_ref().open {
        let window = host.window();
        window.snapshot = None;
        window.clear_search();
        search::set_reveal(ctx, None);
        return None;
    }

    hold(host);
    if host.window_ref().reveal.as_ref().is_some_and(Reveal::expired) {
        host.window().reveal = None;
    }

    let had = search::shift_key_sink(ctx);
    search::set_key_sink_prev(ctx, had);

    let pending = apply_pending(host);
    let pressed = view::show(ctx, host, pages, options, pending);
    view::publish(options.prefix);

    edited(host);

    if let Some(button) = pressed
        && let Err(reason) = press(host, pages, button)
        && host.window_ref().confirmation_error.is_none()
    {
        host.window().restore_error = Some(reason);
    }

    if host.window_ref().open && apply_pending(host) != pending {
        ctx.request_repaint();
    }

    pressed
}
