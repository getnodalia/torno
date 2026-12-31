// SPDX-License-Identifier: MIT OR Apache-2.0
//! The answers of a card: its footer, the same answers in a heading, and the keys that give them.

use egui::{Context, CornerRadius, FontId, Id, Key, Modifiers, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect, publish_target};

use super::buttons::{Tone, paint_button};
use crate::widget::{self, hand};
use crate::{dimension, type_face};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    None,
    Ok,
    Cancel,
    Apply,
}

#[derive(Default)]
pub struct Footer<'a> {
    pub apply: Option<&'a str>,
    pub status: Option<&'a str>,
    pub selected: Option<Action>,
    pub danger: bool,
    pub corners: Option<CornerRadius>,
    pub nothing_to_apply: bool,
    /// The answers share the whole width and name their keys, as a feature's form does.
    pub wide: bool,
}

const SETTINGS_WINDOW: &str = "torno-kit/settings-window";

/// Says that the settings window is up, in the layer of `ui`: what lies under it keeps its hands
/// off Escape and Enter.
pub(crate) fn settings_window_shown(ui: &Ui) {
    let at = (ui.ctx().cumulative_pass_nr(), ui.layer_id());
    ui.ctx().data_mut(|data| data.insert_temp(Id::unique(SETTINGS_WINDOW), at));
}

/// Whether `ui` is drawn below a settings window that was up in this pass or the one before.
fn under_settings(ui: &Ui) -> bool {
    let shown: Option<(u64, egui::LayerId)> = ui.ctx().data(|data| data.get_temp(Id::unique(SETTINGS_WINDOW)));
    let Some((pass, settings)) = shown else { return false };
    let mine = ui.layer_id();
    if pass.saturating_add(1) < ui.ctx().cumulative_pass_nr() || mine == settings {
        return false;
    }
    // Layers come bottom first.
    ui.ctx().memory(|memory| {
        let mut layers = memory.layer_ids();
        layers.find(|layer| *layer == mine || *layer == settings) == Some(mine)
    })
}

/// Escape cancels; Enter accepts while that is possible and nothing has the keyboard.
///
/// Escape is read, not taken: the owner asks whether it was pressed to tell it from the Cancel button.
pub fn keyboard(ctx: &Context, ok_enabled: bool) -> Action {
    let free = ctx.memory(|m| m.focused().is_none());
    ctx.input_mut(|input| {
        if input.modifiers.matches_logically(Modifiers::NONE) && input.key_pressed(Key::Escape) {
            Action::Cancel
        } else if ok_enabled && free && input.consume_key(Modifiers::NONE, Key::Enter) {
            Action::Ok
        } else {
            Action::None
        }
    })
}

/// One answer button at `rect`. Returns whether it was clicked.
fn answer(ui: &mut Ui, id: Id, rect: Rect, label: &str, tone: Tone, enabled: bool, key: Option<&str>, target: &str) -> bool {
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let enabled = enabled && ui.is_enabled();
    let mut response = if enabled { hand(response) } else { response };
    response.flags.set(egui::response::Flags::ENABLED, enabled);
    let shown = torno_ui_text::tr_label(label);
    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, tone);
        let t = Tokens::get();
        let galley = widget::line(ui, shown, type_face::semibold(t.font_button), ink, rect.width() - 4.0);
        let cap = key.map(|key| widget::unwrapped(ui, key, type_face::medium(t.font_small), ink));
        let words = galley.size().x;
        match cap.filter(|cap| words + cap.size().x + KEY_ROOM <= rect.width()) {
            Some(cap) => {
                let left = rect.center().x - (words + cap.size().x + KEY_GAP) / 2.0;
                widget::paint_left(ui.painter(), Rect::from_min_max(pos2(left, rect.top()), rect.max), galley, ink);
                let quiet = ink.gamma_multiply(0.62);
                widget::paint_left(ui.painter(), Rect::from_min_max(pos2(left + words + KEY_GAP, rect.top()), rect.max), cap, quiet);
            }
            None => widget::paint_centred(ui.painter(), rect, galley, ink),
        }
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, shown));
    if ui.is_visible() {
        publish_target(target, rect);
        publish_handle(&format!("dialog:{shown}"), rect.center());
    }
    response.clicked()
}

