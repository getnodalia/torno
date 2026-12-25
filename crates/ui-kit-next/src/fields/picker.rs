// SPDX-License-Identifier: MIT OR Apache-2.0
//! The searched and grouped picker for long lists, such as the models of an assistant.

use std::collections::{BTreeSet, HashSet};

use egui::{Context, Id, InnerResponse, Key, PopupCloseBehavior, Response, ScrollArea, Sense, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_target};

use super::cells::searching;
use super::dropdown::{combo, entry, publish_both};
use super::text::Ground;
use crate::container::value_hosts::{self, Menu};
use crate::{BackingTooltipExt as _, disclosure, style, widget};

const SEARCH_LIMIT: usize = 256;
/// Characters of each field that the search looks at.
const MATCHED: usize = 256;
const LABEL_CUT: usize = 64;
const TIP_CUT: usize = 1024;
const NOTE_CUT: usize = 200;
/// The widest and the tallest list, in steps of `space_24`.
const WIDEST_STEPS: f32 = 20.0;
const TALLEST_STEPS: f32 = 10.0;
/// Rows there is room for when nothing is listed.
const EMPTY_ROWS: usize = 6;

pub struct SearchChoice<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub tip: &'a str,
    pub group: Option<&'a str>,
}

pub struct SearchPicker<'a> {
    pub id: &'a str,
    pub handles: &'a str,
    pub current: &'a str,
    pub current_value: &'a str,
    pub hint: &'a str,
    pub choices: &'a [SearchChoice<'a>],
    /// Typed text that is not a choice may be picked.
    pub custom: bool,
    pub note: Option<&'a str>,
    pub open_group: Option<&'a str>,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Listed(String),
    Custom(String),
}

/// What is kept while the list is open.
#[derive(Clone, Default)]
struct State {
    filter: String,
    /// The groups open by hand, once one has been folded.
    by_hand: Option<BTreeSet<String>>,
    focused: bool,
    size: Option<egui::Vec2>,
}

enum Line<'a> {
    Heading(&'a str),
    Fold { name: &'a str, count: usize, open: bool },
    Choice(usize),
    Custom,
}

fn cut(text: &str, chars: usize) -> &str {
    text.char_indices().nth(chars).map_or(text, |(at, _)| text.get(..at).unwrap_or(text))
}

fn group_of<'a>(choice: &SearchChoice<'a>) -> Option<&'a str> {
    choice.group.filter(|group| !group.is_empty())
}

fn matches(choice: &SearchChoice<'_>, needle: &str) -> bool {
    needle.is_empty() || [choice.value, choice.label, choice.tip].iter().any(|field| cut(field, MATCHED).to_lowercase().contains(needle))
}

/// Whether typed text is to be offered as a choice of its own.
fn offers_custom(p: &SearchPicker<'_>, typed: &str) -> bool {
    p.custom && !typed.is_empty() && !p.choices.iter().any(|choice| choice.value == typed)
}

/// The rows of the list for what is typed.
fn lines<'a>(p: &SearchPicker<'a>, state: &State) -> Vec<Line<'a>> {
    let needle = state.filter.trim().to_lowercase();
    // Groups in the order they first appear, with the choices that match.
    let mut groups: Vec<(Option<&'a str>, Vec<usize>)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for (i, choice) in p.choices.iter().enumerate() {
        let group = group_of(choice);
        let slot = *at.entry(group).or_insert_with(|| {
            groups.push((group, Vec::new()));
            groups.len() - 1
        });
        if matches(choice, &needle)
            && let Some((_, list)) = groups.get_mut(slot)
        {
            list.push(i);
        }
    }
    let named = groups.iter().filter(|(group, _)| group.is_some()).count();
    let open: Option<HashSet<&str>> = match &state.by_hand {
        Some(by_hand) => Some(by_hand.iter().map(String::as_str).collect()),
        None if !needle.is_empty() => None,
        None => {
            let current = p.choices.iter().find(|choice| choice.value == p.current_value).and_then(group_of);
            let wanted: HashSet<&str> = p.open_group.into_iter().chain(current).collect();
            let present = groups.iter().any(|(group, _)| group.is_some_and(|group| wanted.contains(group)));
            present.then_some(wanted)
        }
    };
    let mut lines = Vec::new();
    if offers_custom(p, state.filter.trim()) {
        lines.push(Line::Heading(torno_ui_text::tr("ui.agent_chat_custom_heading")));
        lines.push(Line::Custom);
    }
    for (group, list) in &groups {
        if list.is_empty() {
            continue;
        }
        match group {
            Some(name) if named > 1 => {
                let shown = open.as_ref().is_none_or(|open| open.contains(name));
                lines.push(Line::Fold { name, count: list.len(), open: shown });
                if !shown {
                    continue;
                }
            }
            Some(name) => lines.push(Line::Heading(name)),
            None if named > 0 || offers_custom(p, state.filter.trim()) => {
                lines.push(Line::Heading(torno_ui_text::tr("ui.agent_chat_models_heading")));
            }
            None => {}
        }
        lines.extend(list.iter().map(|i| Line::Choice(*i)));
    }
    lines
}

