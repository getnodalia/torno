// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torno's confirmation dialog: a modal NDL island with a tinted badge, a title, the caller's
//! message and a row of filled pill buttons. No outlines, rules or footer band.
//!
//! Return routes: Escape and the dismiss button answer [`Action::Cancel`], Enter gives the
//! selected (by default the main) answer while the inputs are valid, the × reports `closed`.
//! The host may let a typed first letter answer a button ([`set_dialog_mnemonics`]).

use crate::ink::Ink;
use crate::ui_kit::{Action, Container, Surface, frame::Side, type_face};
use egui::{Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use nodalia_theme::engineering::layout;

const WIDTH: f32 = 396.0;
const PAD: f32 = 20.0;
const BADGE: f32 = 36.0;
const CLOSE: f32 = 26.0;
const PILL: f32 = 28.0;
const FOOTER: f32 = 56.0;
const GAP: f32 = 8.0;
const PRIMARY_MIN: f32 = 80.0;

thread_local! {
    /// Off unless the host turns it on: typing then does nothing to a dialog's buttons.
    static MNEMONICS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Do dialog buttons answer the first letter of their labels? See [`set_dialog_mnemonics`].
pub fn dialog_mnemonics() -> bool {
    MNEMONICS.with(std::cell::Cell::get)
}

/// The host turns the first-letter button accelerators on or off.
pub fn set_dialog_mnemonics(on: bool) {
    MNEMONICS.with(|cell| cell.set(on));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Warning,
    Danger,
    Info,
}

pub struct Confirm<'a> {
    id: Id,
    icon: &'a str,
    title: &'a str,
    tone: Tone,
    ok: &'a str,
    cancel: &'a str,
    left: Option<&'a str>,
    secondary_left: bool,
    selected: Option<Action>,
    detail: Option<&'a str>,
}

impl<'a> Confirm<'a> {
    pub fn new(id: Id, icon: &'a str, title: &'a str) -> Self {
        let (ok, cancel) = ("OK", "Cancel");
        Self { id, icon, title, tone: Tone::Info, ok, cancel, left: None, secondary_left: false, selected: None, detail: None }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The main and dismissing answers, and an optional third one at the left.
    pub fn actions(mut self, ok: &'a str, cancel: &'a str, left: Option<&'a str>) -> Self {
        (self.ok, self.cancel, self.left) = (ok, cancel, left);
        self
    }

    /// Fill the left action like the dismissing one instead of showing it as quiet text.
    pub fn secondary_left(mut self) -> Self {
        self.secondary_left = true;
        self
    }

    /// The answer Enter gives, drawn with the accent.
    pub fn selected(mut self, selected: Action) -> Self {
        self.selected = Some(selected);
        self
    }

    /// A read-only monospace note under the message.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = (!detail.is_empty()).then_some(detail);
        self
    }

    /// Show the dialog as a modal. Returns whether the × was clicked, and the answer.
    pub fn show(self, ctx: &egui::Context, valid: bool, message: impl FnOnce(&mut Ui)) -> (bool, Action) {
        // Reviewed reports and native pickers temporarily own input: keep the pending answer
        // untouched and resume when that boundary closes.
        if crate::ui_kit::input_blocked() {
            return (false, Action::None);
        }
        let ink = Ink::get();
        let mut frame = Container::new(ctx, Surface::Window).frame(ctx, ink.dialog_body, Side::Left).stroke(Stroke::NONE).inner_margin(0);
        frame.corner_radius = CornerRadius::same(layout::ISLAND_RADIUS as u8);
        let width = WIDTH.min(ctx.content_rect().width() - 2.0 * GAP).max(0.0);
        let shown = Container::new(ctx, Surface::Window).modal(self.id).backdrop_color(Color32::from_black_alpha(96)).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            let result = self.content(ui, valid, message);
            Container::finish_content(ui, frame);
            result
        });
        torno_ui_registry::publish_rect("dialog:window", shown.response.rect);
        shown.inner
    }

    /// The dialog's contents, for hosts that provide the surface themselves.
    pub fn content(&self, ui: &mut Ui, valid: bool, message: impl FnOnce(&mut Ui)) -> (bool, Action) {
        crate::ui_kit::scope(ui, |ui| {
            let ink = Ink::get();
            ui.spacing_mut().item_spacing.y = 0.0;
            let live = ui.is_enabled();
            // Taken before a focused button can read Enter as a different answer.
            let enter = live && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            let typed = if live && dialog_mnemonics() { self.first_letter(ui.ctx(), valid) } else { Action::None };
            let closed = self.body(ui, &ink, message);
            let clicked = self.footer(ui, &ink, valid);
            let escape = live && ui.input(|i| i.key_pressed(egui::Key::Escape));
            let action = if escape || clicked == Action::Cancel {
                Action::Cancel
            } else if enter && valid {
                self.selected.unwrap_or(Action::Ok)
            } else if clicked == Action::None {
                typed
            } else {
                clicked
            };
            (closed, action)
        })
    }

    fn body(&self, ui: &mut Ui, ink: &Ink, message: impl FnOnce(&mut Ui)) -> bool {
        let mut closed = false;
        egui::Frame::NONE.inner_margin(egui::Margin { left: PAD as i8, right: PAD as i8, top: PAD as i8, bottom: 4 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 6.0);
            ui.horizontal_top(|ui| {
                self.badge(ui, ink);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(0.0));
                    closed = self.heading(ui, ink);
                    message(ui);
                    if let Some(detail) = self.detail {
                        let mut note = egui::Frame::NONE.fill(raised(ink, 0.06)).inner_margin(egui::Margin::symmetric(10, 6));
                        note.corner_radius = CornerRadius::same(layout::ROW_RADIUS as u8);
                        note.show(ui, |ui| {
                            ui.set_min_width(ui.available_width().max(0.0));
                            crate::ui_kit::text(ui, detail, crate::ui_kit::Text::MonoNote("confirm_detail"));
                        });
                    }
                });
            });
        });
        closed
    }

    fn badge(&self, ui: &mut Ui, ink: &Ink) {
        let (disc, _) = ui.allocate_exact_size(vec2(BADGE, BADGE), Sense::hover());
        let (fill, ramp) = match self.tone {
            Tone::Danger => (ink.form_error_fill, None),
            Tone::Warning => (ink.warning_fill, Some("construction")),
            Tone::Info => (ink.selected_bg, None),
        };
        ui.painter().circle_filled(disc.center(), BADGE / 2.0, fill);
        // The icon keeps its own shading; only its ramp follows the tone.
        if self.tone == Tone::Danger {
            crate::icons::paint_danger(ui.painter(), disc.shrink(GAP), self.icon, 1.0);
        } else {
            crate::icons::paint_accented(ui.painter(), disc.shrink(GAP), self.icon, ramp, 1.0);
        }
        torno_ui_registry::publish_rect("confirm:disc", disc);
    }

    /// The title line with the × at its end. Returns whether the × was clicked.
    fn heading(&self, ui: &mut Ui, ink: &Ink) -> bool {
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), CLOSE), Sense::hover());
        let close = Rect::from_min_size(pos2((line.right() - CLOSE).max(line.left()), line.top()), vec2(CLOSE, CLOSE));
        let title = Rect::from_min_max(line.min, pos2(close.left(), line.bottom()));
        let text = egui::RichText::new(self.title).font(type_face::semibold(ink.font_heading)).color(ink.form_ink);
        ui.scope_builder(egui::UiBuilder::new().max_rect(title).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.add(egui::Label::new(text).truncate());
        });
        let response = ui.interact(close, ui.scope_id().with("confirm_close"), Sense::click());
        let lit = response.hovered() || response.has_focus();
        if lit {
            ui.painter().circle_filled(close.center(), CLOSE / 2.0, ink.hover);
        }
        let stroke = Stroke::new(1.5, if lit { ink.text } else { ink.text_dim });
        for arm in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
            ui.painter().line_segment([close.center() - arm, close.center() + arm], stroke);
        }
        let label = torno_ui_text::tr("ui.close");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        torno_ui_registry::publish_target("dialog:close", response.rect);
        torno_ui_registry::publish_rect("dialog:header", line);
        response.clicked()
    }

    fn footer(&self, ui: &mut Ui, ink: &Ink, valid: bool) -> Action {
        let ok_live = valid && !self.ok.is_empty();
        let (band, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), FOOTER), Sense::hover());
        let inner = band.shrink2(vec2(PAD, (FOOTER - PILL) / 2.0));
        torno_ui_registry::publish_rect("dialog:footer", band);
        torno_ui_registry::publish_rect("dialog:footer:actions", inner);
        torno_ui_registry::publish_count("dialog:ok:enabled", f64::from(ok_live && ui.is_enabled()));
        if self.left.is_some() {
            torno_ui_registry::publish_count("dialog:apply:enabled", f64::from(ui.is_enabled()));
        }
        let main = self.selected.unwrap_or(Action::Ok);
        let mut action = Action::None;
        let mut right = inner.right();
        for (answer, label, live) in [(Action::Ok, self.ok, ok_live), (Action::Cancel, self.cancel, true)] {
            if label.is_empty() {
                continue;
            }
            let look = if answer == main && live { Look::Main } else { Look::Filled };
            let width = self.width(ui, ink, label, if answer == Action::Ok { PRIMARY_MIN } else { 0.0 });
            let rect = Rect::from_min_size(pos2(right - width, inner.top()), vec2(width, PILL));
            if self.pill(ui, ink, rect, label, answer, look, live) {
                action = answer;
            }
            right = rect.left() - GAP;
        }
        if let Some(label) = self.left {
            let look = if main == Action::Apply {
                Look::Main
            } else if self.secondary_left {
                Look::Filled
            } else {
                Look::Quiet
            };
            let width = self.width(ui, ink, label, 0.0).min((right - inner.left()).max(0.0));
            let rect = Rect::from_min_size(inner.min, vec2(width, PILL));
            if self.pill(ui, ink, rect, label, Action::Apply, look, true) {
                action = Action::Apply;
            }
        }
        action
    }

    fn width(&self, ui: &Ui, ink: &Ink, label: &str, min: f32) -> f32 {
        let font = type_face::medium(ink.font_label);
        let galley = ui.painter().layout_no_wrap(torno_ui_text::tr_label(label).to_string(), font, ink.text);
        (galley.size().x + 2.0 * 14.0).max(min)
    }

    #[allow(clippy::too_many_arguments)] // one button's geometry, words and state
    fn pill(&self, ui: &mut Ui, ink: &Ink, rect: Rect, label: &str, answer: Action, look: Look, live: bool) -> bool {
        let live = live && ui.is_enabled();
        let sense = if live { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(("confirm_answer", answer_key(answer))), sense);
        let lit = live && (response.hovered() || response.has_focus());
        let danger = self.tone == Tone::Danger;
        let (fill, text) = match look {
            _ if !live => (raised(ink, 0.05), ink.text_dim),
            Look::Main if danger && answer == Action::Ok => (ink.form_error, ink.on_accent),
            Look::Main => (ink.accent, ink.on_accent),
            Look::Filled if danger && answer == Action::Ok => (raised(ink, 0.10), ink.form_error),
            Look::Filled => (raised(ink, 0.10), ink.text),
            Look::Quiet => (Color32::TRANSPARENT, ink.text_dim),
        };
        let radius = CornerRadius::same(layout::ROW_RADIUS as u8);
        ui.painter().rect_filled(rect, radius, fill);
        if lit {
            let wash = if look == Look::Main { ink.on_accent.gamma_multiply(0.12) } else { ink.hover };
            ui.painter().rect_filled(rect, radius, wash);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect.expand(2.0), radius, Stroke::new(1.0, ink.form_primary), egui::StrokeKind::Outside);
        }
        let shown = torno_ui_text::tr_label(label).to_string();
        let galley = ui.painter().layout_no_wrap(shown.clone(), type_face::medium(ink.font_label), text);
        ui.painter().with_clip_rect(rect).galley(rect.center() - galley.size() / 2.0, galley, text);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, live, &shown));
        torno_ui_registry::publish_target(answer_key(answer), response.rect);
        torno_ui_registry::publish_handle(&format!("dialog:{label}"), response.rect.center());
        live && response.clicked()
    }

    /// The button whose translated label starts with the typed letter. A letter two buttons
    /// share answers nothing, a disabled button swallows its own, and a focused field keeps it.
    fn first_letter(&self, ctx: &egui::Context, valid: bool) -> Action {
        if ctx.memory(|m| m.focused().is_some()) {
            return Action::None;
        }
        let buttons = [(Action::Ok, self.ok, valid), (Action::Apply, self.left.unwrap_or(""), true), (Action::Cancel, self.cancel, true)];
        ctx.input_mut(|input| {
            let hit = input.events.iter().enumerate().find_map(|(at, event)| {
                let egui::Event::Text(text) = event else { return None };
                let mut typed = text.chars();
                let (Some(letter), None) = (typed.next(), typed.next()) else { return None };
                let mut matching = buttons.iter().filter(|(_, label, _)| {
                    let first = torno_ui_text::tr_label(label).trim().chars().next();
                    first.is_some_and(|first| first.to_lowercase().eq(letter.to_lowercase()))
                });
                match (matching.next(), matching.next()) {
                    (Some((answer, _, live)), None) => Some((at, *answer, *live)),
                    _ => None,
                }
            });
            let Some((at, answer, live)) = hit else { return Action::None };
            input.events.remove(at);
            if live { answer } else { Action::None }
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Main,
    Filled,
    Quiet,
}

/// The dialog's own surface moved toward its text by `share`: a neutral that reads as a button in
/// both themes, where NDL's field fill is the light dialog's own white.
fn raised(ink: &Ink, share: f32) -> Color32 {
    ink.dialog_body.lerp_to_gamma(ink.text, share)
}

fn answer_key(answer: Action) -> &'static str {
    match answer {
        Action::Ok => "dialog:ok",
        Action::Apply => "dialog:apply",
        Action::Cancel | Action::None => "dialog:cancel",
    }
}

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;