/// Between an answer's words and the key that gives it, and what the pair needs of its button.
const KEY_GAP: f32 = 6.0;
const KEY_ROOM: f32 = KEY_GAP + 16.0;

fn words_width(ui: &Ui, label: &str) -> f32 {
    let t = Tokens::get();
    let words = widget::unwrapped(ui, torno_ui_text::tr_label(label), type_face::bold(t.font_button), egui::Color32::PLACEHOLDER);
    (words.size().x + 2.0 * t.space_16).ceil()
}

/// The footer of a card, with room at its left for what a panel adds there.
pub fn footer_with(ui: &mut Ui, ok_label: &str, cancel_label: &str, ok_enabled: bool, options: Footer<'_>, leading: impl FnOnce(&mut Ui)) -> Action {
    let t = Tokens::get();
    let width = widget::available(ui);
    let height = t.form_footer_height;
    let (band, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if t.dialog_footer != t.dialog_body {
        let lower = options.corners.unwrap_or(CornerRadius::same(t.radius_xl));
        let radius = CornerRadius { nw: 0, ne: 0, sw: lower.sw.saturating_sub(1), se: lower.se.saturating_sub(1) };
        ui.painter().rect_filled(band, radius, t.dialog_footer);
    }
    let base = Id::unique(("torno-kit/footer", ui.scope_id()));
    let button_height = t.control_height.max(t.form_button_height).min(height);
    let top = band.center().y - button_height / 2.0;
    let ok_shown = !ok_label.is_empty();
    let ok_live = ok_enabled && ok_shown;
    let apply = options.apply.filter(|label| !label.is_empty());
    let apply_live = ok_enabled && !options.nothing_to_apply && apply.is_some();
    let named = options.selected.filter(|a| *a != Action::Ok);
    let tone = |action: Action, usual: Tone| if named == Some(action) { Tone::Selected } else { usual };
    let ok_tone = match (named, options.danger) {
        (Some(_), _) => Tone::Normal,
        (None, true) => Tone::Danger,
        (None, false) => Tone::Primary,
    };

    let mut right = band.right() - t.space_12;
    let mut place = |width: f32| {
        let rect = Rect::from_min_max(pos2(right - width, top), pos2(right, top + button_height));
        right -= width + t.space_8;
        rect
    };
    let mut action = Action::None;
    let mut used: Option<Rect> = None;
    let mut note = |rect: Rect| used = Some(used.map_or(rect, |u| u.union(rect)));
    // With Apply or a status beside them the answers keep to their own widths.
    let wide = options.wide && ok_shown && !cancel_label.is_empty() && apply.is_none() && options.status.is_none_or(str::is_empty);
    let share = (width - 2.0 * t.space_12 - t.space_8) / 2.0;
    let answer_width = |ui: &Ui, label: &str| if wide { share.max(0.0) } else { words_width(ui, label) };
    if ok_shown {
        let rect = place(answer_width(ui, ok_label).max(if wide { 0.0 } else { 3.0 * t.space_24 }));
        note(rect);
        if answer(ui, base.with("ok"), rect, ok_label, ok_tone, ok_live, options.wide.then_some("↵"), "dialog:ok") {
            action = Action::Ok;
        }
    }
    if let Some(label) = apply {
        let rect = place(words_width(ui, label));
        note(rect);
        if answer(ui, base.with("apply"), rect, label, tone(Action::Apply, Tone::Normal), apply_live, None, "dialog:apply") {
            action = Action::Apply;
        }
    }
    if !cancel_label.is_empty() {
        let rect = place(answer_width(ui, cancel_label));
        note(rect);
        if answer(
            ui,
            base.with("cancel"),
            rect,
            cancel_label,
            tone(Action::Cancel, Tone::Normal),
            true,
            options.wide.then_some("Esc"),
            "dialog:cancel",
        ) {
            action = Action::Cancel;
        }
    }

    let free = Rect::from_min_max(pos2(band.left() + t.space_12, band.top()), pos2(right, band.bottom()));
    if free.width() > 0.0 {
        // A child of its own, so that nothing here moves the ids of the buttons.
        let builder = egui::UiBuilder::new().scope_id(base.with("leading")).max_rect(free).layout(egui::Layout::left_to_right(egui::Align::Center));
        let mut child = ui.new_child(builder);
        child.set_clip_rect(free.intersect(ui.clip_rect()));
        leading(&mut child);
        let leading_rect = child.min_rect();
        if leading_rect.is_positive() {
            note(leading_rect);
        }
        let rest = child.available_rect_before_wrap().intersect(free);
        if let Some(status) = options.status.filter(|s| !s.is_empty())
            && rest.width() > t.space_8
        {
            crate::text::paint_text(ui, rest, status, FontId::proportional(t.font_small), t.form_dim, false);
            // Painted words are not widgets: say them to assistive tools too.
            let said = ui.interact(rest, base.with("status"), egui::Sense::hover());
            said.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, status));
        }
    }

    if ui.is_visible() {
        publish_rect("dialog:footer", band);
        if let Some(used) = used {
            publish_rect("dialog:footer:actions", used);
        }
    }
    publish_count("dialog:ok:enabled", f64::from(u8::from(ok_live)));
    publish_count("dialog:apply:enabled", f64::from(u8::from(apply_live)));
    if action == Action::None && ui.is_enabled() && !under_settings(ui) {
        action = keyboard(ui.ctx(), ok_live);
    }
    action
}

