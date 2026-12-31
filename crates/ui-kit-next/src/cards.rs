// SPDX-License-Identifier: MIT OR Apache-2.0
//! Picture cards, toggle tiles, preset cards, plugin cards, and row cards for preferences.

mod choices;
mod plugin;
mod preset;

use egui::{
    Align, Color32, CursorIcon, FontId, InnerResponse, Layout, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

pub use choices::{PictureChoice, PictureChoiceSize, settings_picture_choices, settings_picture_choices_sized};
pub use plugin::{PluginCardContent, PluginCardLabels, settings_plugin_card_with_actions};
pub use preset::preset_card;

use crate::{BackingTooltipExt as _, checks, dimension, form, preferences, settings_search, type_face};

/// Opacity applied to disabled cards when the parent `Ui` is enabled.
const FADED: f32 = 0.5;

/// Descriptor for a pictured selection card or toggle tile.
pub struct Card<'a> {
    pub label: &'a str,
    pub sub: Option<&'a str>,
    pub selected: bool,
    pub enabled: bool,
    pub aspect: f32,
    pub figure: &'a dyn Fn(&Painter, Rect),
}

/// Visual fill, ink, weight, and focus-ring state shared by preference cards.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub fill: Color32,
    pub ink: Color32,
    pub strong: bool,
    pub ring: bool,
}

impl Skin {
    /// Resolves card colors and focus ring for the given interactive state.
    pub fn new(selected: bool, enabled: bool, hovered: bool, focused: bool) -> Self {
        let t = Tokens::get();
        let (fill, ink) = if selected {
            (t.selected_bg, t.selected_ink)
        } else if enabled && hovered {
            (t.hover, t.form_ink)
        } else {
            (t.control_fill, t.form_ink)
        };
        Self { fill, ink, strong: selected, ring: enabled && focused }
    }

    /// Paints the card's rounded background and optional focus ring.
    pub fn paint(&self, painter: &Painter, rect: Rect) {
        let t = Tokens::get();
        painter.rect_filled(rect, t.radius_lg, self.fill);
        if self.ring {
            painter.rect_stroke(rect, t.radius_lg, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
        }
    }

    pub(crate) fn font(&self, size: f32) -> FontId {
        if self.strong { type_face::semibold(size) } else { FontId::proportional(size) }
    }
}

/// Corner selection badge drawn on a pictured card.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Tick,
    Box,
    Free,
}

fn paint_tick(painter: &Painter, center: Pos2) {
    let t = Tokens::get();
    painter.circle_filled(center, t.space_8, t.form_primary_fill);
    checks::paint_check_glyph(painter, Rect::from_center_size(center, Vec2::splat(t.space_14)), false, t.on_accent);
}

struct PlacedCard {
    rect: Rect,
    response: Response,
    enabled: bool,
    face: Ui,
}

impl PlacedCard {
    fn finish(self, role: Role, key: &str, name: &str, selected: bool) -> Response {
        let enabled = self.enabled;
        self.response.widget_info(|| WidgetInfo::selected(role, enabled, selected, name));
        publish_target(&format!("prefs:{key}:{name}"), self.rect);
        if enabled { self.response.on_hover_cursor(CursorIcon::PointingHand) } else { self.response }
    }
}

fn place(ui: &mut Ui, words: &[&str], size: Vec2, enabled: bool) -> Result<PlacedCard, Response> {
    settings_search::note_unlabelled(ui, words);
    if settings_search::querying(ui) && !settings_search::visible(ui, words) {
        return Err(settings_search::hidden_response(ui));
    }
    let usable = enabled && ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, if usable { Sense::click() } else { Sense::hover() });
    if form::label(ui).is_empty()
        && let Some(name) = words.first()
    {
        settings_search::remember(ui, name, rect);
        settings_search::follow(ui, name, rect);
    }
    let mut face = ui.new_child(UiBuilder::new().max_rect(rect));
    if ui.is_enabled() && !enabled {
        face.multiply_opacity(FADED);
    }
    Ok(PlacedCard { rect, response, enabled: usable, face })
}

