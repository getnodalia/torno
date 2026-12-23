//! The dropdown for long lists: a search over choices in groups, which can also take a value that is
//! not one of them.
use super::dropdown::{drop_box, left_out};
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, container, dimension, disclosure, form, row_height, settings_search, type_face};
use egui::{
    Atom, Button, Color32, ComboBox, FontId, Galley, Id, IdSalt, InnerResponse, Key, Label, Modifiers, PopupCloseBehavior, Response, Role,
    ScrollArea, Sense, TextEdit, TextStyle, TextWrapMode, Ui, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

/// The most characters typed in the search, or looked at in each text of a choice.
const TYPED: usize = 256;
/// The most characters of a choice shown in its row, of a note under the list and of a tooltip.
const IN_ROW: usize = 64;
const IN_NOTE: usize = 200;
const IN_TOOLTIP: usize = 1024;
/// The rows there is room for when a list opens before it has any.
const EXPECTED: usize = 6;

/// A choice. All of its texts are searched; `tip` is its tooltip, and those of a `group` are together
/// under its name.
pub struct SearchChoice<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub tip: &'a str,
    pub group: Option<&'a str>,
}

/// What a [`search_picker`] is made of.
pub struct SearchPicker<'a> {
    /// Its own in the window: what is typed is kept by it.
    pub id: &'a str,
    /// Names its parts for tests and scripts: `{handles}` the box, `{handles}:search` the search,
    /// `{handles}:custom` the entry for what was typed and `{handles}:{value}` each choice.
    pub handles: &'a str,
    /// What the box says, and the value it stands for.
    pub current: &'a str,
    pub current_value: &'a str,
    /// What the search says while it is empty.
    pub hint: &'a str,
    pub choices: &'a [SearchChoice<'a>],
    /// Takes what was typed, too, when it is not a choice.
    pub custom: bool,
    /// Under the list: that it is still being read, or why it could not be.
    pub note: Option<&'a str>,
    /// With several groups, the one that opens beside the current value's. All do when neither says
    /// one, and those with a match once something is typed. What is folded by hand stays so until
    /// the list closes.
    pub open_group: Option<&'a str>,
    pub enabled: bool,
}

/// What was picked: a choice, or what was typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Listed(String),
    Custom(String),
}

/// What a list remembers from when it opens until it closes.
#[derive(Clone, Default)]
struct Opening {
    typed: String,
    /// The search has had the keyboard, and need not be given it again.
    had_keyboard: bool,
    /// The room under the search.
    height: Option<f32>,
    /// The groups opened (true) and folded by hand.
    folds: HashMap<String, bool>,
}

/// A dropdown whose list opens on a search. Enter picks the choice typed, or the first one in sight,
/// or what was typed. Only the rows in sight are laid out, so a list can have thousands. Returns what
/// was picked and the response of the box.
pub fn search_picker(ui: &mut Ui, p: SearchPicker<'_>) -> InnerResponse<Option<Picked>> {
    if let Some(hidden) = left_out(ui, p.current) {
        return InnerResponse::new(None, hidden);
    }
    let kept = Id::unique(p.id).with("opening");
    let drawn = ui.add_enabled_ui(p.enabled, |ui| {
        let width = dimension(ui.available_width());
        let combo = drop_box(ComboBox::from_id_salt(p.id), width)
            .height(Tokens::get().space_24 * 20.0)
            .selected_text(p.current)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let mut picked = None;
        let widget = ui.make_persistent_id(IdSalt::new(p.id));
        let shown = container::show_combo(ui, widget, combo, |ui| {
            let mut opening: Opening = ui.data(|data| data.get_temp(kept)).unwrap_or_default();
            picked = List { p: &p, opening: &mut opening }.show(ui);
            ui.data_mut(|data| data.insert_temp(kept, opening));
        });
        if !ComboBox::is_open(ui.ctx(), shown.response.id) {
            ui.data_mut(|data| data.remove::<Opening>(kept));
        }
        InnerResponse::new(picked, shown.response)
    });
    let InnerResponse { inner: picked, response } = drawn.inner;
    form::publish(ui, &response, Role::ComboBox);
    publish_target(p.handles, response.rect);
    InnerResponse::new(picked, response)
}

