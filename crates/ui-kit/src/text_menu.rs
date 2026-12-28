//! The menu a right click opens in a text field: Cut, Copy, Paste and Select All.
//!
//! A field calls [`menu`] once its editor is drawn. The menu edits the same text the field does and
//! marks its response changed, so for the caller it is as if it had been typed. Afterwards the
//! field has the keyboard again; if it lost it, a rename or a dimension would take the click for
//! the end of the edit.
use crate::{LIST_W, Menu, MenuItem, chord_label};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Context, Id, Key, Modifiers, PointerButton, Response, TextBuffer, Ui};
use std::borrow::Cow;

/// What a field is, as far as its text goes.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// A password, which never leaves the field.
    pub secret: bool,
    /// Keeps the line breaks of what is pasted.
    pub multiline: bool,
    /// The most characters it takes.
    pub limit: usize,
}

impl Field {
    pub const LINE: Self = Self { secret: false, multiline: false, limit: usize::MAX };
    pub const LINES: Self = Self { multiline: true, ..Self::LINE };

    pub const fn limited(self, limit: usize) -> Self {
        Self { limit, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Edit {
    pub const ALL: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];

    /// Its row of the menu: the id, the message, the icon and the keys that do the same.
    fn row(self) -> [&'static str; 4] {
        match self {
            Self::Cut => ["text_cut", "ui.cut", "cut", "Ctrl+X"],
            Self::Copy => ["text_copy", "ui.copy", "copy", "Ctrl+C"],
            Self::Paste => ["text_paste", "ui.paste", "paste", "Ctrl+V"],
            Self::SelectAll => ["text_select_all", "ui.select_all", "", "Ctrl+A"],
        }
    }
}

/// What there is to work with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub editable: bool,
    pub selected: bool,
    pub secret: bool,
    pub pastable: bool,
    /// The field is not empty.
    pub text: bool,
}

/// Whether `edit` would do something.
pub fn enabled(edit: Edit, state: State) -> bool {
    let takes = state.selected && !state.secret;
    match edit {
        Edit::Cut => takes && state.editable,
        Edit::Copy => takes,
        Edit::Paste => state.pastable && state.editable,
        Edit::SelectAll => state.text,
    }
}

/// What came of an edit.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub range: CCursorRange,
    /// For the clipboard.
    pub copied: Option<String>,
    pub changed: bool,
}

/// `range` in a text that may have got shorter since.
fn within(range: CCursorRange, chars: usize) -> CCursorRange {
    let [a, b] = [range.primary, range.secondary].map(|cursor| CCursor::new(cursor.index.0.min(chars)));
    CCursorRange { primary: a, secondary: b, h_pos: None }
}

/// Edits `text` where `range` is, or at its end without one. What cannot be done is not.
pub fn apply(text: &mut dyn TextBuffer, range: Option<CCursorRange>, edit: Edit, clip: Option<&str>, field: Field) -> Done {
    let chars = text.as_str().chars().count();
    let end = CCursor::new(chars);
    let range = range.map_or(CCursorRange::one(end), |range| within(range, chars));
    let taken = (!range.is_empty() && !field.secret).then(|| range.slice_str(text.as_str()).to_owned());
    let mut done = Done { range, copied: None, changed: false };
    match edit {
        Edit::SelectAll => done.range = CCursorRange::two(CCursor::new(0), end),
        Edit::Copy => done.copied = taken,
        Edit::Cut => {
            if taken.is_some() && text.is_mutable() {
                done = Done { range: CCursorRange::one(text.delete_selected(&range)), copied: taken, changed: true };
            }
        }
        Edit::Paste => {
            let words = clip.unwrap_or_default();
            if !words.is_empty() && text.is_mutable() {
                let words = if field.multiline { Cow::from(words) } else { words.replace(['\r', '\n'], " ").into() };
                let before = text.as_str().to_owned();
                let mut at = text.delete_selected(&range);
                text.insert_text_at(&mut at, &words, field.limit);
                done = Done { range: CCursorRange::one(at), copied: None, changed: text.as_str() != before };
            }
        }
    }
    done
}

/// What is kept of a field from one frame to the next.
#[derive(Clone, Default)]
struct Kept {
    /// Its selection the last time it had the keyboard.
    last: Option<CCursorRange>,
    /// The selection the right button went down on, while it is down.
    pressed: Option<CCursorRange>,
    /// The clipboard when the menu opened.
    clip: Option<String>,
}

impl Kept {
    fn key(field: Id) -> Id {
        field.with("torno_text_menu")
    }

    fn of(ctx: &Context, field: Id) -> Self {
        ctx.data(|data| data.get_temp(Self::key(field))).unwrap_or_default()
    }