/// What Enter in the search box picks.
fn entered(p: &SearchPicker<'_>, typed: &str, lines: &[Line<'_>]) -> Option<Picked> {
    if let Some(exact) = p.choices.iter().find(|choice| choice.value == typed) {
        return Some(Picked::Listed(exact.value.to_owned()));
    }
    let first = lines.iter().find_map(|line| match line {
        Line::Choice(i) => p.choices.get(*i),
        _ => None,
    });
    match first {
        Some(choice) => Some(Picked::Listed(choice.value.to_owned())),
        None => offers_custom(p, typed).then(|| Picked::Custom(typed.to_owned())),
    }
}

/// The size of the list, chosen when it opens.
fn list_size(ui: &Ui, ctx: &Context, p: &SearchPicker<'_>, rows: usize, box_width: f32) -> egui::Vec2 {
    let t = Tokens::get();
    let window = ctx.content_rect();
    let font = egui::FontId::proportional(t.font_label);
    // The longest label by characters is close enough to the longest to lay out only that one.
    let longest = p.choices.iter().map(|choice| cut(choice.label, LABEL_CUT)).max_by_key(|label| label.chars().count()).unwrap_or("");
    let words = widget::unwrapped(ui, longest, font, t.form_ink).size().x + 2.0 * t.space_16;
    let least = box_width.max(t.form_card_width);
    let width = words.ceil().max(least).min(WIDEST_STEPS * t.space_24).min(window.width() - 2.0 * t.space_24);
    let rows = if rows == 0 { EMPTY_ROWS } else { rows };
    let natural = rows as f32 * t.control_height;
    let height = natural.min(TALLEST_STEPS * t.space_24).min(window.height() - 4.0 * t.space_24);
    vec2(crate::dimension(width), crate::dimension(height))
}

fn line_row(ui: &mut Ui, p: &SearchPicker<'_>, state: &mut State, line: &Line<'_>, open: &[&str]) -> Option<Picked> {
    let t = Tokens::get();
    let handles = p.handles;
    match line {
        Line::Heading(name) => {
            let (rect, _) = ui.allocate_exact_size(vec2(widget::available(ui), t.control_height), Sense::hover());
            let font = crate::type_face::semibold(t.font_small);
            let galley = widget::line(ui, cut(name, LABEL_CUT), font, t.form_dim, crate::dimension(rect.width() - 2.0 * t.space_8));
            widget::paint_left(ui.painter(), rect.with_min_x(rect.left() + t.space_8), galley, t.form_dim);
            None
        }
        Line::Fold { name, count, open: shown } => {
            let (rect, response) = ui.allocate_exact_size(vec2(widget::available(ui), t.control_height), Sense::click());
            let response = widget::hand(response);
            if response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, style::control_radius(&t), t.hover);
            }
            widget::focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
            let arrow = egui::pos2(rect.left() + t.space_8 + style::ICON / 2.0, rect.center().y);
            disclosure::disclosure(ui.painter(), arrow, *shown, t.form_dim);
            let number = widget::unwrapped(ui, &count.to_string(), egui::FontId::proportional(t.font_small), t.form_dim);
            let number_at = egui::pos2(rect.right() - t.space_8 - number.size().x, rect.center().y - number.size().y / 2.0);
            let left = arrow.x + style::ICON / 2.0 + style::ICON_GAP;
            let font = crate::type_face::semibold(t.font_small);
            let galley = widget::line(ui, cut(name, LABEL_CUT), font, t.form_ink, crate::dimension(number_at.x - left - t.space_4));
            widget::paint_left(ui.painter(), rect.with_min_x(left), galley, t.form_ink);
            ui.painter().galley(number_at, number, t.form_dim);
            let enabled = response.enabled();
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, *shown, *name));
            if ui.is_visible() {
                publish_both(&format!("{handles}:group:{name}"), rect);
            }
            if response.clicked() {
                let mut now: BTreeSet<String> = open.iter().map(|name| (*name).to_owned()).collect();
                if !now.remove(*name) {
                    now.insert((*name).to_owned());
                }
                state.by_hand = Some(now);
            }
            response.on_backed_text(torno_ui_text::format("ui.agent_chat_provider_models", &[("count", &count.to_string())]));
            None
        }
        Line::Choice(i) => {
            let choice = p.choices.get(*i)?;
            let response = entry(ui, cut(choice.label, LABEL_CUT), None, choice.value == p.current_value);
            if ui.is_visible() {
                publish_both(&format!("{handles}:{}", choice.value), response.rect);
            }
            let picked = response.clicked().then(|| Picked::Listed(choice.value.to_owned()));
            if !choice.tip.is_empty() {
                response.on_backed_text(cut(choice.tip, TIP_CUT).to_owned());
            }
            picked
        }
        Line::Custom => {
            let typed = state.filter.trim();
            let words = torno_ui_text::format("ui.agent_chat_model_custom", &[("model", cut(typed, LABEL_CUT))]);
            let response = entry(ui, &words, None, false);
            if ui.is_visible() {
                publish_both(&format!("{handles}:custom"), response.rect);
            }
            response.clicked().then(|| Picked::Custom(typed.to_owned()))
        }
    }
}

