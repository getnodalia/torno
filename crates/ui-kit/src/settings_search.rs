//! The search of a settings window, as that of the Preferences.
//!
//! Nothing is listed for it: a page is drawn as always, and each control asks here whether it is
//! [`visible`]. One found by its words, by those of its section or by the value it has is drawn
//! under the names of its page and section, and the rest are not. What a control can be set to is
//! only known by drawing it, so those not found are drawn out of sight, and the page is drawn
//! again in the same frame when one of them turns out to match.
use egui::{Align, Context, Id, Layout, Pos2, Rect, Response, RichText, Sense, Ui, UiBuilder, Vec2, vec2};
use std::collections::HashMap;
use std::hash::Hash;
use torno_theme::Tokens;

mod keys;
mod words;

pub use keys::{
    NavHit, Reveal, follow, force_scroll, key_sink, nav, note_key_sink, remember, remember_matched, reveal_for, set_cursor, set_force_scroll,
    set_key_sink_prev, set_reveal, shift_key_sink, store_nav,
};
pub use words::matches_text;

/// The most letters read of what is typed or of the value of a control.
const LONGEST: usize = 256;

/// The name over a group of results. It is drawn with the first of them.
#[derive(Clone, Default)]
struct Heading {
    name: String,
    drawn: bool,
}

impl Heading {
    fn new(name: &str) -> Self {
        Self { name: name.to_owned(), drawn: false }
    }

    /// The name, the first time it has to be drawn.
    fn take(&mut self) -> Option<String> {
        let first = !self.drawn && !self.name.is_empty();
        self.drawn |= first;
        first.then(|| self.name.clone())
    }
}

/// The setting being drawn.
#[derive(Clone)]
struct Setting {
    key: Id,
    label: String,
}

/// Why everything is drawn for now, found or not.
#[derive(Clone, Default)]
struct Whole {
    section: bool,
    block: bool,
    heading: bool,
    /// How many callers ask for it, one inside another.
    forced: u32,
    /// How many rows that were found are being drawn.
    rows: u32,
}

impl Whole {
    fn any(&self) -> bool {
        self.section || self.block || self.heading || self.forced > 0 || self.rows > 0
    }
}

/// What one drawing of the page has found.
#[derive(Clone, Default)]
struct Found {
    results: u32,
    /// The results the arrow keys stop at, in the order they are drawn.
    stops: Vec<NavHit>,
    /// Something drawn out of sight matched.
    inside: bool,
    /// The page has to be drawn again to show it.
    again: bool,
}

/// One drawing of a page.
#[derive(Clone, Default)]
struct Pass {
    /// What the names published start with.
    prefix: String,
    page_at: usize,
    page: Heading,
    section: Heading,
    setting: Option<Setting>,
    /// How many settings with no label the section has so far.
    unnamed: u32,
    whole: Whole,
    /// How many of the callers are drawing out of sight.
    hidden: u32,
    /// How many of the callers are drawing a row with no label.
    in_unnamed: u32,
    found: Found,
    /// The uis around the last control, from the inside out, when it was not drawn.
    left_out: Option<Vec<Id>>,
}

/// What is kept from a drawing to the next.
#[derive(Clone, Default)]
struct Search {
    query: String,
    /// The page is being drawn. Outside of it the search says nothing.
    pass: Option<Pass>,
    /// What each setting said of itself while it was drawn out of sight.
    learned: HashMap<Id, String>,
    /// The blocks drawn with this query, and whether something in each matched.
    blocks: HashMap<Id, bool>,
}

impl Search {
    fn id() -> Id {
        Id::unique("settings_search")
    }

    fn matches(&self, text: &str) -> bool {
        words::matches(&self.query, text)
    }

    fn learned_matches(&self, key: Id) -> bool {
        self.learned.get(&key).is_some_and(|text| words::says(&self.query, text))
    }
}