/// A list while it is open.
struct List<'a, 'p> {
    p: &'a SearchPicker<'p>,
    opening: &'a mut Opening,
}

impl List<'_, '_> {
    fn show(&mut self, ui: &mut Ui) -> Option<Picked> {
        let t = Tokens::get();
        // Escape is for the list, and not for the dialog it is in.
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            ui.close();
        }
        // Rows begin where the text of the search does.
        ui.spacing_mut().button_padding.x = t.form_inset;
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.set_min_width(list_width(ui, self.p));
        let search = self.search(ui);

        let typed = self.opening.typed.trim().to_owned();
        let sought = lower(&typed);
        let found: Vec<&SearchChoice<'_>> = self.p.choices.iter().filter(matching(&sought)).collect();
        let rows = self.rows(&found, !sought.is_empty());
        let is_choice = |value: &str| self.p.choices.iter().any(|choice| choice.value == value);
        let custom = (self.p.custom && !typed.is_empty() && !is_choice(&typed)).then_some(typed.as_str());

        let mut picked = None;
        if search.lost_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
            let first = rows.iter().find_map(Row::choice);
            let listed = found.iter().copied().find(|choice| choice.value == typed).or(first);
            picked = listed.map(|choice| Picked::Listed(choice.value.to_owned())).or_else(|| custom.map(|typed| Picked::Custom(typed.to_owned())));
            if typed.is_empty() {
                // Nothing was asked for, so nothing changes.
                picked = None;
                ui.close();
            } else if picked.is_none() {
                search.request_focus();
            }
        }

        let width = dimension(ui.available_width());
        let note = self.p.note.map(|note| {
            let font = FontId::proportional(t.font_small);
            ui.painter().layout(shortened(note, IN_NOTE), font, t.text_dim, width)
        });
        let height = self.height(ui, note.as_deref());
        let below = ui.allocate_ui(vec2(width, height), |ui| {
            ui.set_min_height(height);
            let by_hand = custom.filter(|typed| self.custom_entry(ui, typed)).map(|typed| Picked::Custom(typed.to_owned()));
            let from_list = if found.is_empty() { None } else { self.list(ui, &rows, note.as_deref(), &search) };
            if let Some(note) = note {
                self.note(ui, note);
            }
            by_hand.or(from_list)
        });
        let picked = below.inner.or(picked);
        if picked.is_some() {
            ui.close();
        }
        picked
    }

    fn search(&mut self, ui: &mut Ui) -> Response {
        let t = Tokens::get();
        let field = super::text_input(TextEdit::singleline(&mut self.opening.typed))
            .id(Id::unique(self.p.id).with("search"))
            .char_limit(TYPED)
            .hint_text(self.p.hint.to_owned())
            .desired_width(f32::INFINITY)
            .background_color(t.input_fill());
        let search = ui.add(field);
        t.input_bevel(ui, &search);
        publish_target(&format!("{}:search", self.p.handles), search.rect);
        if search.has_focus() {
            self.opening.had_keyboard = true;
            settings_search::note_key_sink(ui.ctx());
        } else if !self.opening.had_keyboard {
            // Asked for again until it has it: egui does not give it to a list over a modal window in
            // the first frame.
            search.request_focus();
            ui.ctx().request_repaint();
        }
        search
    }

    /// The rows for the choices `found`.
    fn rows<'c>(&self, found: &[&'c SearchChoice<'c>], searching: bool) -> Vec<Row<'c>> {
        let several = groups(self.p.choices.iter()).iter().filter(|group| !group.name.is_empty()).count() > 1;
        let current = self.p.choices.iter().find(|choice| choice.value == self.p.current_value).map_or("", group_of);
        let asked = self.p.open_group;
        let opens = |name: &str| match self.opening.folds.get(name) {
            Some(open) => *open,
            None => searching || asked == Some(name) || current == name || (asked.is_none() && current.is_empty()),
        };
        let mut rows = Vec::with_capacity(found.len());
        for Group { name, choices } in groups(found.iter().copied()) {
            let mut open = true;
            if several && !name.is_empty() {
                open = opens(name);
                rows.push(Row::Fold { name, count: choices.len(), open });
            } else if !name.is_empty() {
                rows.push(Row::Name(name));
            }
            if open {
                rows.extend(choices.into_iter().map(Row::Choice));
            }
        }
        rows
    }

    /// The room for all that can be under the search. A list can't grow once it is open, so it is
    /// decided when it opens and the choices have what the rest leaves.
    fn height(&mut self, ui: &Ui, note: Option<&Galley>) -> f32 {
        if let Some(height) = self.opening.height {
            return height;
        }
        let t = Tokens::get();
        let gap = ui.spacing().item_spacing.y;
        let (row, name) = (row_height() + gap, t.space_16 + gap);
        let named = groups(self.p.choices.iter()).iter().filter(|group| !group.name.is_empty()).count();
        let count = match self.p.choices.len() + named {
            0 => EXPECTED,
            count => count,
        };
        let custom = if self.p.custom { name + row } else { 0.0 };
        let list = (count as f32 * row).min(t.space_24 * 10.0).max(custom + row);
        let window = ui.ctx().content_rect().height() - t.space_24 * 4.0;
        let height = (name + list + note_height(ui, note)).min(window).max(name + custom + row);
        self.opening.height = Some(height);
        height
    }

    /// The entry for what was typed. Returns whether it was picked.
    fn custom_entry(&self, ui: &mut Ui, typed: &str) -> bool {
        name_row(ui, torno_ui_text::tr("ui.agent_chat_custom_heading"), Tokens::get().space_16);
        let text = torno_ui_text::format("ui.agent_chat_model_custom", &[("model", &shortened(typed, IN_ROW))]);
        let entry = choice_row(ui, &text, false);
        publish_target(&format!("{}:custom", self.p.handles), entry.rect);
        entry.clicked()
    }

    fn list(&mut self, ui: &mut Ui, rows: &[Row<'_>], note: Option<&Galley>, search: &Response) -> Option<Picked> {
        name_row(ui, torno_ui_text::tr("ui.agent_chat_models_heading"), Tokens::get().space_16);
        let height = (ui.available_height() - note_height(ui, note)).max(row_height());
        let area = ScrollArea::vertical().id_salt(Id::unique(self.p.id).with("list")).auto_shrink([false, false]);
        let mut picked = None;
        area.min_scrolled_height(height).max_height(height).show_rows(ui, row_height(), rows.len(), |ui, in_sight| {
            for row in rows.get(in_sight).unwrap_or_default() {
                match row {
                    Row::Name(name) => name_row(ui, name, row_height()),
                    Row::Fold { name, count, open } => {
                        let fold = fold_row(ui, name, *count, *open);
                        publish_target(&format!("{}:group:{name}", self.p.handles), fold.rect);
                        if fold.clicked() {
                            self.opening.folds.insert((*name).to_owned(), !open);
                            // And one can go on typing.
                            search.request_focus();
                        }
                    }
                    Row::Choice(choice) if self.choice(ui, choice) => picked = Some(Picked::Listed(choice.value.to_owned())),
                    Row::Choice(_) => {}
                }
            }
        });
        picked
    }

    fn choice(&self, ui: &mut Ui, choice: &SearchChoice<'_>) -> bool {
        let row = choice_row(ui, &shortened(choice.label, IN_ROW), choice.value == self.p.current_value);
        publish_target(&format!("{}:{}", self.p.handles, choice.value), row.rect);
        let clicked = row.clicked();
        if !choice.tip.is_empty() {
            row.backing_on_hover_text(shortened(choice.tip, IN_TOOLTIP));
        }
        clicked
    }

    fn note(&self, ui: &mut Ui, note: Arc<Galley>) {
        let shown = ui.add(Label::new(note));
        if let Some(whole) = self.p.note.filter(|whole| whole.chars().nth(IN_NOTE).is_some()) {
            shown.backing_on_hover_text(shortened(whole, IN_TOOLTIP));
        }
    }
}

