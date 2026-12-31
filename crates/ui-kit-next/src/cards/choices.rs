// SPDX-License-Identifier: MIT OR Apache-2.0
//! Responsive multi-row picture-choice groups for preferences pages.

use egui::{Painter, Rect, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::{Card, card_height, picture_card};
use crate::{ContentWidth, dimension, form, preferences, settings_form, settings_search};

/// One visual option inside [`settings_picture_choices`].
pub struct PictureChoice<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub figure: fn(&Painter, Rect),
}

/// Sizing parameters for [`settings_picture_choices_sized`].
pub struct PictureChoiceSize {
    pub width: f32,
    pub aspect: f32,
    pub caption: bool,
}

struct Rows {
    width: f32,
    columns: usize,
}

impl Rows {
    fn new(ui: &Ui, options: &[PictureChoice<'_>], least: f32) -> Self {
        let t = Tokens::get();
        let room = dimension(ui.available_width());
        let raw_width = options.iter().map(|opt| ContentWidth::name(ui, opt.label) + t.space_12).fold(least, f32::max).min(room);
        let density = ui.pixels_per_point().max(0.5);
        let width = (raw_width * density).floor() / density;
        let columns = (((room + t.space_10) / (width + t.space_10).max(1.0)) as usize).max(1);
        Self { width, columns }
    }
}

/// Renders a standard-sized row of picture choices.
pub fn settings_picture_choices(ui: &mut Ui, key: &str, label: &str, options: &[PictureChoice<'_>], selected: usize, enabled: bool) -> Option<usize> {
    let t = Tokens::get();
    settings_picture_choices_sized(
        ui,
        key,
        label,
        options,
        selected,
        enabled,
        PictureChoiceSize { width: 5.0 * t.space_24 - t.space_4, aspect: 1.5, caption: true },
    )
}

/// Renders picture choices with custom card width, aspect ratio, and optional inline caption.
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
    let initial = Rows::new(ui, options, size.width);
    let lines = options.len().div_ceil(initial.columns) as f32;
    let one = if options.is_empty() { 0.0 } else { card_height(initial.width, size.aspect, false) };
    let caption_h = if size.caption { t.space_16 + gap } else { 0.0 };
    let height = caption_h + lines * one + (lines - 1.0).max(0.0) * gap;

    settings_form(ui, 0.0, |ui| {
        form::sized_row(ui, label, height, |ui| {
            let names: Vec<&str> = options.iter().map(|opt| opt.label).collect();
            settings_search::note_choices(ui, &names);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                let rows = Rows::new(ui, options, size.width);
                if size.caption {
                    preferences::settings_inline_note(ui, label);
                }
                let mut found = settings_search::texts_hit(ui, &[label]);
                let mut picked = None;
                for (row_idx, chunk) in options.chunks(rows.columns).enumerate() {
                    let base = row_idx * rows.columns;
                    ui.horizontal_top(|ui| {
                        for (offset, option) in chunk.iter().enumerate() {
                            let index = base + offset;
                            let figure = option.figure;
                            let response = picture_card(
                                ui,
                                &Card { label: option.label, sub: None, selected: index == selected, enabled, aspect: size.aspect, figure: &figure },
                                rows.width,
                            );
                            publish_target(&format!("prefs:{key}:{}", option.key), response.rect);
                            publish_target(&format!("dialog:{label}:{}", option.label), response.rect);
                            if !found && settings_search::texts_hit(ui, &[option.label]) {
                                settings_search::remember(ui, option.label, response.rect);
                                found = true;
                            }
                            settings_search::follow(ui, option.label, response.rect);
                            if enabled && response.clicked() {
                                picked = Some(index);
                            }
                        }
                    });
                }
                picked
            })
            .inner
        })
    })
}
