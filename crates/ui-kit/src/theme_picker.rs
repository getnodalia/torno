//! The parts of the picker of colour themes: filters, the themes of the day and of the night, and
//! a strip or a grid of cards, each with a small window in the colours of its theme.
use crate::cards::{self, Card, Mark, Skin};
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, Container, ContentWidth, Surface, ThemeSample, dimension, paint_theme_sample};
use egui::{Color32, CursorIcon, FontId, InnerResponse, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

mod bar;
mod browser;
mod glyph;

pub use bar::{ThemeSegment, theme_segments, theme_toolbar};
pub use browser::{PageLabels, theme_browser};
pub use glyph::ThemeGlyph;

/// The width over the height of the small window on a card.
const WINDOW: f32 = 1.625;

/// The width there is on screen, which can be less than what the page says it has.
fn room(ui: &Ui) -> f32 {
    let said = dimension(ui.available_width());
    let seen = ui.clip_rect().right() - ui.next_widget_position().x;
    if ui.is_visible() { said.min(seen.max(0.0)) } else { said }
}

/// Whether a search leaves out a control with these words.
fn left_out(ui: &mut Ui, words: &[&str]) -> bool {
    search::note_unlabelled(ui, words);
    search::querying(ui) && !search::visible(ui, words)
}

/// Lets the search find a control and take one to it.
fn findable(ui: &mut Ui, name: &str, rect: Rect) {
    search::remember(ui, name, rect);
    search::follow(ui, name, rect);
}

fn square(center: Pos2, side: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(side))
}

/// The button that brings a theme from a file.
pub fn theme_import_button(ui: &mut Ui, label: &str) -> Response {
    if left_out(ui, &[label]) {
        return search::hidden_response(ui);
    }
    let t = Tokens::get();
    let width = 2.0 * t.space_10 + t.space_14 + t.space_6 + ContentWidth::name(ui, label);
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let fill = if response.hovered() { t.hover } else { t.control_fill };
    let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    ui.painter().rect(rect, t.control_radius, fill, ring, StrokeKind::Inside);
    let icon = square(pos2(rect.left() + t.space_10 + t.space_14 / 2.0, rect.center().y), t.space_14);
    ThemeGlyph::Import.paint(ui.painter(), icon, t.form_ink);
    let words = rect.with_min_x(icon.right() + t.space_6);
    paint_text(ui, words, label, FontId::proportional(t.font_label), t.form_ink, false);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    findable(ui, label, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The theme of the day or of the night, when the application follows the system.
pub struct ThemeSlot<'a> {
    pub title: &'a str,
    pub name: &'a str,
    pub hint: &'a str,
    /// Whether the cards below change this one.
    pub aimed: bool,
    pub night: bool,
    pub width: f32,
    pub sample: ThemeSample,
}

pub fn theme_slot(ui: &mut Ui, slot: &ThemeSlot<'_>) -> Response {
    if left_out(ui, &[slot.title, slot.name, slot.hint]) {
        return search::hidden_response(ui);
    }
    let t = Tokens::get();
    let window = vec2(2.0 * t.space_24 * WINDOW, 2.0 * t.space_24);
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(slot.width), window.y + 2.0 * t.space_8), Sense::click());
    let skin = Skin::new(slot.aimed, ui.is_enabled(), response.hovered(), response.has_focus());
    skin.paint(ui.painter(), rect);
    let sample = Rect::from_min_size(rect.min + Vec2::splat(t.space_8), window);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint_theme_sample(&painter, sample, &slot.sample, f32::from(t.radius_md));

    // Three lines: which one it is, its name and what a click does.
    let words = rect.with_min_x((sample.right() + t.space_12).min(rect.right())).with_max_x(rect.right() - t.space_8);
    let line = |index: f32| Rect::from_min_size(pos2(words.left(), sample.top() + index * t.space_16), vec2(words.width().max(0.0), t.space_16));
    let small = FontId::proportional(t.font_small);
    let title = line(0.0);
    let glyph = if slot.night { ThemeGlyph::Moon } else { ThemeGlyph::Sun };
    glyph.paint(&painter, square(pos2(title.left() + t.space_6, title.center().y), t.space_12), t.form_dim);
    paint_text(ui, title.with_min_x(title.left() + t.space_16), slot.title, small.clone(), t.form_dim, false);
    paint_text(ui, line(1.0), slot.name, semibold(t.font_label), skin.ink, false);
    paint_text(ui, line(2.0), slot.hint, small, t.form_dim, false);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), slot.aimed, slot.title));
    findable(ui, slot.title, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A theme to choose.
pub struct ThemeCard<'a> {
    pub name: &'a str,
    pub note: &'a str,
    /// Says that it has options of its own.
    pub options: Option<&'a str>,
    pub sample: ThemeSample,
    pub selected: bool,
    pub dark: bool,
    pub high: bool,
    /// Whether it is the theme of the day or of the night.
    pub day: bool,
    pub night: bool,
}