/// Computes uniform card width for `columns` cards separated by `gap` inside `available`.
pub fn card_width(available: f32, columns: usize, gap: f32) -> f32 {
    let count = columns.max(1) as f32;
    let gaps = gap.max(0.0) * (count - 1.0);
    ((dimension(available) - gaps) / count).max(0.0)
}

fn parts(width: f32, aspect: f32, sub: bool) -> (f32, f32, f32, f32) {
    let t = Tokens::get();
    let w = dimension(width);
    let safe_aspect = if aspect.is_finite() { aspect.max(0.01) } else { 1.0 };
    let picture_h = dimension((w - 2.0 * t.space_4).max(0.0) / safe_aspect);
    let sub_h = if sub { t.space_14 } else { 0.0 };
    let total_h = t.space_4 + picture_h + t.space_6 + t.space_16 + sub_h + t.space_4;
    (w, picture_h, sub_h, total_h)
}

/// Returns the total height of a pictured card with the given width, aspect ratio, and subtitle presence.
#[doc(hidden)]
pub fn card_height(width: f32, aspect: f32, sub: bool) -> f32 {
    parts(width, aspect, sub).3
}

/// Renders a pictured card with the chosen corner mark (`Tick`, `Box`, or `Free`).
#[doc(hidden)]
pub fn pictured(ui: &mut Ui, card: &Card<'_>, width: f32, mark: Mark) -> Response {
    let t = Tokens::get();
    let (w, picture_h, sub_h, total_h) = parts(width, card.aspect, card.sub.is_some());
    let at = match place(ui, &[card.label, card.sub.unwrap_or("")], vec2(w, total_h), card.enabled) {
        Ok(placed) => placed,
        Err(hidden) => return hidden,
    };

    let skin = Skin::new(card.selected, at.enabled, at.response.hovered(), at.response.has_focus());
    let rect = at.rect;
    skin.paint(at.face.painter(), rect);

    let inside = rect.shrink2(vec2(t.space_4.min(w / 2.0), 0.0));
    let picture = Rect::from_min_size(pos2(inside.left(), rect.top() + t.space_4), vec2(inside.width(), picture_h));
    if picture.is_positive() {
        let clipped = at.face.painter().with_clip_rect(picture.intersect(at.face.painter().clip_rect()));
        (card.figure)(&clipped, picture);
    }

    let name_rect = Rect::from_min_size(pos2(inside.left(), picture.bottom() + t.space_6), vec2(inside.width(), t.space_16));
    preferences::centred_text(at.face.painter(), name_rect, card.label, skin.font(t.font_label), skin.ink);

    if let Some(sub) = card.sub {
        let below = Rect::from_min_size(name_rect.left_bottom(), vec2(inside.width(), sub_h));
        preferences::centred_text(at.face.painter(), below, sub, FontId::proportional(t.font_small), t.form_dim);
    }

    let corner = pos2(rect.right() - t.space_14, rect.top() + t.space_14);
    match mark {
        Mark::Box => checks::paint_box(&at.face, checks::box_at(&at.face, corner), &at.response, card.selected, false),
        Mark::Tick if card.selected => paint_tick(at.face.painter(), corner),
        Mark::Tick | Mark::Free => {}
    }

    let role = if mark == Mark::Box { Role::CheckBox } else { Role::RadioButton };
    at.finish(role, "card", card.label, card.selected).backing_on_hover_text(card.label)
}

/// Renders a radio-selectable pictured card with a corner tick when selected.
pub fn picture_card(ui: &mut Ui, card: &Card<'_>, width: f32) -> Response {
    pictured(ui, card, width, Mark::Tick)
}

/// Renders a toggleable pictured tile with a corner checkbox.
pub fn toggle_tile(ui: &mut Ui, card: &Card<'_>, width: f32) -> Response {
    pictured(ui, card, width, Mark::Box)
}

/// Renders a full-width card row whose background follows `Skin` selection state.
pub fn settings_row_card<R>(ui: &mut Ui, selected: bool, height: f32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    Skin::new(selected, ui.is_enabled(), false, false).paint(ui.painter(), rect);
    let inside = rect.shrink2(vec2(t.space_12.min(rect.width() / 2.0), 0.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inside).layout(Layout::left_to_right(Align::Center)));
    child.shrink_clip_rect(inside);
    let inner = add(&mut child);
    InnerResponse { inner, response }
}
