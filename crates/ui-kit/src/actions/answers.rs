//! OK, Apply and Cancel: under a card's body or in its heading, with the same rules.
use crate::metrics::dimension;
use crate::type_face::{self, RichTextExt as _};
use egui::{Align, Context, CornerRadius, Direction, Key, Label, Layout, Rect, Response, RichText, Sense, Ui, UiBuilder, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect, publish_target};
use torno_ui_text::tr_label;

use super::buttons::form_widget;
use super::pointing_hand;
use super::tone::Tone;

/// What the user asked a card to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    None,
    Ok,
    Cancel,
    Apply,
}

/// What a foot shows besides its actions, and how they stand.
#[derive(Default)]
pub struct Footer<'a> {
    pub apply: Option<&'a str>,
    /// What the card is doing, at the left of the actions.
    pub status: Option<&'a str>,
    /// The answer the keyboard is on, when it is not OK.
    pub selected: Option<Action>,
    /// Accepting destroys something.
    pub danger: bool,
    /// The corners of the card the foot stands in.
    pub corners: Option<CornerRadius>,
    /// Nothing has changed since the last Apply, so it is greyed (#8561).
    pub nothing_to_apply: bool,
}

/// What Esc and Enter ask for. Enter is the focused control's while there is one.
pub fn keyboard(ctx: &Context, ok_enabled: bool) -> Action {
    let pressed = |key| ctx.input(|input| input.key_pressed(key));
    if pressed(Key::Escape) {
        return Action::Cancel;
    }
    let free = ctx.memory(|memory| memory.focused().is_none());
    if ok_enabled && free && pressed(Key::Enter) { Action::Ok } else { Action::None }
}

/// The three answers of a card and what each can do now.
struct Answers<'a> {
    /// From the right end of the row to the left, without the ones that have no words.
    list: Vec<(Action, &'a str)>,
    ok_enabled: bool,
    apply_enabled: bool,
    selected: Option<Action>,
    danger: bool,
}

impl<'a> Answers<'a> {
    fn new(ok: &'a str, apply: Option<&'a str>, cancel: &'a str) -> Self {
        let all = [(Action::Ok, ok), (Action::Apply, apply.unwrap_or("")), (Action::Cancel, cancel)];
        let list = all.into_iter().filter(|(_, words)| !words.is_empty()).collect();
        Self { list, ok_enabled: true, apply_enabled: true, selected: None, danger: false }
    }

    fn has(&self, action: Action) -> bool {
        self.list.iter().any(|(own, _)| *own == action)
    }

    /// Cancel can always be pressed; the other two need the card to be valid.
    fn live(&self, action: Action) -> bool {
        match action {
            Action::Cancel => true,
            Action::Apply => self.ok_enabled && self.apply_enabled,
            Action::Ok | Action::None => self.ok_enabled,
        }
    }

    /// OK has the accent unless the keyboard is on another answer.
    fn leads(&self, action: Action) -> bool {
        action == Action::Ok && matches!(self.selected, None | Some(Action::Ok))
    }

    fn tone(&self, action: Action) -> Tone {
        if self.leads(action) && self.ok_enabled {
            if self.danger { Tone::Danger } else { Tone::Primary }
        } else if self.selected == Some(action) {
            Tone::Selected
        } else {
            Tone::Normal
        }
    }

    /// Publishes the state of the answers and reads the keyboard for them.
    fn begin(&self, ui: &Ui) -> Action {
        let shown = |live: bool| f64::from(live && ui.is_enabled());
        publish_count("dialog:ok:enabled", shown(self.ok_enabled));
        if self.has(Action::Apply) {
            publish_count("dialog:apply:enabled", shown(self.live(Action::Apply)));
        }
        if ui.is_enabled() { keyboard(ui.ctx(), self.ok_enabled) } else { Action::None }
    }

    /// One answer, with `side` around its words and at least `least` wide.
    fn button(&self, ui: &mut Ui, action: Action, words: &str, side: f32, least: f32) -> Response {
        let t = Tokens::get();
        ui.spacing_mut().button_padding = vec2(side, 0.0);
        let tone = self.tone(action);
        // The look is chosen inside, once the button knows whether it is enabled.
        let response = ui.add_enabled(self.live(action), |ui: &mut Ui| {
            let words = RichText::new(tr_label(words)).size(t.font_label);
            let words = if matches!(tone, Tone::Primary | Tone::Danger) { words.bold_face() } else { words };
            let marked = tone == Tone::Selected;
            ui.add(form_widget(ui, words, tone, vec2(least, t.form_button_height)).selected(marked))
        });
        t.button_bevel(ui, &response, false);
        pointing_hand(ui, &response);
        let handle = match action {
            Action::Ok => "dialog:ok",
            Action::Apply => "dialog:apply",
            Action::Cancel | Action::None => "dialog:cancel",
        };
        publish_target(handle, response.rect);
        publish_handle(&format!("dialog:{words}"), response.rect.center());
        response
    }
}