/// A row of the list. All are as high, so where each one is follows from how many are above it.
enum Row<'a> {
    /// The name of the only group.
    Name(&'a str),
    /// The name of one of several, which opens and folds it, and how many choices it has.
    Fold {
        name: &'a str,
        count: usize,
        open: bool,
    },
    Choice(&'a SearchChoice<'a>),
}

impl<'a> Row<'a> {
    fn choice(&self) -> Option<&'a SearchChoice<'a>> {
        match self {
            Self::Choice(choice) => Some(choice),
            _ => None,
        }
    }
}

/// Choices with the same group, or with none and no `name`.
struct Group<'a> {
    name: &'a str,
    choices: Vec<&'a SearchChoice<'a>>,
}

fn group_of<'a>(choice: &SearchChoice<'a>) -> &'a str {
    choice.group.unwrap_or("")
}

/// `choices` by their group, in the order the groups first come up.
fn groups<'a>(choices: impl Iterator<Item = &'a SearchChoice<'a>>) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for choice in choices {
        let name = group_of(choice);
        match groups.iter_mut().find(|group| group.name == name) {
            Some(group) => group.choices.push(choice),
            None => groups.push(Group { name, choices: vec![choice] }),
        }
    }
    groups
}

fn lower(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Whether a choice has `sought`, in lower case, in one of its texts. This is asked of thousands of
/// choices in every frame, which share one buffer.
fn matching(sought: &str) -> impl FnMut(&&SearchChoice<'_>) -> bool {
    let mut text = String::new();
    move |choice| {
        [choice.value, choice.label, choice.tip].into_iter().any(|of| {
            text.clear();
            text.extend(of.chars().take(TYPED).flat_map(char::to_lowercase));
            text.contains(sought)
        })
    }
}

/// `text`, or its first `most` characters and an ellipsis.
fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text.get(..end).unwrap_or(text)),
        None => text.to_owned(),
    }
}