    fn keep(self, ctx: &Context, field: Id) {
        ctx.data_mut(|data| data.insert_temp(Self::key(field), self));
    }

    /// The selection of the field, a text of `chars` characters.
    ///
    /// The right button moves the caret as the left one does, except on the selection: that stays,
    /// since it is what the menu is wanted for.
    fn selection(&mut self, ui: &Ui, response: &Response, chars: usize) -> Option<CCursorRange> {
        let mut state = TextEditState::load(ui.ctx(), response.id)?;
        let now = state.cursor.char_range().map(|range| within(range, chars));
        let last = self.last.map(|range| within(range, chars));
        let (pressed, down) = ui.input(|input| (input.pointer.button_pressed(PointerButton::Secondary), input.pointer.secondary_down()));
        if !down {
            self.pressed = None;
        } else if pressed && response.contains_pointer() {
            self.pressed = last.zip(now).and_then(|(last, now)| {
                let [from, to] = last.sorted_cursors();
                let on_it = (from.index..=to.index).contains(&now.primary.index);
                (on_it && !last.is_empty()).then_some(last)
            });
        }
        if let Some(range) = self.pressed {
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), response.id);
        }
        let focused = response.has_focus();
        // A click in the menu takes the keyboard from the field, and egui 0.37 forgets the
        // selection of a field without it (emilk/egui#8763): the row acts on the last one.
        let range = self.pressed.or(if focused { now } else { last.or(now) });
        self.last = range.filter(|_| focused);
        range
    }
}

/// The field with its menu open, and the pass it was drawn in.
fn open_key() -> Id {
    Id::unique("torno_text_menu_open")
}

/// Whether the menu of `field` is open. The suggestions of an expression wait then.
pub fn menu_open(ctx: &Context, field: Id) -> bool {
    // The pass is read first: the context is locked while its data is.
    let now = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp(open_key())) == Some((field, now))
}

#[cfg(test)]
thread_local! {
    /// The clipboard of the tests, which leave the computer's alone.
    pub static TEST_CLIPBOARD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn clipboard_text() -> Option<String> {
    TEST_CLIPBOARD.with_borrow(Clone::clone)
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// A browser only gives its clipboard to its own paste: there the menu names the keys.
#[cfg(all(not(test), target_arch = "wasm32"))]
fn clipboard_text() -> Option<String> {
    None
}

/// The menu of the field `response`, which edits `text`. To be called right after drawing it.
pub fn menu(ui: &Ui, response: &mut Response, text: &mut dyn TextBuffer, field: Field) {
    let (ctx, id) = (ui.ctx(), response.id);
    let chars = text.as_str().chars().count();
    if response.has_focus() {
        torno_ui_kit_next::keyboard_focus::report_focused_box(ctx, id, chars);
    }
    let mut kept = Kept::of(ctx, id);
    let range = kept.selection(ui, response, chars);
    if response.secondary_clicked() {
        kept.clip = clipboard_text().filter(|words| !words.is_empty());
    }
    let state = State {
        editable: ui.is_enabled() && text.is_mutable(),
        selected: range.is_some_and(|range| !range.is_empty()),
        secret: field.secret,
        pastable: kept.clip.is_some(),
        text: chars > 0,
    };
    let mut picked = None;
    let menu = Menu::context(response, |ui| Menu::show(ui, LIST_W, |ui| picked = rows(ui, state)));
    if menu.is_some() {
        let now = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| data.insert_temp(open_key(), (id, now)));
        // Escape is for the menu: the field, and the dialog it is in, do not get it.
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
    }
    if let Some(edit) = picked {
        let done = apply(text, range, edit, kept.clip.as_deref(), field);
        let mut editor = TextEditState::load(ctx, id).unwrap_or_default();
        editor.cursor.set_char_range(Some(done.range));
        editor.store(ctx, id);
        kept.last = Some(done.range);
        if let Some(words) = done.copied {
            ctx.copy_text(words);
        }
        if done.changed {
            response.mark_changed();
        }
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    kept.keep(ctx, id);
}

/// The rows of the menu. Returns the one picked.
fn rows(ui: &mut Ui, state: State) -> Option<Edit> {
    let mut picked = None;
    for edit in Edit::ALL {
        let [row, message, icon, keys] = edit.row();
        let keys = chord_label(keys);
        let enabled = enabled(edit, state);
        let mut item = MenuItem::new(row, torno_ui_text::tr(message), icon);
        item.shortcut = &keys;
        item.enabled = enabled;
        if item.show(ui).clicked() && enabled {
            picked = Some(edit);
            ui.close();
        }
    }
    picked
}
