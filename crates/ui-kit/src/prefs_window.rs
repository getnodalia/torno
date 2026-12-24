//! The Preferences window: pages in a sidebar, a search through all of them, and a footer that
//! keeps or takes back what was changed.
//!
//! The settings are the [`Host`]'s, and so are the pages. The window keeps a copy of the settings
//! from when it was opened: changes are seen as they are made, and Cancel puts the copy back.
use crate::{Icon, settings_search};
use egui::{Id, Ui};

mod keys;
mod view;

pub use view::show;

/// A page of the window. Its names are keys of the texts of the interface.
pub struct Page<S> {
    pub icon: Icon<'static>,
    pub label: &'static str,
    /// The name of a group of pages, on the first of them.
    pub group: Option<&'static str>,
    /// The name its row in the sidebar is published as.
    pub handle: &'static str,
    /// It scrolls as a whole. One that doesn't has lists of its own.
    pub scroll: bool,
    pub draw: fn(&mut Ui, &mut S),
    /// Puts its settings as they are in a new install.
    pub defaults: fn(&mut S),
}

/// The texts of the window, in the language in use.
pub struct Labels<'a> {
    pub title: &'a str,
    /// The icon of the title.
    pub icon: &'a str,
    pub ok: &'a str,
    pub cancel: &'a str,
    pub apply: &'a str,
    pub search: &'a str,
    pub no_results: &'a str,
    pub restore_defaults: &'a str,
    pub restore_defaults_hint: &'a str,
}

/// What a window of preferences has of its own.
pub struct Options<'a, S> {
    pub id: Id,
    /// What its parts are published under, as `prefs:search` or `prefs:ok`.
    pub prefix: &'a str,
    pub labels: Labels<'a>,
    /// A block under the list of pages, and its height.
    pub sidebar_footer: Option<(f32, fn(&mut Ui, &mut S))>,
    /// Notices over any page.
    pub above_page: Option<fn(&mut Ui, &mut S)>,
}

/// What the footer can do, from it or from a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Ok,
    Cancel,
    Apply,
    /// Puts the page shown as in a new install.
    Defaults,
}

/// Whose preferences they are.
pub trait Host: Sized {
    /// All that the pages can change.
    type Snapshot;

    fn window(&mut self) -> &mut State<Self::Snapshot>;

    fn window_ref(&self) -> &State<Self::Snapshot>;

    fn take_snapshot(&self) -> Self::Snapshot;

    /// Whether nothing has changed since `snapshot`.
    fn matches(&self, snapshot: &Self::Snapshot) -> bool;

    /// Puts back the settings of `snapshot`. If it cannot, the window stays open to try again.
    fn restore(&mut self, snapshot: &Self::Snapshot) -> Result<(), String>;

    /// Reads the fields that are still being written, before OK and Apply. The window stays as it
    /// is if one is wrong.
    fn confirm(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Puts to use what only changes with Apply.
    fn apply(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Whether a control of a page takes every key, as one that records a shortcut.
    fn keys_captured(&self) -> bool {
        false
    }

    /// Another page is about to be shown.
    fn page_left(&mut self) {}

    /// A result of the search is about to be shown in its page.
    fn result_opened(&mut self, _page: usize) {}

    /// The window has closed, with the settings as they stay.
    fn closed(&mut self) {}
}

/// The window, as its host keeps it.
pub struct State<H> {
    pub open: bool,
    /// The page shown.
    pub section: usize,
    /// What is searched for.
    pub filter: String,
    /// The page the search was started from, to go back to it.
    search_from: Option<usize>,
    /// The result that was opened, while it is marked.
    reveal: Option<settings_search::Reveal>,
    /// The settings Cancel puts back.
    snapshot: Option<H>,
    /// Why the last changes could not be taken back or put to use. Until they are, the window
    /// only takes them back.
    restore_error: Option<String>,
    /// Why a field could not be read.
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
    /// Opens the window at `page`, or at the last of its `pages`.
    pub fn open_at(&mut self, page: usize, pages: usize) {
        self.section = page.min(pages.saturating_sub(1));
        self.open = true;
    }

    pub fn snapshot(&self) -> Option<&H> {
        self.snapshot.as_ref()
    }

    pub fn restore_error(&self) -> Option<&str> {
        self.restore_error.as_deref()
    }

    /// Leaves the search, with no mark on what it found.
    pub fn clear_search(&mut self) {
        self.filter.clear();
        (self.search_from, self.reveal) = (None, None);
    }

    fn searching(&self) -> bool {
        !self.filter.trim().is_empty()
    }

    /// Keeps the mark of an opened result for as long as a test needs it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn keep_reveal_visible(&mut self) -> bool {
        if let Some(reveal) = &mut self.reveal {
            reveal.until = f64::INFINITY;
        }
        self.reveal.is_some()
    }
}

/// The id of the search of the window `window`.
pub fn search_id(window: Id) -> Id {
    window.with("search")
}

/// Copies the settings, unless there is a copy already.
pub fn hold<S: Host>(host: &mut S) {
    if host.window_ref().snapshot.is_none() {
        host.window().snapshot = Some(host.take_snapshot());
    }
}

/// Whether something has changed since the copy was made.
pub fn apply_pending<S: Host>(host: &S) -> bool {
    host.window_ref().snapshot().is_some_and(|before| !host.matches(before))
}

/// Does what `button` says, or tells why it cannot.
pub fn press<S: Host>(host: &mut S, pages: &[Page<S>], button: Button) -> Result<(), String> {
    host.window().confirmation_error = None;
    let stuck = host.window_ref().restore_error.is_some();
    if !stuck && matches!(button, Button::Ok | Button::Apply) {
        host.confirm().inspect_err(|reason| host.window().confirmation_error = Some(reason.clone()))?;
    }
    match button {
        Button::Ok => close(host, false),
        Button::Cancel => close(host, true),
        Button::Apply if stuck => {}
        Button::Apply => {
            host.apply()?;
            host.window().snapshot = Some(host.take_snapshot());
        }
        Button::Defaults => {
            if let Some(page) = pages.get(host.window_ref().section) {
                (page.defaults)(host);
            }
        }
    }
    Ok(())
}

/// Closes the window. The changes are taken back if `revert`, or if there was an error with them.
pub fn close<S: Host>(host: &mut S, revert: bool) {
    let window = host.window();
    let revert = revert || window.restore_error.is_some();
    let before = window.snapshot.take();
    if let Some(before) = before.filter(|_| revert)
        && let Err(reason) = host.restore(&before)
    {
        let window = host.window();
        window.open = true;
        window.snapshot = Some(before);
        window.restore_error = Some(reason);
        return;
    }
    let window = host.window();
    *window = State { section: window.section, ..State::default() };
    host.closed();
}

#[cfg(test)]
#[path = "prefs_window_tests.rs"]
mod tests;