impl Pass {
    /// Tells a setting from those of the same name in other places.
    fn key(&self, label: &str) -> Id {
        Id::unique((&self.page.name, &self.section.name, label))
    }

    fn enter(&mut self, label: String) {
        self.setting = Some(Setting { key: self.key(&label), label });
    }

    fn key_now(&self) -> Option<Id> {
        self.setting.as_ref().map(|setting| setting.key)
    }

    /// Asks for the page to be drawn again, as something out of sight has to be seen.
    fn found_inside(&mut self) {
        self.found.inside = true;
        self.found.again = true;
    }
}

/// Runs `f` while a page is being drawn. It must not touch the context: its data is locked.
fn during<R>(ui: &Ui, f: impl FnOnce(&mut Search, &mut Pass) -> R) -> Option<R> {
    ui.ctx().data_mut(|data| {
        let search = data.get_temp_mut_or_default::<Search>(Search::id());
        // Taken out so that both can be written at once.
        let mut pass = search.pass.take()?;
        let result = f(search, &mut pass);
        search.pass = Some(pass);
        Some(result)
    })
}

/// [`during`], for what only looks at the drawing.
fn ask<R: Default>(ui: &Ui, f: impl FnOnce(&Search, &Pass) -> R) -> R {
    ui.ctx()
        .data(|data| {
            let search = data.get_temp::<Search>(Search::id())?;
            let pass = search.pass.as_ref()?;
            Some(f(&search, pass))
        })
        .unwrap_or_default()
}

/// The drawing of a page, until it is dropped.
pub struct SearchFrame {
    ctx: Context,
}

impl Drop for SearchFrame {
    fn drop(&mut self) {
        let pass = self.ctx.data_mut(|data| data.get_temp_mut_or_default::<Search>(Search::id()).pass.take());
        if pass.is_some_and(|pass| pass.found.again) {
            self.ctx.request_discard("a setting out of sight matches the search");
        }
    }
}

/// Starts the drawing of the pages with what is typed in the search, which is nothing when they
/// are drawn whole. The names published start with `prefix`.
pub fn begin(ui: &Ui, filter: &str, prefix: &str) -> SearchFrame {
    let query = filter.trim().chars().take(LONGEST).collect::<String>().to_lowercase();
    ui.ctx().data_mut(|data| {
        let search = data.get_temp_mut_or_default::<Search>(Search::id());
        if search.query != query {
            search.query = query;
            search.blocks.clear();
        }
        search.pass = Some(Pass { prefix: prefix.to_owned(), ..Pass::default() });
    });
    SearchFrame { ctx: ui.ctx().clone() }
}

/// Whether something is being searched for.
pub fn querying(ui: &Ui) -> bool {
    ask(ui, |search, _| !search.query.is_empty())
}

/// How many results have been drawn.
pub fn hits(ui: &Ui) -> u32 {
    ask(ui, |_, pass| pass.found.results)
}

/// What is being searched for, in lower case.
pub fn query(ui: &Ui) -> String {
    ask(ui, |search, _| search.query.clone())
}

/// How many results the arrow keys stop at so far.
pub fn nav_len(ui: &Ui) -> usize {
    ask(ui, |_, pass| pass.found.stops.len())
}

/// Whether everything is drawn for now, found or not.
pub fn shows_all(ui: &Ui) -> bool {
    ask(ui, |_, pass| pass.whole.any())
}

/// Whether to leave out what is no setting, as notes and figures.
pub fn suppress_chrome(ui: &Ui) -> bool {
    querying(ui) && !shows_all(ui)
}

/// Whether any of `texts` matches.
pub fn texts_hit(ui: &Ui, texts: &[&str]) -> bool {
    ask(ui, |search, _| texts.iter().any(|text| search.matches(text)))
}