/// The footer of a card: OK, Apply and Cancel from the right. Empty labels leave buttons out.
pub fn footer(ui: &mut Ui, ok_label: &str, cancel_label: &str, ok_enabled: bool, options: Footer<'_>) -> Action {
    footer_with(ui, ok_label, cancel_label, ok_enabled, options, |_| {})
}

/// The answers of a card laid out in its heading band.
pub struct HeaderActions<'a> {
    id: Id,
    items: Vec<(Action, &'a str, Rect)>,
}

impl<'a> HeaderActions<'a> {
    /// Lays the answers out right to left from `right`, each sized by its words in bold.
    pub fn new(ui: &Ui, band: Rect, right: f32, ok: &'a str, apply: Option<&'a str>, cancel: &'a str) -> Self {
        let t = Tokens::get();
        let height = dimension(t.control_height.min(band.height()));
        let top = band.center().y - height / 2.0;
        let mut at = right;
        let mut items = Vec::new();
        for (action, label) in [(Action::Ok, ok), (Action::Apply, apply.unwrap_or("")), (Action::Cancel, cancel)] {
            if label.is_empty() {
                continue;
            }
            let width = words_width(ui, label);
            items.push((action, label, Rect::from_min_max(pos2(at - width, top), pos2(at, top + height))));
            at -= width + t.space_6;
        }
        Self { id: Id::unique(("torno-kit/header-actions", ui.scope_id())), items }
    }

    /// Where the answers start, or `right` if there are none.
    pub fn left(&self, right: f32) -> f32 {
        self.items.iter().map(|(_, _, rect)| rect.left()).fold(right, f32::min)
    }

    pub fn rect(&self, action: Action) -> Option<Rect> {
        self.items.iter().find(|(a, _, _)| *a == action).map(|(_, _, rect)| *rect)
    }

    pub fn show(&mut self, ui: &mut Ui, ok_enabled: bool) -> Action {
        let mut picked = Action::None;
        let mut all: Option<Rect> = None;
        for (action, label, rect) in &self.items {
            let (tone, target) = match action {
                Action::Ok => (Tone::Primary, "dialog:ok"),
                Action::Apply => (Tone::Normal, "dialog:apply"),
                _ => (Tone::Normal, "dialog:cancel"),
            };
            let enabled = *action == Action::Cancel || ok_enabled;
            if answer(ui, self.id.with(target), *rect, label, tone, enabled, None, target) {
                picked = *action;
            }
            all = Some(all.map_or(*rect, |a| a.union(*rect)));
        }
        if ui.is_visible() {
            if let Some(all) = all {
                publish_rect("dialog:header:actions", all);
            }
            // As the footer does: a card without OK or Apply says they cannot be pressed.
            let live = |wanted: Action| ok_enabled && self.items.iter().any(|(a, _, _)| *a == wanted);
            publish_count("dialog:ok:enabled", f64::from(u8::from(live(Action::Ok))));
            publish_count("dialog:apply:enabled", f64::from(u8::from(live(Action::Apply))));
        }
        if picked == Action::None && ui.is_enabled() && !under_settings(ui) {
            picked = keyboard(ui.ctx(), ok_enabled);
        }
        picked
    }
}
