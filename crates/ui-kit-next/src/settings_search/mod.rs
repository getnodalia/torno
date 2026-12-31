// SPDX-License-Identifier: MIT OR Apache-2.0
//! Search for a settings window without an index: pages are drawn as usual and each control asks
//! whether it matches. Everything is silent outside the guard [`begin`] returns.

mod keys;
mod words;

pub use keys::{
    NavHit, Reveal, follow, force_scroll, key_sink, nav, note_key_sink, remember, remember_matched, reveal_for, set_cursor, set_force_scroll,
    set_key_sink_prev, set_reveal, shift_key_sink, store_nav,
};
pub use words::{matches_text, set_former_names};

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, PoisonError};

use egui::{Context, Id, Rect, Response, RichText, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use torno_theme::Tokens;

use crate::type_face;

/// The most settings, values and blocks remembered.
const MAX_REMEMBERED: usize = 4096;
/// The most options of one setting remembered.
const MAX_CHOICES: usize = 256;

/// A setting or block: window, page, section, label.
type Key = (String, usize, String, String);

#[derive(Default)]
struct Learned {
    current: Option<String>,
    choices: Vec<String>,
}

impl Learned {
    fn matches(&self, needle: &str) -> bool {
        self.current.iter().chain(&self.choices).any(|value| words::plainly(needle, value))
    }
}

/// What holds while a search frame is open.
#[derive(Clone, Default)]
struct Frame {
    query: String,
    needle: String,
    prefix: String,
    page: usize,
    page_label: String,
    page_drawn: bool,
    section: String,
    section_drawn: bool,
    section_matched: bool,
    hits: u32,
    force: u32,
    passthrough: u32,
    heading_open: bool,
    /// Inside a card that is a result as a whole.
    owned: u32,
    redo: bool,
    /// Inside [`run_hidden`].
    hidden: u32,
    /// Results matched inside [`run_hidden`] while probing a block.
    hidden_hits: u32,
    /// The setting last asked about was not shown.
    left_out: bool,
    /// The name given to the next control.
    named: Option<String>,
    /// The setting that values are learned for.
    current: Option<String>,
    unlabelled: u32,
    outer: Vec<Option<String>>,
    stops: Vec<NavHit>,
}

impl Frame {
    fn querying(&self) -> bool {
        !self.needle.is_empty()
    }

    /// Whether results drawn now are results.
    fn counting(&self) -> bool {
        self.querying() && self.hidden == 0
    }

    fn shows_all(&self) -> bool {
        self.force > 0 || self.passthrough > 0 || self.heading_open
    }

    fn shows_everything(&self) -> bool {
        self.shows_all() || self.section_matched
    }

    fn key(&self, label: &str) -> Key {
        (self.prefix.clone(), self.page, self.section.clone(), label.chars().take(words::MAX_CHARS).collect())
    }
}

#[derive(Default)]
struct State {
    frame: Option<Frame>,
    learned: HashMap<Key, Learned>,
    /// Whether each block has had a result for the query.
    blocks: HashMap<Key, bool>,
    block_query: String,
    nav: keys::Nav,
    reveal: Option<Reveal>,
    reveal_scrolls: u8,
    /// How many times an opened result was marked.
    reveal_marks: u64,
    force_scroll: bool,
    sink_now: bool,
    sink_before: bool,
}

fn state<R>(ctx: &Context, change: impl FnOnce(&mut State) -> R) -> R {
    let shared = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<State>>>(Id::unique("torno-kit/settings-search")).clone());
    let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
    change(&mut state)
}

/// Runs `change` on the open frame.
fn open<R: Default>(ctx: &Context, change: impl FnOnce(&mut Frame) -> R) -> R {
    state(ctx, |s| s.frame.as_mut().map(change).unwrap_or_default())
}

fn shown_label(label: &str) -> String {
    torno_ui_text::tr_label(label).to_owned()
}

/// The guard of one frame of searching.
pub struct SearchFrame {
    ctx: Context,
}

impl Drop for SearchFrame {
    fn drop(&mut self) {
        if state(&self.ctx, |s| s.frame.take()).is_some_and(|f| f.redo) {
            self.ctx.request_discard("the settings search learned of another result");
        }
    }
}

pub fn begin(ui: &Ui, filter: &str, prefix: &str) -> SearchFrame {
    let query: String = filter.trim().chars().take(words::MAX_CHARS).collect::<String>().to_lowercase();
    state(ui.ctx(), |s| {
        if s.block_query != query {
            s.blocks.clear();
            s.block_query.clone_from(&query);
        }
        s.frame = Some(Frame { needle: words::needle(&query), query, prefix: prefix.to_owned(), ..Frame::default() });
    });
    SearchFrame { ctx: ui.ctx().clone() }
}