fn note_height(ui: &Ui, note: Option<&Galley>) -> f32 {
    note.map_or(0.0, |note| note.size().y + ui.spacing().item_spacing.y)
}

/// As wide as the box, or as its longest choice, and always within the window.
fn list_width(ui: &Ui, p: &SearchPicker<'_>) -> f32 {
    let t = Tokens::get();
    let longest = p.choices.iter().map(|choice| shortened(choice.label, IN_ROW)).max_by_key(|label| label.chars().count());
    let font = TextStyle::Button.resolve(ui.style());
    let text = ui.painter().layout_no_wrap(longest.unwrap_or_default(), font, Color32::PLACEHOLDER).size().x;
    let row = text + 2.0 * ui.spacing().button_padding.x + ui.spacing().scroll.bar_width + t.space_8;
    let window = ui.ctx().content_rect().width() - t.space_24 * 2.0;
    dimension(row.max(ui.available_width()).max(t.form_card_width).min(window))
}

fn choice_row(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let size = vec2(dimension(ui.available_width()), row_height());
    // What grows after the text leaves it at the left.
    ui.add_sized(size, Button::selectable(selected, (text, Atom::grow())))
}

/// A name over the rows under it.
fn name_row(ui: &mut Ui, text: &str, height: f32) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    let font = FontId::proportional(t.font_small);
    paint_text(ui, rect.shrink2(vec2(t.form_inset, 0.0)), &shortened(text, IN_ROW), font, t.text_dim, false);
    if text.chars().nth(IN_ROW).is_some() {
        response.backing_on_hover_text(shortened(text, IN_TOOLTIP));
    }
}

/// The name of a group that opens and folds, with how many choices it has at the right.
fn fold_row(ui: &mut Ui, name: &str, count: usize, open: bool) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height()), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if response.hovered() {
        ui.painter().rect_filled(rect, t.control_radius, t.hover);
    }
    let room = rect.shrink2(vec2(t.form_inset, 0.0));
    disclosure(ui.painter(), pos2(room.left() + t.space_4, room.center().y), open, t.text_dim);
    let count = count.to_string();
    let number = ui.painter().layout_no_wrap(count.clone(), FontId::proportional(t.font_small), t.text_dim);
    let number_left = room.right() - number.size().x;
    ui.painter().galley(pos2(number_left, room.center().y - number.size().y / 2.0), number, t.text_dim);
    let title = room.with_min_x((room.left() + t.space_16).min(room.right())).with_max_x((number_left - t.space_8).max(room.left()));
    paint_text(ui, title, &shortened(name, IN_ROW), type_face::semibold(t.font_label), t.text, false);
    response.backing_on_hover_text(torno_ui_text::format("ui.agent_chat_provider_models", &[("count", &count)]))
}
