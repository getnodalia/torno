// SPDX-License-Identifier: MIT OR Apache-2.0
//! Selectable preset card with icon tile, title, short summary, and corner checkmark.

use egui::{Color32, FontId, Painter, Rect, Response, Role, Ui, Vec2, pos2, vec2};
use torno_theme::Tokens;

use super::{Skin, paint_tick, place};
use crate::{dimension, text, type_face};

/// Renders a radio-style preset card with an icon tile, title, summary word, and selection tick.
pub fn preset_card(
    ui: &mut Ui,
    name: &str,
    word: &str,
    selected: bool,
    enabled: bool,
    icon: &dyn Fn(&Painter, Rect, Color32),
    width: f32,
) -> Response {
    let t = Tokens::get();
    let tile = t.space_24 + t.space_12;
    let size = vec2(dimension(width), tile + 2.0 * t.space_14);
    let at = match place(ui, &[name, word], size, enabled) {
        Ok(placed) => placed,
        Err(hidden) => return hidden,
    };

    let skin = Skin::new(selected, at.enabled, at.response.hovered(), at.response.has_focus());
    let rect = at.rect;
    skin.paint(at.face.painter(), rect);

    let ground = Rect::from_center_size(pos2(rect.left() + t.space_14 + tile / 2.0, rect.center().y), Vec2::splat(tile));
    let (fill, ink) = if selected { (t.form_primary_fill, t.on_accent) } else { (t.pref_well, t.form_dim) };
    at.face.painter().rect_filled(ground, t.radius_lg, fill);
    icon(at.face.painter(), ground.shrink(t.space_8), ink);

    let left = ground.right() + t.space_12;
    let right = (rect.right() - t.space_14 - t.space_24).max(left);
    let line1 = Rect::from_min_max(pos2(left, rect.center().y - t.space_16), pos2(right, rect.center().y));
    let line2 = Rect::from_min_max(pos2(left, rect.center().y), pos2(right, rect.center().y + t.space_16));
    text::paint_text(&at.face, line1, name, type_face::semibold(t.font_subtitle), skin.ink, false);
    text::paint_text(&at.face, line2, word, FontId::proportional(t.font_small), t.form_dim, false);

    if selected {
        paint_tick(at.face.painter(), pos2(rect.right() - t.space_14 - t.space_8, rect.center().y));
    }

    at.finish(Role::RadioButton, "preset", name, selected)
}