pub fn querying(ui: &Ui) -> bool {
    open(ui.ctx(), |f| f.querying())
}

pub fn hits(ui: &Ui) -> u32 {
    open(ui.ctx(), |f| f.hits)
}

pub fn query(ui: &Ui) -> String {
    open(ui.ctx(), |f| f.query.clone())
}

pub fn nav_len(ui: &Ui) -> usize {
    open(ui.ctx(), |f| f.stops.len())
}

pub fn shows_all(ui: &Ui) -> bool {
    open(ui.ctx(), |f| f.shows_everything())
}

/// How many times an opened result was marked: a row whose own control was marked is not marked
/// over it.
pub(crate) fn reveal_marks(ui: &Ui) -> u64 {
    state(ui.ctx(), |s| s.reveal_marks)
}

/// Whether notes and figures should be left out.
pub fn suppress_chrome(ui: &Ui) -> bool {
    open(ui.ctx(), |f| f.querying() && !f.shows_everything())
}

pub fn texts_hit(ui: &Ui, texts: &[&str]) -> bool {
    open(ui.ctx(), |f| f.querying() && texts.iter().any(|t| words::label(&f.needle, t)))
}

/// A child at the cursor that takes no room until placed; `invisible` draws it out of sight.
pub fn detached_child(ui: &mut Ui, salt: impl Hash + std::fmt::Debug, invisible: bool) -> Ui {
    let area = ui.available_rect_before_wrap();
    let area = if invisible { out_of_sight(area.size()) } else { area };
    let mut builder = UiBuilder::new().id_salt(salt).max_rect(area);
    if invisible {
        builder = builder.invisible();
    }
    ui.new_child(builder)
}

fn out_of_sight(size: Vec2) -> Rect {
    Rect::from_min_size(pos2(0.0, -100_000.0), vec2(crate::dimension(size.x), crate::dimension(size.y)))
}

/// Gives the child its room.
pub fn place_search_child(ui: &mut Ui, child: &Ui) {
    let used = child.min_rect();
    if used.is_finite() {
        ui.advance_cursor_after_rect(used);
    }
}

/// Places the child if it produced a result since `before`.
pub fn commit_search_child(ui: &mut Ui, child: &Ui, before: u32) {
    if hits(ui) > before {
        place_search_child(ui, child);
    }
}

#[derive(Default)]
pub struct SearchLayoutMark {
    page_drawn: bool,
    section_drawn: bool,
    hits: u32,
    stops: usize,
}

pub fn search_layout_mark(ui: &Ui) -> SearchLayoutMark {
    open(ui.ctx(), |f| SearchLayoutMark { page_drawn: f.page_drawn, section_drawn: f.section_drawn, hits: f.hits, stops: f.stops.len() })
}

/// Undoes the headings and counts since the mark.
pub fn restore_search_layout(ui: &Ui, mark: SearchLayoutMark) {
    open(ui.ctx(), |f| {
        f.page_drawn = mark.page_drawn;
        f.section_drawn = mark.section_drawn;
        f.hits = mark.hits;
        f.stops.truncate(mark.stops);
    });
}

/// Starts the count again, after a pass out of sight.
pub fn rewind_search_layout(ui: &Ui) {
    open(ui.ctx(), |f| {
        f.page_drawn = false;
        f.section_drawn = false;
        f.hits = 0;
        f.stops.clear();
    });
}

pub fn begin_page(ui: &Ui, index: usize, label: &str) {
    open(ui.ctx(), |f| {
        f.page = index;
        label.clone_into(&mut f.page_label);
        f.page_drawn = false;
        f.section.clear();
        f.section_drawn = false;
        f.section_matched = false;
        f.heading_open = false;
        f.unlabelled = 0;
    });
}

pub fn begin_section(ui: &Ui, title: &str) {
    open(ui.ctx(), |f| {
        title.clone_into(&mut f.section);
        f.section_drawn = false;
        f.section_matched = f.querying() && words::label(&f.needle, title);
        f.heading_open = false;
        f.unlabelled = 0;
    });
}

/// Shows everything until the next heading.
pub fn set_heading_open(ui: &Ui, open_: bool) {
    open(ui.ctx(), |f| f.heading_open = open_);
}

pub fn push_passthrough(ui: &Ui) {
    open(ui.ctx(), |f| f.passthrough = f.passthrough.saturating_add(1));
}

pub fn pop_passthrough(ui: &Ui) {
    open(ui.ctx(), |f| f.passthrough = f.passthrough.saturating_sub(1));
}

pub fn push_force(ui: &Ui) {
    open(ui.ctx(), |f| f.force = f.force.saturating_add(1));
}

