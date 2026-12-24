//! The results the arrow keys go through, and the setting one of them opened.
use super::{ask, during, querying, words};
use egui::{Align, Context, Id, Rect, Stroke, StrokeKind, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_handle;

/// A result the arrow keys stop at.
#[derive(Clone)]
pub struct NavHit {
    pub page: usize,
    pub label: String,
}

/// The results of the last frame.
#[derive(Clone, Default)]
struct Results {
    query: String,
    at: usize,
    stops: Vec<NavHit>,
    /// The keys have just moved to the one it is at.
    moved: bool,
}

impl Results {
    fn id() -> Id {
        Id::unique("settings_search_results")
    }
}

/// What was searched for in the last frame, the result the keys are at, and all of them.
pub fn nav(ctx: &Context) -> (String, usize, Vec<NavHit>) {
    let last = ctx.data(|data| data.get_temp::<Results>(Results::id())).unwrap_or_default();
    (last.query, last.at, last.stops)
}

/// Moves the keys to the result `cursor`.
pub fn set_cursor(ctx: &Context, cursor: usize) {
    ctx.data_mut(|data| {
        let last = data.get_temp_mut_or_default::<Results>(Results::id());
        last.moved = std::mem::replace(&mut last.at, cursor) != cursor;
    });
}

/// Keeps the results drawn for the keys of the next frame.
pub fn store_nav(ui: &Ui) {
    let (query, stops) = ask(ui, |search, pass| (search.query.clone(), pass.found.stops.clone()));
    ui.data_mut(|data| {
        let last = data.get_temp_mut_or_default::<Results>(Results::id());
        if last.at >= stops.len() {
            last.at = 0;
        }
        last.query = query;
        last.stops = stops;
    });
}

/// The room of the mark of a setting, which touches neither its box nor its words.
pub(super) fn outline(setting: Rect) -> Rect {
    let t = Tokens::get();
    setting.expand2(vec2(t.space_4, t.space_2))
}

/// Marks a setting and publishes it as `name`.
fn mark(ui: &Ui, setting: Rect, name: &str) {
    let t = Tokens::get();
    let wash = t.form_primary.gamma_multiply(0.1);
    ui.painter().rect(outline(setting), t.control_radius, wash, Stroke::new(1.0, t.form_primary), StrokeKind::Outside);
    publish_handle(name, setting.center());
}

/// The words `label` were drawn at `rect`. If they match, they are a stop of the arrow keys.
pub fn remember(ui: &mut Ui, label: &str, rect: Rect) {
    remember_matched(ui, label, None, rect);
}

/// [`remember`], for a setting that its `hint` finds too.
pub fn remember_matched(ui: &mut Ui, label: &str, hint: Option<&str>, rect: Rect) {
    if label.is_empty() || !ui.is_visible() || !querying(ui) {
        return;
    }
    let Results { at, moved, .. } = ui.data(|data| data.get_temp::<Results>(Results::id())).unwrap_or_default();
    let chosen = during(ui, |search, pass| {
        let found = search.matches(label) || hint.is_some_and(|hint| search.matches(hint));
        if !found || pass.hidden > 0 {
            return None;
        }
        pass.found.stops.push(NavHit { page: pass.page_at, label: label.to_owned() });
        (pass.found.stops.len() == at + 1).then(|| format!("{}:search:current", pass.prefix))
    });
    let Some(name) = chosen.flatten() else { return };
    mark(ui, rect, &name);
    if moved {
        // Not on every frame, or the wheel could not leave it.
        ui.scroll_to_rect(rect, Some(Align::Center));
    }
}

/// The setting a result opened: it is brought into sight and marked for a while.
#[derive(Clone)]
pub struct Reveal {
    pub page: usize,
    pub label: String,
    /// When the mark goes, in milliseconds of the clock.
    pub until: f64,
    /// What the name published for it starts with.
    pub prefix: String,
}

impl Reveal {
    fn id() -> Id {
        Id::unique("settings_search_opened")
    }

    pub fn expired(&self) -> bool {
        self.until < clock()
    }
}

/// The time in milliseconds.
fn clock() -> f64 {
    let since = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
    since.map_or(0.0, |time| time.as_secs_f64() * 1e3)
}

/// Marks the setting `label` of `page` from now.
pub fn reveal_for(page: usize, label: &str, prefix: &str) -> Reveal {
    const TIME: f64 = 900.0;
    Reveal { page, label: label.to_owned(), until: clock() + TIME, prefix: prefix.to_owned() }
}

pub fn set_reveal(ctx: &Context, reveal: Option<Reveal>) {
    ctx.data_mut(|data| match reveal {
        Some(reveal) => {
            data.insert_temp(Reveal::id(), reveal);
        }
        None => {
            data.remove::<Reveal>(Reveal::id());
        }
    });
}

/// Brings the setting `label`, drawn at `rect`, into sight if it is the one opened.
pub fn follow(ui: &Ui, label: &str, rect: Rect) {
    let Some(opened) = ui.data(|data| data.get_temp::<Reveal>(Reveal::id())) else { return };
    // Out of a search there is no page to compare.
    let elsewhere = ask(ui, |_, pass| pass.page_at != opened.page);
    if elsewhere || opened.expired() || words::fold(label) != words::fold(&opened.label) {
        return;
    }
    ui.scroll_to_rect(rect, Some(Align::Center));
    mark(ui, rect, &format!("{}:revealed", opened.prefix));
}

fn wheel() -> Id {
    Id::unique("settings_search_scroll")
}

/// Whether the wheel has to move the page whatever is under the pointer.
pub fn force_scroll(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(wheel())).unwrap_or(false)
}

pub fn set_force_scroll(ctx: &Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(wheel(), on));
}

/// Whether a field of the page has the keyboard, so that the search does not take its keys.
#[derive(Clone, Copy, Default)]
struct Typing {
    now: bool,
    before: bool,
}

fn typing<R>(ctx: &Context, f: impl FnOnce(&mut Typing) -> R) -> R {
    ctx.data_mut(|data| f(data.get_temp_mut_or_default(Id::unique("settings_search_typing"))))
}

/// A field of the page has the keyboard.
pub fn note_key_sink(ctx: &Context) {
    typing(ctx, |typing| typing.now = true);
}

/// Whether one had it in the frame that ended. Starts to look again.
pub fn shift_key_sink(ctx: &Context) -> bool {
    typing(ctx, |typing| std::mem::take(&mut typing.now))
}

/// Whether one had it in the last frame, as [`set_key_sink_prev`] left it.
pub fn key_sink(ctx: &Context) -> bool {
    typing(ctx, |typing| typing.before)
}

pub fn set_key_sink_prev(ctx: &Context, held: bool) {
    typing(ctx, |typing| typing.before = held);
}
