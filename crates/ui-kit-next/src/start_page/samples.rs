// SPDX-License-Identifier: MIT OR Apache-2.0
//! Equalized-row sample document cards for the start page.

use egui::{FontId, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};
use nodalia_theme::icons as ndl_icons;
use torno_theme::{Tokens, ndl};

use super::{Kit, Sample};
use crate::type_face;

const GAP: f32 = 12.0;
const NARROWEST: f32 = 168.0;
const MOST_COLUMNS: usize = 4;
const PICTURE: f32 = 108.0;
const RADIUS: f32 = 14.0;
const PAD: f32 = 12.0;
const INSET: f32 = 6.0;

pub(super) fn columns(room: f32, count: usize) -> (usize, f32) {
    let available = if room.is_finite() { room.max(1.0) } else { NARROWEST };
    let fit = ((available + GAP) / (NARROWEST + GAP)) as usize;
    let cols = fit.clamp(1, MOST_COLUMNS).min(count.max(1));
    let card_w = (available - GAP * (cols - 1) as f32) / cols as f32;
    (cols, card_w)
}

pub(super) fn show<A>(ui: &mut Ui, kit: &Kit<'_>, samples: Vec<Sample<'_, A>>) -> Option<A> {
    if samples.is_empty() {
        return None;
    }

    let t = Tokens::get();
    let p = &kit.look.palette;
    let (cols, card_w) = columns(ui.available_width(), samples.len());
    let text_w = (card_w - 2.0 * PAD).max(1.0);
    let title_font = type_face::semibold(t.font_button);
    let desc_font = FontId::proportional(t.font_body);
    let primary = ndl::c(p.text_primary);
    let secondary = ndl::c(p.text_secondary);

    ui.spacing_mut().item_spacing.y = GAP;
    let mut picked: Option<usize> = None;

    for (row_idx, row) in samples.chunks(cols).enumerate() {
        let galleys: Vec<_> = row
            .iter()
            .map(|sample| {
                let name = ui.painter().layout(sample.title.as_ref().to_owned(), title_font.clone(), primary, text_w);
                let about = ui.painter().layout(sample.description.as_ref().to_owned(), desc_font.clone(), secondary, text_w);
                let h = INSET + PICTURE + 10.0 + name.size().y + 3.0 + about.size().y + PAD;
                (name, about, h)
            })
            .collect();
        let row_height = galleys.iter().map(|(_, _, h)| *h).fold(0.0_f32, f32::max);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (col_idx, (sample, (name_galley, about_galley, _))) in row.iter().zip(galleys).enumerate() {
                let index = row_idx * cols + col_idx;
                let id = format!("{}:sample:{index}", kit.id);
                let (rect, _) = ui.allocate_exact_size(vec2(card_w, row_height), Sense::hover());
                let response = ui.interact(rect, ui.make_persistent_id(&id), Sense::click());
                let enabled = ui.is_enabled();
                response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, sample.title.as_ref()));

                let bg = if response.hovered() { ndl::c(p.control_bg_hover) } else { ndl::c(p.surface_raised) };
                ui.painter().rect_filled(rect, RADIUS, bg);

                let well = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2((rect.width() - 2.0 * INSET).max(0.0), PICTURE));
                ui.painter().rect_filled(well, RADIUS - INSET, ndl::c(p.surface_sunken));

                if let Some((tex, size)) = sample.thumbnail
                    && size.is_finite()
                    && size.x > 0.0
                    && size.y > 0.0
                {
                    let scale = (well.size() / size).min_elem();
                    let picture = Rect::from_center_size(well.center(), size * scale);
                    egui::Image::new((tex, picture.size())).corner_radius(RADIUS - INSET).paint_at(ui, picture);
                } else if let Some(glyph) = ndl_icons::get(sample.icon) {
                    let icon_rect = Rect::from_center_size(well.center(), vec2(28.0, 28.0));
                    ndl_icons::suite::paint_tool(ui.painter(), icon_rect, glyph, secondary, ndl::c(p.accent_default));
                }

                let x = rect.left() + PAD;
                let name_top = well.bottom() + 10.0;
                let about_top = name_top + name_galley.size().y + 3.0;
                ui.painter().galley(pos2(x, name_top), name_galley, primary);
                ui.painter().galley(pos2(x, about_top), about_galley, secondary);

                kit.publish(&id, &response, RADIUS);
                if picked.is_none() && response.clicked() {
                    picked = Some(index);
                }
            }
        });
    }

    picked.and_then(|index| samples.into_iter().nth(index).map(|s| s.chosen))
}