/// A ui over the room left in `ui` that takes none of it until [`commit_search_child`]. One that
/// is `invisible` only counts what it has.
pub fn detached_child(ui: &mut Ui, salt: impl Hash + std::fmt::Debug, invisible: bool) -> Ui {
    let room = UiBuilder::new().id_salt(salt).max_rect(ui.available_rect_before_wrap()).layout(Layout::top_down(Align::Min));
    ui.new_child(if invisible { room.invisible() } else { room })
}

/// Gives `child` its room if it drew more results than the `before` there were.
pub fn commit_search_child(ui: &mut Ui, child: &Ui, before: u32) {
    if hits(ui) > before {
        place_search_child(ui, child);
    }
}

/// Gives `child` the room of what it drew.
pub fn place_search_child(ui: &mut Ui, child: &Ui) {
    let drawn = child.min_rect();
    if drawn.is_finite() && drawn.height() > 0.0 {
        ui.advance_cursor_after_rect(drawn);
    }
}

/// The names drawn and the results counted at a point of the page, to go back to it.
#[derive(Default)]
pub struct SearchLayoutMark {
    page: bool,
    section: Heading,
    heading: bool,
    results: u32,
    inside: bool,
}

pub fn search_layout_mark(ui: &Ui) -> SearchLayoutMark {
    ask(ui, |_, pass| SearchLayoutMark {
        page: pass.page.drawn,
        section: pass.section.clone(),
        heading: pass.whole.heading,
        results: pass.found.results,
        inside: pass.found.inside,
    })
}

/// Forgets what has been drawn since `mark`, but not what was learned.
pub fn restore_search_layout(ui: &Ui, mark: SearchLayoutMark) {
    during(ui, |_, pass| {
        pass.page.drawn = mark.page;
        pass.section.drawn = mark.section.drawn && mark.section.name == pass.section.name;
        pass.whole.heading = mark.heading;
        pass.found.results = mark.results;
        pass.found.inside = mark.inside;
    });
}

/// Starts to count again, after the pages were drawn out of sight to learn what they have.
pub fn rewind_search_layout(ui: &Ui) {
    during(ui, |_, pass| {
        pass.page.drawn = false;
        pass.section.drawn = false;
        pass.whole.section = false;
        pass.whole.block = false;
        pass.whole.heading = false;
        pass.found.results = 0;
        pass.found.inside = false;
    });
}

/// What follows is of the page `index`, called `label`.
pub fn begin_page(ui: &Ui, index: usize, label: &str) {
    during(ui, |_, pass| {
        pass.page_at = index;
        pass.page = Heading::new(label);
        enter_section(pass, "", false);
    });
}

/// What follows is of the section `title`. All of it is drawn if its name matches.
pub fn begin_section(ui: &Ui, title: &str) {
    during(ui, |search, pass| {
        let whole = pass.whole.forced > 0 || search.matches(title);
        enter_section(pass, title, whole);
    });
}

fn enter_section(pass: &mut Pass, title: &str, whole: bool) {
    pass.section = Heading::new(title);
    pass.unnamed = 0;
    // The value of a control with no row of its own is not that of the last one.
    pass.setting = None;
    pass.whole.section = whole;
    pass.whole.heading = false;
    pass.left_out = None;
}

/// Whether what is under a heading is drawn whole, until the next one.
pub fn set_heading_open(ui: &Ui, open: bool) {
    during(ui, |_, pass| pass.whole.heading = open);
}

/// Everything in a row that was found is drawn, until [`pop_passthrough`].
pub fn push_passthrough(ui: &Ui) {
    during(ui, |_, pass| pass.whole.rows += 1);
}

pub fn pop_passthrough(ui: &Ui) {
    during(ui, |_, pass| pass.whole.rows = pass.whole.rows.saturating_sub(1));
}

/// Everything is drawn, until [`pop_force`].
pub fn push_force(ui: &Ui) {
    during(ui, |_, pass| pass.whole.forced += 1);
}

