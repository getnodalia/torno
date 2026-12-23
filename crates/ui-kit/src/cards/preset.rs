//! A set of settings to take at once.
use super::{Skin, place, tick};
use crate::dimension;
use crate::text::paint_text;
use crate::type_face::semibold;
use egui::{Color32, FontId, Painter, Rect, Response, Role, Ui, Vec2, pos2, vec2};
use torno_theme::Tokens;

/// A card with an icon, a name and a few words. `icon` is given the ink to draw in.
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
    let at = match place(ui, &[name, word], vec2(dimension(width), tile + 2.0 * t.space_14), enabled) {
        Ok(at) => at,
        Err(hidden) => return hidden,
    };
    let rect = at.rect;
    let skin = Skin::of(&at.response, selected, at.enabled);
    skin.paint(at.face.painter(), rect);

    let ground = Rect::from_center_size(pos2(rect.left() + t.space_14 + tile / 2.0, rect.center().y), Vec2::splat(tile));
    let (fill, ink) = if selected { (t.form_primary_fill, t.on_accent) } else { (t.pref_well, t.form_dim) };
    at.face.painter().rect_filled(ground, t.radius_lg, fill);
    icon(at.face.painter(), ground.shrink(t.space_8), ink);

    let left = ground.right() + t.space_12;
    let right = (rect.right() - t.space_14 - t.space_24).max(left);
    let line = |top: f32| Rect::from_min_max(pos2(left, top), pos2(right, top + t.space_16));
    paint_text(&at.face, line(rect.center().y - t.space_16), name, semibold(t.font_subtitle), skin.ink, false);
    paint_text(&at.face, line(rect.center().y), word, FontId::proportional(t.font_small), t.form_dim, false);
    if selected {
        tick(at.face.painter(), pos2(rect.right() - t.space_14 - t.space_8, rect.center().y));
    }
    at.finish(Role::RadioButton, "preset", name, selected)
}