/// The foot of a card.
pub fn footer(ui: &mut Ui, ok_label: &str, cancel_label: &str, ok_enabled: bool, options: Footer<'_>) -> Action {
    footer_with_left(ui, ok_label, cancel_label, ok_enabled, options, |_| {})
}

/// [`footer`] with something of the card's own at its left end.
pub(crate) fn footer_with_left(
    ui: &mut Ui,
    ok_label: &str,
    cancel_label: &str,
    ok_enabled: bool,
    options: Footer<'_>,
    left: impl FnOnce(&mut Ui),
) -> Action {
    let t = Tokens::get();
    let answers = Answers {
        ok_enabled: ok_enabled && !ok_label.is_empty(),
        apply_enabled: !options.nothing_to_apply,
        selected: options.selected,
        danger: options.danger,
        ..Answers::new(ok_label, options.apply, cancel_label)
    };
    let (band, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.form_footer_height), Sense::hover());
    paint_foot(ui, band, options.corners);
    let row = band.shrink2(vec2(t.space_12, t.space_10));
    publish_rect("dialog:footer", band);
    publish_rect("dialog:footer:actions", row);
    let mut asked = answers.begin(ui);
    let mut start = row.right();
    ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = t.space_8;
        for (action, words) in &answers.list {
            let (side, least) = if answers.leads(*action) { (t.space_16, t.space_24 * 3.0) } else { (t.space_12, 0.0) };
            let response = answers.button(ui, *action, words, side, least);
            start = start.min(response.rect.left());
            if response.clicked() {
                asked = *action;
            }
        }
    });
    let end = (start - t.space_8).max(row.left());
    let free = Rect::from_min_max(row.min, pos2(end, row.bottom()));
    ui.scope_builder(UiBuilder::new().max_rect(free).layout(Layout::left_to_right(Align::Center)), left);
    if let Some(status) = options.status {
        // After the answers, so that its coming and going leaves their ids alone.
        let from = (row.left() + t.space_10 * 2.0).min(end);
        let place = Rect::from_min_max(pos2(from, row.top()), pos2(end, row.bottom()));
        ui.put(place, Label::new(RichText::new(status).medium().color(t.form_dim)).truncate());
    }
    asked
}

/// The foot is the card's own surface: it has a fill only in a theme that gives it one.
fn paint_foot(ui: &Ui, band: Rect, corners: Option<CornerRadius>) {
    let t = Tokens::get();
    if t.dialog_footer == t.dialog_body {
        return;
    }
    let card = corners.unwrap_or(CornerRadius::same(t.radius_xl));
    let inside = |radius: u8| radius.saturating_sub(1);
    ui.painter().rect_filled(band, CornerRadius { nw: 0, ne: 0, sw: inside(card.sw), se: inside(card.se) }, t.dialog_footer);
}

/// The answers of a card that has them in its heading. Each is as wide as its words in the
/// heaviest face they can take, so none moves whatever the fields below do.
pub struct HeaderActions<'a> {
    answers: Answers<'a>,
    places: Vec<Rect>,
}

impl<'a> HeaderActions<'a> {
    /// Places them from `right` to the left, in the middle of `band` and never out of it.
    pub fn new(ui: &Ui, band: Rect, right: f32, ok: &'a str, apply: Option<&'a str>, cancel: &'a str) -> Self {
        let t = Tokens::get();
        let answers = Answers::new(ok, apply, cancel);
        let mut free = right;
        let places = answers
            .list
            .iter()
            .map(|(_, words)| {
                let words = ui.painter().layout_no_wrap(tr_label(words).to_owned(), type_face::bold(t.font_label), t.form_ink);
                let width = (words.size().x.ceil() + t.space_8 * 2.0).min(dimension(free - band.left()));
                let place = Rect::from_center_size(pos2(free - width / 2.0, band.center().y), vec2(width, t.form_button_height));
                free = (place.left() - t.space_4).max(band.left());
                place
            })
            .collect();
        Self { answers, places }
    }

    /// Where they start, or `right` without any.
    pub fn left(&self, right: f32) -> f32 {
        self.places.last().map_or(right, |place| place.left().min(right))
    }

    pub fn rect(&self, action: Action) -> Option<Rect> {
        self.answers.list.iter().zip(&self.places).find(|((own, _), _)| *own == action).map(|(_, place)| *place)
    }

    /// Draws them and returns the one asked for.
    pub fn show(&mut self, ui: &mut Ui, ok_enabled: bool) -> Action {
        self.answers.ok_enabled = ok_enabled && self.answers.has(Action::Ok);
        let mut asked = self.answers.begin(ui);
        for ((action, words), place) in self.answers.list.iter().zip(&self.places) {
            let builder = UiBuilder::new()
                .id_salt(("heading_answer", *action as u8))
                .max_rect(*place)
                .layout(Layout::centered_and_justified(Direction::LeftToRight));
            let response = ui.scope_builder(builder, |ui| self.answers.button(ui, *action, words, Tokens::get().space_8, 0.0)).inner;
            if response.clicked() {
                asked = *action;
            }
        }
        if let Some(all) = self.places.iter().copied().reduce(Rect::union) {
            publish_rect("dialog:header:actions", all);
        }
        asked
    }
}
