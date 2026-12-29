// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme browser, segments, toolbar, slots, cards, and empty-state well for appearance preferences.

mod bar;
mod browser;
mod glyph;

use egui::{CursorIcon, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;

pub use bar::{ThemeSegment, theme_import_button, theme_segments, theme_toolbar};
pub use browser::{PageLabels, theme_browser, theme_empty};
pub use glyph::ThemeGlyph;

use crate::cards::{self, Card, Mark, Skin};
use crate::{
    BackingTooltipExt as _, Container, Surface, ThemeSample, dimension, icons, paint_text, paint_theme_sample, preferences, settings_search,
    type_face,
};

/// Thumbnail aspect ratio (width / height).
const WINDOW: f32 = 1.625;

fn room(ui: &Ui) -> f32 {
    let said = dimension(ui.available_width());
    if ui.is_visible() {
        let seen = (ui.clip_rect().right() - ui.next_widget_position().x).max(0.0);
        said.min(seen)
    } else {
        said
    }
}

fn left_out(ui: &mut Ui, words: &[&str]) -> bool {
    settings_search::note_unlabelled(ui, words);
    settings_search::querying(ui) && !settings_search::visible(ui, words)
}

fn findable(ui: &mut Ui, name: &str, rect: Rect) {
    settings_search::remember(ui, name, rect);
    settings_search::follow(ui, name, rect);
}

fn well<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let width = room(ui);
    let container = Container::new(ui.ctx(), Surface::Navigation);
    let frame = preferences::settings_card_frame(ui).inner_margin(0).stroke(Stroke::NONE);
    container
        .show_frame(ui, frame, ui.max_rect(), |ui| {
            ui.set_width(width);
            add(ui, width)
        })
        .inner
}

/// Descriptor for a day/night theme slot card.
pub struct ThemeSlot<'a> {
    pub title: &'a str,
    pub name: &'a str,
    pub hint: &'a str,
    pub aimed: bool,
    pub night: bool,
    pub width: f32,
    pub sample: ThemeSample,
}

/// Renders a day/night target theme slot card.
pub fn theme_slot(ui: &mut Ui, slot: &ThemeSlot<'_>) -> Response {
    if left_out(ui, &[slot.title, slot.name, slot.hint]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let window = vec2(2.0 * t.space_24 * WINDOW, 2.0 * t.space_24);
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(slot.width), window.y + 2.0 * t.space_8), Sense::click());

    let skin = Skin::new(slot.aimed, ui.is_enabled(), response.hovered(), response.has_focus());
    skin.paint(ui.painter(), rect);

    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let sample_rect = Rect::from_min_size(rect.min + Vec2::splat(t.space_8), window);
    paint_theme_sample(&painter, sample_rect, &slot.sample, f32::from(t.radius_md));

    let words_left = (sample_rect.right() + t.space_12).min(rect.right());
    let words_right = (rect.right() - t.space_8).max(words_left);
    let line = |index: f32| {
        Rect::from_min_max(
            pos2(words_left, sample_rect.top() + index * t.space_16),
            pos2(words_right, sample_rect.top() + (index + 1.0) * t.space_16),
        )
    };

    let line0 = line(0.0);
    let glyph_rect = Rect::from_center_size(pos2(line0.left() + t.space_6, line0.center().y), Vec2::splat(t.space_12));
    let glyph_kind = if slot.night { ThemeGlyph::Moon } else { ThemeGlyph::Sun };
    glyph_kind.paint(&painter, glyph_rect, t.form_dim);
    paint_text(
        ui,
        line0.with_min_x((line0.left() + t.space_16).min(line0.right())),
        slot.title,
        FontId::proportional(t.font_small),
        t.form_dim,
        false,
    );
    paint_text(ui, line(1.0), slot.name, type_face::semibold(t.font_label), skin.ink, false);
    paint_text(ui, line(2.0), slot.hint, FontId::proportional(t.font_small), t.form_dim, false);

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, slot.aimed, slot.title));
    findable(ui, slot.title, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Descriptor for a theme card in the theme carousel or grid.
pub struct ThemeCard<'a> {
    pub name: &'a str,
    pub note: &'a str,
    pub options: Option<&'a str>,
    pub sample: ThemeSample,
    pub selected: bool,
    pub dark: bool,
    pub high: bool,
    pub day: bool,
    pub night: bool,
}

/// Renders a theme preview card with tone/contrast/slot/options badge overlays.
pub fn theme_card(ui: &mut Ui, card: &ThemeCard<'_>, width: f32) -> Response {
    let t = Tokens::get();
    let sample = card.sample;
    let picture = Card {
        label: card.name,
        sub: Some(card.note),
        selected: card.selected,
        enabled: true,
        aspect: WINDOW,
        figure: &move |painter, rect| paint_theme_sample(painter, rect, &sample, f32::from(t.radius_md)),
    };
    let response = cards::pictured(ui, &picture, width, Mark::Free);
    let rect = response.rect;

    if rect.is_positive() {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let edge = t.space_14;
        let top = rect.top() + edge;
        let step = 2.0 * t.space_8 + t.space_2;

        // Top-left badges (tone + optional high-contrast)
        let mut left_x = rect.left() + edge;
        let tone_glyph = if card.dark { ThemeGlyph::Moon } else { ThemeGlyph::Sun };
        for glyph_kind in [Some(tone_glyph), card.high.then_some(ThemeGlyph::Contrast)].into_iter().flatten() {
            let center = pos2(left_x, top);
            painter.circle_filled(center, t.space_8, t.panel);
            glyph_kind.paint(&painter, Rect::from_center_size(center, Vec2::splat(t.space_10)), t.form_dim);
            left_x += step;
        }

        // Top-right badges (night / day / active check)
        let mut right_x = rect.right() - edge;
        let active_only = card.selected && !card.day && !card.night;
        for glyph_kind in [card.night.then_some(ThemeGlyph::Moon), card.day.then_some(ThemeGlyph::Sun), active_only.then_some(ThemeGlyph::Check)]
            .into_iter()
            .flatten()
        {
            let center = pos2(right_x, top);
            painter.circle_filled(center, t.space_8, t.form_primary_fill);
            glyph_kind.paint(&painter, Rect::from_center_size(center, Vec2::splat(t.space_10)), t.on_accent);
            right_x -= step;
        }

        // Bottom-right options indicator disc
        if let Some(help) = card.options {
            let foot = rect.top() + t.space_4 + (rect.width() - 2.0 * t.space_4).max(0.0) / WINDOW - t.space_10;
            let center = pos2(rect.right() - edge, foot);
            painter.circle_filled(center, t.space_8, t.panel);
            icons::paint_ink(&painter, Rect::from_center_size(center, Vec2::splat(t.space_10)), "settings", t.form_dim);
            return response.backing_on_hover_text(help);
        }
    }

    response
}

fn paint_focus_frame(painter: &egui::Painter, rect: Rect, radius: u8, fill: egui::Color32, focused: bool) {
    let t = Tokens::get();
    let stroke = if focused { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
}