pub fn theme_card(ui: &mut Ui, card: &ThemeCard<'_>, width: f32) -> Response {
    let t = Tokens::get();
    let corners = f32::from(t.radius_md);
    let picture = Card {
        label: card.name,
        sub: Some(card.note),
        selected: card.selected,
        enabled: true,
        aspect: WINDOW,
        figure: &|painter, rect| paint_theme_sample(painter, rect, &card.sample, corners),
    };
    let response = cards::pictured(ui, &picture, width, Mark::Free);
    let rect = response.rect;
    if !rect.is_positive() {
        return response;
    }
    let edge = t.space_14;
    let top = rect.top() + edge;
    // At the left what the theme is, on a ground of its own to be read over any colours.
    let kind = [Some(if card.dark { ThemeGlyph::Moon } else { ThemeGlyph::Sun }), card.high.then_some(ThemeGlyph::Contrast)];
    disc(ui, pos2(rect.left() + edge, top), kind.into_iter().flatten(), (t.panel, t.form_dim), 1.0);
    // At the right what it is used for.
    let chosen = card.selected && !card.day && !card.night;
    let uses = [card.night.then_some(ThemeGlyph::Moon), card.day.then_some(ThemeGlyph::Sun), chosen.then_some(ThemeGlyph::Check)];
    let filled = (t.form_primary_fill, t.on_accent);
    disc(ui, pos2(rect.right() - edge, top), uses.into_iter().flatten(), filled, -1.0);
    let Some(help) = card.options else {
        return response;
    };
    let foot = rect.top() + t.space_4 + (rect.width() - 2.0 * t.space_4) / WINDOW - t.space_10;
    let center = pos2(rect.right() - edge, foot);
    ui.painter().circle_filled(center, t.space_8, t.panel);
    crate::icons::paint_ink(ui.painter(), square(center, t.space_10), "settings", t.form_dim);
    response.backing_on_hover_text(help)
}

/// Marks on discs in a row, from `at` towards the side `step` says.
fn disc(ui: &Ui, at: Pos2, glyphs: impl Iterator<Item = ThemeGlyph>, (fill, ink): (Color32, Color32), step: f32) {
    let t = Tokens::get();
    for (index, glyph) in glyphs.enumerate() {
        let center = at + vec2(step * index as f32 * (2.0 * t.space_8 + t.space_2), 0.0);
        ui.painter().circle_filled(center, t.space_8, fill);
        glyph.paint(ui.painter(), square(center, t.space_10), ink);
    }
}

/// The ground the cards are on.
fn well<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui, f32) -> R) -> InnerResponse<R> {
    let container = Container::new(ui.ctx(), Surface::Navigation);
    let frame = crate::preferences::settings_card_frame(ui).inner_margin(0).stroke(Stroke::NONE);
    let width = room(ui);
    container.show_frame(ui, frame, ui.max_rect(), |ui| {
        ui.set_width(width);
        add(ui, width)
    })
}

/// What shows when the filters leave no theme, with the way out.
pub fn theme_empty(ui: &mut Ui, message: &str, clear: &str, reset: impl FnOnce()) {
    well(ui, |ui, _| {
        let t = Tokens::get();
        ui.set_min_height(4.0 * t.space_24);
        ui.vertical_centered(|ui| {
            ui.add_space(t.space_24);
            crate::text(ui, message, crate::Text::Inline);
            if ui.link(clear).clicked() {
                reset();
            }
        });
        publish_rect("prefs:theme_empty", ui.min_rect());
    });
}
