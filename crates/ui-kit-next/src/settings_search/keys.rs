// SPDX-License-Identifier: MIT OR Apache-2.0
//! Walking the results with the arrow keys, showing an opened one, and where typing goes.

use egui::{Align, Context, Rect, Stroke, StrokeKind, Ui};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::{State, shown_label, state, words};
use crate::style;

/// How long an opened result stays marked, in seconds.
const MARKED_FOR: f64 = 0.9;

/// A result the arrow keys can stop at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavHit {
    pub page: usize,
    pub label: String,
}

#[derive(Default)]
pub(super) struct Nav {
    query: String,
    cursor: usize,
    moved: bool,
    stops: Vec<NavHit>,
}

/// The query, the cursor and the stops of the last frame stored.
pub fn nav(ctx: &Context) -> (String, usize, Vec<NavHit>) {
    state(ctx, |s| (s.nav.query.clone(), s.nav.cursor, s.nav.stops.clone()))
}

pub fn set_cursor(ctx: &Context, cursor: usize) {
    state(ctx, |s| {
        s.nav.moved |= s.nav.cursor != cursor;
        s.nav.cursor = cursor;
    });
}

/// Keeps this frame's query and stops for the next.
pub fn store_nav(ui: &Ui) {
    state(ui.ctx(), |s| {
        let Some(frame) = &s.frame else { return };
        s.nav.query.clone_from(&frame.query);
        s.nav.stops.clone_from(&frame.stops);
        if s.nav.cursor >= s.nav.stops.len() {
            s.nav.cursor = 0;
        }
        s.nav.moved = false;
    });
}

pub fn remember(ui: &mut Ui, label: &str, rect: Rect) {
    remember_matched(ui, label, None, rect);
}

/// Makes a shown result a stop; `hint` is more text that finds it.
pub fn remember_matched(ui: &mut Ui, label: &str, hint: Option<&str>, rect: Rect) {
    if !ui.is_visible() {
        return;
    }
    let current = state(ui.ctx(), |s: &mut State| {
        let shows_all = s.frame.as_ref().is_some_and(super::Frame::shows_everything);
        let (cursor, moved) = (s.nav.cursor, s.nav.moved);
        let frame = s.frame.as_mut()?;
        if !frame.counting() || frame.owned > 0 {
            return None;
        }
        let matched = shows_all || words::label(&frame.needle, label) || hint.is_some_and(|h| words::label(&frame.needle, h));
        if !matched {
            return None;
        }
        frame.stops.push(NavHit { page: frame.page, label: label.to_owned() });
        (frame.stops.len() - 1 == cursor).then(|| (frame.prefix.clone(), moved))
    });
    if let Some((prefix, moved)) = current {
        mark(ui, rect);
        publish_target(&format!("{prefix}:search:current"), rect);
        if moved {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
    }
}

fn mark(ui: &Ui, rect: Rect) {
    let t = Tokens::get();
    let area = rect.expand2(egui::vec2(t.space_4, t.space_2));
    let fill = t.form_primary.gamma_multiply(style::SEARCH_MARK);
    ui.painter().rect(area, style::control_radius(&t), fill, Stroke::new(style::LINE, t.form_primary), StrokeKind::Outside);
}

/// A result that was opened, to be scrolled to and marked.
#[derive(Clone)]
pub struct Reveal {
    pub page: usize,
    pub label: String,
    pub until: f64,
    pub prefix: String,
}

fn now() -> f64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

impl Reveal {
    pub fn expired(&self) -> bool {
        now() >= self.until
    }
}

pub fn reveal_for(page: usize, label: &str, prefix: &str) -> Reveal {
    Reveal { page, label: label.to_owned(), until: now() + MARKED_FOR, prefix: prefix.to_owned() }
}

pub fn set_reveal(ctx: &Context, reveal: Option<Reveal>) {
    state(ctx, |s| {
        s.reveal = reveal;
        // Twice, since the first frame may still be settling its layout.
        s.reveal_scrolls = 2;
    });
}

/// Scrolls to and marks the opened result, if this is it.
pub fn follow(ui: &Ui, label: &str, rect: Rect) {
    let marked = state(ui.ctx(), |s| {
        let reveal = s.reveal.as_ref()?;
        if reveal.expired() {
            s.reveal = None;
            return None;
        }
        if let Some(frame) = &s.frame
            && (reveal.page != frame.page || reveal.prefix != frame.prefix)
        {
            return None;
        }
        let same = words::fold(&reveal.label) == words::fold(label) || words::fold(&reveal.label) == words::fold(&shown_label(label));
        if !same {
            return None;
        }
        let scroll = s.reveal_scrolls > 0;
        s.reveal_scrolls = s.reveal_scrolls.saturating_sub(1);
        s.reveal_marks = s.reveal_marks.wrapping_add(1);
        Some((reveal.prefix.clone(), scroll, reveal.until - now()))
    });
    if let Some((prefix, scroll, left)) = marked {
        if scroll {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        mark(ui, rect);
        publish_target(&format!("{prefix}:revealed"), rect);
        // Wake up to take the mark away.
        if let Ok(left) = std::time::Duration::try_from_secs_f64(left.max(0.0)) {
            ui.ctx().request_repaint_after(left);
        }
    }
}

/// Whether the wheel must move the page wherever the pointer is.
pub fn force_scroll(ctx: &Context) -> bool {
    state(ctx, |s| s.force_scroll)
}

pub fn set_force_scroll(ctx: &Context, on: bool) {
    state(ctx, |s| s.force_scroll = on);
}

/// A field of the settings has the keyboard in this frame.
pub fn note_key_sink(ctx: &Context) {
    state(ctx, |s| s.sink_now = true);
}

/// Takes this frame's answer, once a frame.
pub fn shift_key_sink(ctx: &Context) -> bool {
    state(ctx, |s| std::mem::take(&mut s.sink_now))
}

pub fn set_key_sink_prev(ctx: &Context, held: bool) {
    state(ctx, |s| s.sink_before = held);
}

/// Whether a field had the keyboard last frame.
pub fn key_sink(ctx: &Context) -> bool {
    state(ctx, |s| s.sink_before)
}