pub fn pop_force(ui: &Ui) {
    during(ui, |_, pass| pass.whole.forced = pass.whole.forced.saturating_sub(1));
}

/// How a setting with controls of its own is drawn in a search.
pub struct BlockGate {
    key: Id,
    /// It has not been drawn with this query.
    new: bool,
    /// It is drawn. Otherwise it has to be drawn out of sight, to learn what it has.
    pub show: bool,
    /// It is a result for its own words, or everything is drawn.
    pub matched: bool,
}

/// How to draw the setting `label`, if something is searched for.
pub fn block_gate(ui: &Ui, label: &str, hint: Option<&str>) -> Option<BlockGate> {
    if !querying(ui) {
        return None;
    }
    during(ui, |search, pass| {
        pass.enter(label.to_owned());
        pass.found.inside = false;
        let key = pass.key(label);
        let known = search.blocks.get(&key).copied();
        let words = search.matches(label) || hint.is_some_and(|hint| search.matches(hint));
        let matched = pass.whole.section || pass.whole.forced > 0 || words;
        pass.whole.block = matched;
        BlockGate { key, new: known.is_none(), show: matched || known == Some(true), matched }
    })
}

/// Ends a setting that was drawn, in sight if `showed`, when there were `hits_before` results.
pub fn block_finish(ui: &Ui, gate: &BlockGate, showed: bool, hits_before: u32) {
    during(ui, |search, pass| {
        let has_results = pass.found.results > hits_before || pass.found.inside;
        if showed {
            let kept = has_results || pass.whole.block;
            if kept || gate.new {
                search.blocks.insert(gate.key, kept);
            }
            pass.found.again |= !kept && gate.new;
        } else {
            let known = search.blocks.entry(gate.key).or_default();
            *known |= has_results;
            pass.found.again |= has_results;
        }
        pass.found.inside = false;
        pass.whole.block = false;
    });
}

/// What follows is the control of the setting `label`.
pub fn set_control(ui: &Ui, label: &str) {
    during(ui, |_, pass| pass.enter(label.to_owned()));
}

/// What follows is the control of a setting with no label, known by its place in the section.
pub fn set_unlabelled_control(ui: &Ui) {
    during(ui, |_, pass| {
        pass.unnamed += 1;
        pass.enter(format!("#{}", pass.unnamed));
    });
}

/// The controls of a row with no label speak for it, until [`pop_unlabelled`].
pub fn push_unlabelled(ui: &Ui) {
    during(ui, |_, pass| pass.in_unnamed += 1);
}

pub fn pop_unlabelled(ui: &Ui) {
    during(ui, |_, pass| pass.in_unnamed = pass.in_unnamed.saturating_sub(1));
}

/// Keeps what a setting says of itself. The page is drawn again if that changes whether it matches.
fn learn(search: &mut Search, pass: &mut Pass, key: Id, text: String) {
    let before = search.learned_matches(key);
    search.learned.insert(key, text);
    if search.learned_matches(key) != before {
        pass.found_inside();
    }
}

/// A control in a row with no label says what it is.
pub fn note_unlabelled(ui: &Ui, texts: &[&str]) {
    if !querying(ui) {
        return;
    }
    during(ui, |search, pass| {
        let Some(key) = pass.key_now().filter(|_| pass.hidden > 0 && pass.in_unnamed > 0) else { return };
        let mut said = search.learned.get(&key).cloned().unwrap_or_default();
        for text in texts {
            if !said.contains(text) {
                said.push(' ');
                said.push_str(text);
            }
        }
        learn(search, pass, key, said);
    });
}

/// The value the setting has.
pub fn note_current(ui: &Ui, text: &str) {
    if text.is_empty() || !querying(ui) {
        return;
    }
    let value: String = text.chars().take(LONGEST).collect();
    during(ui, |search, pass| {
        if let Some(key) = pass.key_now()
            && search.learned.get(&key) != Some(&value)
        {
            learn(search, pass, key, value);
        }
    });
}

