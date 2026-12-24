//! A setting chosen among pictures.
use super::{Card, picture_card};
use crate::settings_search as search;
use crate::{ContentWidth, dimension};
use egui::{Painter, Rect, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

/// One of the pictures.
pub struct PictureChoice<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub figure: fn(&Painter, Rect),
}

/// The proportions of the cards of a page.
pub struct PictureChoiceSize {
    pub width: f32,
    pub aspect: f32,
    /// Whether to write the name of the setting over them, when the section does not.
    pub caption: bool,
}

/// The cards laid in rows as wide as the room allows.
struct Rows {
    width: f32,
    columns: usize,
}

impl Rows {
    fn new(ui: &Ui, options: &[PictureChoice<'_>], least: f32) -> Self {
        let t = Tokens::get();
        let room = dimension(ui.available_width());
        let named = options.iter().map(|option| ContentWidth::name(ui, option.label) + t.space_12);
        let width = named.fold(least, f32::max).min(room);
        // Whole pixels, or a row that fits by a hair would not.
        let density = ui.pixels_per_point().max(0.5);
        let width = (width * density).floor() / density;
        let columns = (room + t.space_10) / (width + t.space_10).max(1.0);
        Self { width, columns: (columns as usize).max(1) }
    }
}

/// Pictures of the usual size with the name of the setting over them. Returns the one picked.
pub fn settings_picture_choices(ui: &mut Ui, key: &str, label: &str, options: &[PictureChoice<'_>], selected: usize, enabled: bool) -> Option<usize> {
    let size = PictureChoiceSize { width: 5.0 * Tokens::get().space_24 - Tokens::get().space_4, aspect: 1.5, caption: true };
    settings_picture_choices_sized(ui, key, label, options, selected, enabled, size)
}

/// [`settings_picture_choices`] in the size a page asks for.
pub fn settings_picture_choices_sized(
    ui: &mut Ui,
    key: &str,
    label: &str,
    options: &[PictureChoice<'_>],
    selected: usize,
    enabled: bool,
    size: PictureChoiceSize,
) -> Option<usize> {
    let t = Tokens::get();
    let gap = t.space_10;
    let card = |option: &PictureChoice<'_>, chosen: bool, show: &mut dyn FnMut(&Card)| {
        show(&Card { label: option.label, sub: None, selected: chosen, enabled, aspect: size.aspect, figure: &option.figure });
    };
    let height = {
        let rows = Rows::new(ui, options, size.width);
        let lines = options.len().div_ceil(rows.columns) as f32;
        let one = if options.is_empty() { 0.0 } else { super::card_height(rows.width, size.aspect, false) };
        let caption = if size.caption { t.space_16 + gap } else { 0.0 };
        caption + lines * one + (lines - 1.0).max(0.0) * gap
    };
    let cards = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        // Measured again here, where a scroll bar may have taken some of the room.
        let rows = Rows::new(ui, options, size.width);
        if size.caption {
            crate::settings_inline_note(ui, label);
        }
        let mut picked = None;
        let mut found = search::texts_hit(ui, &[label]);
        for (line, choices) in options.chunks(rows.columns).enumerate() {
            ui.horizontal_top(|ui| {
                for (column, option) in choices.iter().enumerate() {
                    let index = line * rows.columns + column;
                    card(option, index == selected, &mut |card| {
                        let response = picture_card(ui, card, rows.width);
                        publish_target(&format!("prefs:{key}:{}", option.key), response.rect);
                        publish_target(&format!("dialog:{label}:{}", option.label), response.rect);
                        if !found && search::texts_hit(ui, &[option.label]) {
                            // The search stops once at the setting, at the first card it names.
                            search::remember(ui, option.label, response.rect);
                            found = true;
                        }
                        search::follow(ui, option.label, response.rect);
                        if enabled && response.clicked() {
                            picked = Some(index);
                        }
                    });
                }
            });
        }
        picked
    };
    crate::settings_form(ui, 0.0, |ui| {
        crate::form::sized_row(ui, label, height, |ui| {
            let names: Vec<&str> = options.iter().map(|option| option.label).collect();
            search::note_choices(ui, &names);
            ui.vertical(cards).inner
        })
    })
}
