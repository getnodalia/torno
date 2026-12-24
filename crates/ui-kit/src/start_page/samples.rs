//! The sample designs: cards of a picture over a name and what the sample shows.
use super::{Kit, Sample};
use egui::{Galley, Rect, Sense, Ui, Vec2, pos2, vec2};
use std::sync::Arc;
use torno_theme::Tokens;

const GAP: f32 = 12.0;
/// A card never gets narrower than this while another column can go.
const NARROWEST: f32 = 168.0;
const MOST_COLUMNS: usize = 4;
const PICTURE: f32 = 108.0;
const RADIUS: f32 = 14.0;
/// Around the words, and between the picture and the card's edge.
const PAD: f32 = 12.0;
const INSET: f32 = 6.0;

/// The words of a card, laid out to its width.
struct Words {
    name: Arc<Galley>,
    about: Arc<Galley>,
}

impl Words {
    fn new<A>(ui: &Ui, kit: &Kit<'_>, sample: &Sample<'_, A>, width: f32) -> Self {
        let room = (width - 2.0 * PAD).max(1.0);
        let lay = |text: &str, font, ink| ui.painter().layout(text.to_owned(), font, ink, room);
        Self {
            name: lay(&sample.title, crate::type_face::semibold(Tokens::get().font_button), kit.ink(|p| p.text_primary)),
            about: lay(&sample.description, egui::FontId::proportional(Tokens::get().font_body), kit.ink(|p| p.text_secondary)),
        }
    }

    fn height(&self) -> f32 {
        INSET + PICTURE + 10.0 + self.name.size().y + 3.0 + self.about.size().y + PAD
    }
}

/// How many cards share a row `room` wide, and how wide each is.
pub(super) fn columns(room: f32, count: usize) -> (usize, f32) {
    let room = if room.is_finite() { room.max(1.0) } else { NARROWEST };
    let fit = ((room + GAP) / (NARROWEST + GAP)) as usize;
    let columns = fit.clamp(1, MOST_COLUMNS).min(count.max(1));
    (columns, (room - GAP * (columns - 1) as f32) / columns as f32)
}

pub(super) fn show<A>(ui: &mut Ui, kit: &Kit<'_>, samples: Vec<Sample<'_, A>>) -> Option<A> {
    let (columns, width) = columns(ui.available_width(), samples.len());
    ui.spacing_mut().item_spacing.y = GAP;
    let mut picked = None;
    for (row, cards) in samples.chunks(columns).enumerate() {
        let words: Vec<_> = cards.iter().map(|card| Words::new(ui, kit, card, width)).collect();
        // The cards of a row share the height of the longest.
        let height = words.iter().map(Words::height).fold(0.0, f32::max);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        for (column, (card, words)) in cards.iter().zip(words).enumerate() {
            let at = pos2(line.left() + column as f32 * (width + GAP), line.top());
            let index = row * columns + column;
            if draw(ui, kit, index, Rect::from_min_size(at, vec2(width, height)), card, words) {
                picked = Some(index);
            }
        }
    }
    samples.into_iter().nth(picked?).map(|sample| sample.chosen)
}

fn draw<A>(ui: &Ui, kit: &Kit<'_>, index: usize, rect: Rect, sample: &Sample<'_, A>, words: Words) -> bool {
    let id = format!("{}:sample:{index}", kit.id);
    let response = ui.interact(rect, ui.make_persistent_id(&id), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), sample.title.as_ref()));
    let painter = ui.painter();
    let ground = if response.hovered() { kit.ink(|p| p.control_bg_hover) } else { kit.ink(|p| p.surface_raised) };
    painter.rect_filled(rect, RADIUS, ground);
    let well = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2(rect.width() - 2.0 * INSET, PICTURE));
    painter.rect_filled(well, RADIUS - INSET, kit.ink(|p| p.surface_sunken));
    match sample.thumbnail.and_then(|(texture, size)| Some((texture, fitted(well, size)?))) {
        Some((texture, picture)) => {
            egui::Image::new((texture, picture.size())).corner_radius(RADIUS - INSET).paint_at(ui, picture);
        }
        None => {
            let icon = Rect::from_center_size(well.center(), Vec2::splat(28.0));
            super::paint_icon(kit, painter, icon, sample.icon, kit.ink(|p| p.text_secondary));
        }
    }
    let left = rect.left() + PAD;
    let name_top = well.bottom() + 10.0;
    let about_top = name_top + words.name.size().y + 3.0;
    painter.galley(pos2(left, name_top), words.name, kit.ink(|p| p.text_primary));
    painter.galley(pos2(left, about_top), words.about, kit.ink(|p| p.text_secondary));
    kit.publish(ui, &id, &response, RADIUS);
    response.clicked()
}

/// The largest rectangle of `size`'s shape centred in `well`, unless `size` is no size at all.
fn fitted(well: Rect, size: Vec2) -> Option<Rect> {
    let real = size.is_finite() && size.x > 0.0 && size.y > 0.0;
    real.then(|| Rect::from_center_size(well.center(), size * (well.size() / size).min_elem()))
}