/// The values the setting can have. Each is found by its other names too.
pub fn note_choices(ui: &Ui, choices: &[&str]) {
    let mut said = choices.join(" ");
    if texts_hit(ui, choices) {
        said = format!("{said} {}", query(ui));
    }
    note_current(ui, &said);
}

/// Whether a control with these words is found.
fn wanted(ui: &Ui, texts: &[&str]) -> bool {
    !querying(ui)
        || ask(ui, |search, pass| {
            pass.whole.any() || texts.iter().any(|text| search.matches(text)) || pass.key_now().is_some_and(|key| search.learned_matches(key))
        })
}

/// Whether to draw a control with these words. It is drawn out of sight otherwise, if its value
/// is needed. The names of its page and section are drawn before the first one.
pub fn visible(ui: &mut Ui, texts: &[&str]) -> bool {
    if !querying(ui) {
        return true;
    }
    let show = wanted(ui, texts);
    let around: Vec<Id> = if show { Vec::new() } else { ui.stack().iter().map(|level| level.unique_id).collect() };
    let in_sight = during(ui, |_, pass| {
        if pass.hidden > 0 {
            pass.found.inside |= show;
            return false;
        }
        pass.left_out = (!show).then_some(around);
        true
    });
    if show && in_sight == Some(true) {
        reveal(ui);
    }
    show
}

/// Whether the last control was left out of `ui`, or of a ui in it, and with it the help beside it.
pub fn follows_hidden(ui: &Ui) -> bool {
    let id = ui.unique_id();
    ask(ui, |_, pass| pass.left_out.as_ref().is_some_and(|around| around.contains(&id)))
}

/// Has the page drawn again if a control drawn out of sight matches now.
pub fn recheck(ui: &Ui, texts: &[&str]) {
    if wanted(ui, texts) {
        during(ui, |_, pass| pass.found_inside());
    }
}

/// Counts a result, and draws the names of its page and section when it is the first in them.
pub fn reveal(ui: &mut Ui) {
    let names = during(ui, |_, pass| {
        if pass.hidden > 0 {
            return None;
        }
        pass.found.results += 1;
        let page = pass.page.take();
        // The setting of the same name as its section is the one the arrow keys stop at.
        let own_stop = pass.setting.as_ref().is_none_or(|setting| setting.label != pass.section.name);
        Some((page, pass.section.take(), own_stop))
    });
    let Some((page, section, own_stop)) = names.flatten() else { return };
    let t = Tokens::get();
    if let Some(page) = page {
        ui.add_space(t.space_8);
        ui.label(RichText::new(page).strong().size(t.font_label).color(t.form_ink));
    }
    if let Some(section) = section {
        let drawn = ui.label(RichText::new(&section).size(t.font_small).color(t.text_dim)).rect;
        if own_stop {
            remember(ui, &section, drawn);
        }
    }
}

/// The answer of a control that is not drawn.
pub fn hidden_response(ui: &mut Ui) -> Response {
    let nowhere = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0));
    ui.new_child(UiBuilder::new().invisible().max_rect(nowhere)).allocate_response(Vec2::ZERO, Sense::hover())
}

/// Draws `add` out of sight and out of the page, to learn what it has.
pub fn run_hidden<R>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    /// Farther than any window reaches.
    const AWAY: Pos2 = Pos2::new(0.0, -10_000.0);
    during(ui, |_, pass| pass.hidden += 1);
    let room = Rect::from_min_size(AWAY, vec2(480.0, 800.0));
    let mut child = ui.new_child(UiBuilder::new().invisible().id_salt(("settings_out_of_sight", salt)).max_rect(room));
    let result = add(&mut child);
    during(ui, |_, pass| pass.hidden = pass.hidden.saturating_sub(1));
    result
}

#[cfg(test)]
#[path = "settings_search_tests.rs"]
mod tests;