pub fn pop_force(ui: &Ui) {
    open(ui.ctx(), |f| f.force = f.force.saturating_sub(1));
}

/// The card that follows is one result: nothing in it is a stop of its own.
pub fn push_owned(ui: &Ui) {
    open(ui.ctx(), |f| f.owned = f.owned.saturating_add(1));
}

pub fn pop_owned(ui: &Ui) {
    open(ui.ctx(), |f| f.owned = f.owned.saturating_sub(1));
}

/// A setting with several controls of its own.
pub struct BlockGate {
    /// Draw it in sight.
    pub show: bool,
    /// It is a result by itself: everything inside shows.
    pub matched: bool,
    hidden_hits_before: u32,
    key: Key,
}

/// `None` when not searching.
pub fn block_gate(ui: &Ui, label: &str, hint: Option<&str>) -> Option<BlockGate> {
    state(ui.ctx(), |s| {
        let frame = s.frame.as_mut().filter(|f| f.counting())?;
        let matched = frame.shows_everything() || words::label(&frame.needle, label) || hint.is_some_and(|h| words::label(&frame.needle, h));
        if matched {
            frame.force = frame.force.saturating_add(1);
        }
        let key = frame.key(label);
        let stays = s.blocks.get(&key).copied().unwrap_or(false);
        Some(BlockGate { show: matched || stays, matched, hidden_hits_before: frame.hidden_hits, key })
    })
}

/// After the block was drawn, in sight or not.
pub fn block_finish(ui: &Ui, gate: &BlockGate, showed: bool, hits_before: u32) {
    state(ui.ctx(), |s| {
        let Some(frame) = s.frame.as_mut() else { return };
        if gate.matched {
            frame.force = frame.force.saturating_sub(1);
        }
        let result = gate.matched || frame.hits > hits_before || (!showed && frame.hidden_hits > gate.hidden_hits_before);
        if s.blocks.len() >= MAX_REMEMBERED {
            s.blocks.clear();
        }
        let known = s.blocks.insert(gate.key.clone(), result || s.blocks.get(&gate.key).copied().unwrap_or(false));
        // A block new to the query may have learned what makes it a result; and a result found
        // out of sight needs a frame that shows it.
        frame.redo |= (known.is_none() && !result) || (result && !showed);
    });
}

/// Names the setting whose control follows.
pub fn set_control(ui: &Ui, label: &str) {
    open(ui.ctx(), |f| {
        f.named = Some(label.to_owned());
        f.current = Some(label.to_owned());
    });
}

/// Names it by its place in the section.
pub fn set_unlabelled_control(ui: &Ui) {
    open(ui.ctx(), |f| {
        f.unlabelled = f.unlabelled.saturating_add(1);
        let name = format!("\u{1}{}", f.unlabelled);
        f.named = Some(name.clone());
        f.current = Some(name);
    });
}

pub fn push_unlabelled(ui: &Ui) {
    open(ui.ctx(), |f| {
        if f.outer.len() < 32 {
            let current = f.current.clone();
            f.outer.push(current);
        }
    });
}

pub fn pop_unlabelled(ui: &Ui) {
    open(ui.ctx(), |f| {
        if let Some(current) = f.outer.pop() {
            f.current = current;
        }
    });
}

/// Changes what was learned of the current setting; asks for a redo if it now matches.
fn learn(ui: &Ui, change: impl FnOnce(&mut Learned, &str)) {
    state(ui.ctx(), |s| {
        let Some(frame) = s.frame.as_mut() else { return };
        let Some(key) = frame.current.as_ref().map(|label| frame.key(label)) else { return };
        if s.learned.len() >= MAX_REMEMBERED {
            s.learned.clear();
        }
        let learned = s.learned.entry(key).or_default();
        let matched = frame.querying() && learned.matches(&frame.needle);
        change(learned, &frame.needle);
        frame.redo |= frame.querying() && !matched && learned.matches(&frame.needle);
    });
}

fn add_choices(learned: &mut Learned, choices: &[&str]) {
    for choice in choices {
        let choice: String = choice.chars().take(words::MAX_CHARS).collect();
        if learned.choices.len() < MAX_CHOICES && !learned.choices.contains(&choice) {
            learned.choices.push(choice);
        }
    }
}

pub fn note_unlabelled(ui: &Ui, texts: &[&str]) {
    learn(ui, |learned, _| add_choices(learned, texts));
}

/// Makes the setting findable by its value.
pub fn note_current(ui: &Ui, text: &str) {
    learn(ui, |learned, _| learned.current = Some(text.chars().take(words::MAX_CHARS).collect()));
}