fn contents(ui: &mut Ui, p: &SearchPicker<'_>, trigger: &Response, state_id: Id, state: &mut State) -> Option<Picked> {
    let t = Tokens::get();
    if state.size.is_none() {
        let rows = lines(p, state).len();
        state.size = Some(list_size(ui, ui.ctx(), p, rows, trigger.rect.width()));
    }
    let size = state.size.unwrap_or_default();
    ui.set_width(size.x);
    let search = state_id.with("search");
    let before = state.filter.clone();
    let found = searching(ui, search, &mut state.filter, p.hint, size.x, Ground::Input, Some(SEARCH_LIMIT));
    if !state.focused {
        found.request_focus();
        state.focused = found.has_focus();
    }
    if ui.is_visible() {
        publish_both(&format!("{}:search", p.handles), found.rect);
    }
    if state.filter != before {
        state.by_hand = None;
    }
    let lines = lines(p, state);
    let open: Vec<&str> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Fold { name, open: true, .. } => Some(*name),
            _ => None,
        })
        .collect();
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().max_height(size.y).min_scrolled_height(size.y).auto_shrink([false, false]).show_rows(
        ui,
        t.control_height,
        lines.len(),
        |ui, shown| {
            for line in lines.get(shown).unwrap_or_default() {
                picked = line_row(ui, p, state, line, &open).or(picked.take());
            }
        },
    );
    if let Some(note) = p.note.filter(|note| !note.is_empty()) {
        let text = egui::RichText::new(cut(note, NOTE_CUT)).size(t.font_small).color(t.form_dim);
        ui.add(egui::Label::new(text).wrap()).on_backed_text(cut(note, TIP_CUT).to_owned());
    }
    if found.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
        let typed = state.filter.trim().to_owned();
        if typed.is_empty() {
            ui.close();
        } else if let Some(entered) = entered(p, &typed, &lines) {
            picked = Some(entered);
        } else {
            found.request_focus();
        }
    }
    if picked.is_some() {
        trigger.request_focus();
        ui.close();
    }
    picked
}

/// A box that opens a searched list of choices, in groups that fold.
pub fn search_picker(ui: &mut Ui, p: SearchPicker<'_>) -> InnerResponse<Option<Picked>> {
    let box_id = ui.make_persistent_id(("kit-search-picker", p.id));
    let width = widget::available(ui);
    let response = ui.add_enabled_ui(p.enabled, |ui| combo(ui, box_id, width, p.current)).inner;
    widget::publish_value(ui, &response);
    if ui.is_visible() {
        publish_target(p.handles, response.rect);
        publish_handle(p.handles, response.rect.center());
    }
    let popup = box_id.with("list");
    let state_id = box_id.with("state");
    let mut state: State = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let menu = Menu { behaviour: PopupCloseBehavior::CloseOnClickOutside, ..Menu::panel(popup) };
    let picked = value_hosts::menu(&response, menu, |ui| contents(ui, &p, &response, state_id, &mut state)).flatten();
    if value_hosts::is_open(ui.ctx(), popup) {
        ui.data_mut(|d| d.insert_temp(state_id, state));
    } else {
        ui.data_mut(|d| d.remove::<State>(state_id));
    }
    InnerResponse::new(picked, response)
}