/// Makes the setting findable by any of its options.
pub fn note_choices(ui: &Ui, choices: &[&str]) {
    learn(ui, |learned, needle| {
        learned.choices.clear();
        add_choices(learned, choices);
        // Found by another name or its English: keep the query, which values are matched by.
        if !needle.is_empty() && !learned.matches(needle) && choices.iter().any(|c| words::label(needle, c)) {
            learned.choices.push(needle.to_owned());
        }
    });
}

/// Whether to draw the setting with these texts.
pub fn visible(ui: &mut Ui, texts: &[&str]) -> bool {
    let shown = state(ui.ctx(), |s| {
        let frame = s.frame.as_mut()?;
        let label = frame.named.take().or_else(|| texts.first().map(|t| (*t).to_owned()));
        frame.current.clone_from(&label);
        if !frame.counting() {
            if frame.querying() && frame.hidden > 0 {
                let matched = frame.shows_everything()
                    || texts.iter().any(|t| words::label(&frame.needle, t))
                    || label.is_some_and(|l| s.learned.get(&frame.key(&l)).is_some_and(|known| known.matches(&frame.needle)));
                if matched {
                    frame.hidden_hits = frame.hidden_hits.saturating_add(1);
                }
            }
            return None;
        }
        let matched = frame.shows_everything()
            || texts.iter().any(|t| words::label(&frame.needle, t))
            || label.is_some_and(|l| s.learned.get(&frame.key(&l)).is_some_and(|known| known.matches(&frame.needle)));
        frame.left_out = !matched;
        Some(matched)
    });
    match shown {
        Some(true) => {
            reveal(ui);
            true
        }
        Some(false) => false,
        None => true,
    }
}

/// Whether the setting before was left out, so its help should go too.
pub fn follows_hidden(ui: &Ui) -> bool {
    open(ui.ctx(), |f| f.counting() && f.left_out)
}

/// Asks for a redo if texts that arrived late make the setting left out a result.
pub fn recheck(ui: &Ui, texts: &[&str]) {
    open(ui.ctx(), |f| {
        f.redo |= f.counting() && f.left_out && texts.iter().any(|t| words::label(&f.needle, t));
    });
}

/// Draws the page and section names before their first result, and counts a result.
pub fn reveal(ui: &mut Ui) {
    let headings = open(ui.ctx(), |f| {
        if !f.counting() {
            if f.querying() && f.hidden > 0 {
                f.hidden_hits = f.hidden_hits.saturating_add(1);
            }
            return (None, None);
        }
        f.hits = f.hits.saturating_add(1);
        let page = (!std::mem::replace(&mut f.page_drawn, true)).then(|| f.page_label.clone());
        let section = (!std::mem::replace(&mut f.section_drawn, true)).then(|| f.section.clone());
        (page, section)
    });
    let t = Tokens::get();
    if let Some(page) = headings.0.filter(|p| !p.is_empty()) {
        ui.label(RichText::new(torno_ui_text::tr_label(&page)).font(type_face::semibold(t.font_label)).color(t.form_ink));
    }
    if let Some(section) = headings.1.filter(|s| !s.is_empty()) {
        ui.label(RichText::new(torno_ui_text::tr_label(&section)).font(type_face::semibold(t.font_caption)).color(t.form_dim));
    }
}

/// The current section draws its own heading: the page name goes above it if it is the page's
/// first, and results below do not name the section again.
pub(crate) fn announce_heading(ui: &mut Ui) {
    let page = open(ui.ctx(), |f| {
        if !f.counting() {
            return None;
        }
        f.section_drawn = true;
        (!std::mem::replace(&mut f.page_drawn, true)).then(|| f.page_label.clone())
    });
    if let Some(page) = page.filter(|p| !p.is_empty()) {
        let t = Tokens::get();
        ui.label(RichText::new(torno_ui_text::tr_label(&page)).font(type_face::semibold(t.font_label)).color(t.form_ink));
    }
}

/// The answer of a control that was not drawn.
pub fn hidden_response(ui: &mut Ui) -> Response {
    let at = Rect::from_min_size(ui.cursor().min, Vec2::ZERO);
    let id = ui.next_auto_id().with("search-hidden");
    ui.skip_ahead_auto_ids(1);
    ui.interact(at, id, Sense::hover())
}

/// Runs `add` out of sight, so that the values of its settings can be learned.
pub fn run_hidden<R>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = UiBuilder::new().id_salt(salt).max_rect(out_of_sight(vec2(480.0, 800.0))).invisible();
    let mut child = ui.new_child(builder);
    open(ui.ctx(), |f| f.hidden = f.hidden.saturating_add(1));
    let out = add(&mut child);
    open(ui.ctx(), |f| f.hidden = f.hidden.saturating_sub(1));
    out
}
