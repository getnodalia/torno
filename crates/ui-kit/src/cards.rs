//! Settings drawn as cards: a picture to choose, a picture to switch on, a set of settings or a
//! plug-in.
//!
//! A card is a fill with no edge. The one that is chosen takes the accent's soft fill, writes
//! its name in the accent and carries a tick, so that no state is told by colour alone.
use crate::checks::{box_at, paint_box, paint_check_glyph};
use crate::preferences::centred_text;
use crate::settings_search as search;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, dimension};
use egui::{
    Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

mod choices;
mod plugin;
mod preset;

pub use choices::{PictureChoice, PictureChoiceSize, settings_picture_choices, settings_picture_choices_sized};
pub use plugin::{PluginCardContent, PluginCardLabels, settings_plugin_card_with_actions};
pub use preset::preset_card;

/// How much of a card that cannot be used is left to see.
const FADED: f32 = 0.5;

/// A card with a picture.
pub struct Card<'a> {
    pub label: &'a str,
    /// A few words under the name, as "default" or "built in".
    pub sub: Option<&'a str>,
    /// Whether it is the one chosen or, as a tile, whether it is on.
    pub selected: bool,
    pub enabled: bool,
    /// The width of the picture over its height.
    pub aspect: f32,
    pub figure: &'a dyn Fn(&Painter, Rect),
}

/// What a card looks like in the state it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Skin {
    pub fill: Color32,
    pub ink: Color32,
    pub strong: bool,
    pub ring: bool,
}

impl Skin {
    pub fn new(selected: bool, enabled: bool, hovered: bool, focused: bool) -> Self {
        let t = Tokens::get();
        let (fill, ink) = match (selected, enabled && hovered) {
            (true, _) => (t.selected_bg, t.selected_ink),
            (false, true) => (t.hover, t.form_ink),
            (false, false) => (t.control_fill, t.form_ink),
        };
        Self { fill, ink, strong: selected, ring: enabled && focused }
    }

    fn of(response: &Response, selected: bool, enabled: bool) -> Self {
        Self::new(selected, enabled, response.hovered(), response.has_focus())
    }

    fn font(&self, size: f32) -> FontId {
        if self.strong { semibold(size) } else { FontId::proportional(size) }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect) {
        let t = Tokens::get();
        painter.rect_filled(rect, t.radius_lg, self.fill);
        if self.ring {
            painter.rect_stroke(rect, t.radius_lg, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
        }
    }
}

/// The disc with a tick of the card that is chosen.
fn tick(painter: &Painter, center: Pos2) {
    let t = Tokens::get();
    painter.circle_filled(center, t.space_8, t.form_primary_fill);
    paint_check_glyph(painter, Rect::from_center_size(center, Vec2::splat(t.space_14)), false, t.on_accent);
}

/// Takes the room of a card. In a search that has no words of it, there is no card.
struct Place {
    /// Where to draw: faded when only this card is out of use.
    face: Ui,
    rect: Rect,
    response: Response,
    enabled: bool,
}

fn place(ui: &mut Ui, words: &[&str], size: Vec2, enabled: bool) -> Result<Place, Response> {
    search::note_unlabelled(ui, words);
    if search::querying(ui) && !search::visible(ui, words) {
        return Err(search::hidden_response(ui));
    }
    let usable = enabled && ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, if usable { Sense::click() } else { Sense::hover() });
    if let (true, Some(name)) = (crate::form::label(ui).is_empty(), words.first()) {
        // In a row the search finds the row; a card on its own is a setting of its own.
        search::remember(ui, name, rect);
        search::follow(ui, name, rect);
    }
    let mut face = ui.new_child(UiBuilder::new().max_rect(rect));
    if ui.is_enabled() && !enabled {
        face.multiply_opacity(FADED);
    }
    Ok(Place { face, rect, response, enabled: usable })
}

impl Place {
    /// Names the card to assistive tools and to the tests.
    fn finish(self, role: Role, key: &str, name: &str, selected: bool) -> Response {
        self.response.widget_info(|| WidgetInfo::selected(role, self.enabled, selected, name));
        publish_target(&format!("prefs:{key}:{name}"), self.rect);
        if self.enabled { self.response.on_hover_cursor(CursorIcon::PointingHand) } else { self.response }
    }
}

/// How wide each of `columns` cards is with `gap` between them.
pub fn card_width(available: f32, columns: usize, gap: f32) -> f32 {
    let count = columns.max(1) as f32;
    let gaps = gap.max(0.0) * (count - 1.0);
    ((dimension(available) - gaps) / count).max(0.0)
}

/// The parts of a picture card, from the top.
struct Parts {
    picture: f32,
    sub: f32,
}

impl Parts {
    fn new(width: f32, aspect: f32, sub: bool) -> Self {
        let t = Tokens::get();
        let aspect = if aspect.is_finite() { aspect.max(0.01) } else { 1.0 };
        let picture = dimension((width - 2.0 * t.space_4).max(0.0) / aspect);
        Self { picture, sub: if sub { t.space_14 } else { 0.0 } }
    }

    fn height(&self) -> f32 {
        let t = Tokens::get();
        t.space_4 + self.picture + t.space_6 + t.space_16 + self.sub + t.space_4
    }
}

/// How tall a picture card of this width is, with words under its name or without.
pub(super) fn card_height(width: f32, aspect: f32, sub: bool) -> f32 {
    Parts::new(dimension(width), aspect, sub).height()
}

/// What a card carries in its corner.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mark {
    /// A tick, when it is the one chosen.
    Tick,
    /// A check box.
    Box,
    /// Nothing: the caller draws there.
    Free,
}

/// A picture to choose among others.
pub fn picture_card(ui: &mut Ui, card: &Card, width: f32) -> Response {
    pictured(ui, card, width, Mark::Tick)
}

/// A picture to switch on and off, with a check box in its corner. The caller flips the state.
pub fn toggle_tile(ui: &mut Ui, card: &Card, width: f32) -> Response {
    pictured(ui, card, width, Mark::Box)
}

pub(super) fn pictured(ui: &mut Ui, card: &Card, width: f32, mark: Mark) -> Response {
    let t = Tokens::get();
    let width = dimension(width);
    let parts = Parts::new(width, card.aspect, card.sub.is_some());
    let at = match place(ui, &[card.label, card.sub.unwrap_or("")], vec2(width, parts.height()), card.enabled) {
        Ok(at) => at,
        Err(hidden) => return hidden,
    };
    let (rect, painter) = (at.rect, at.face.painter());
    let skin = Skin::of(&at.response, card.selected, at.enabled);
    skin.paint(painter, rect);

    let inside = rect.shrink2(vec2(t.space_4.min(width / 2.0), 0.0));
    let picture = Rect::from_min_size(pos2(inside.left(), rect.top() + t.space_4), vec2(inside.width(), parts.picture));
    if picture.is_positive() {
        (card.figure)(&painter.with_clip_rect(picture.intersect(painter.clip_rect())), picture);
    }
    let name = Rect::from_min_size(pos2(inside.left(), picture.bottom() + t.space_6), vec2(inside.width(), t.space_16));
    centred_text(painter, name, card.label, skin.font(t.font_label), skin.ink);
    if let Some(sub) = card.sub {
        let below = Rect::from_min_size(name.left_bottom(), vec2(inside.width(), parts.sub));
        centred_text(painter, below, sub, FontId::proportional(t.font_small), t.form_dim);
    }
    let corner = pos2(rect.right() - t.space_14, rect.top() + t.space_14);
    match mark {
        Mark::Box => paint_box(&at.face, box_at(ui, corner), &at.response, card.selected, false),
        Mark::Tick if card.selected => tick(painter, corner),
        Mark::Tick | Mark::Free => {}
    }
    let role = if mark == Mark::Box { Role::CheckBox } else { Role::RadioButton };
    at.finish(role, "card", card.label, card.selected).backing_on_hover_text(card.label)
}

/// A card as a row of the page, for things kept under a name.
pub fn settings_row_card<R>(ui: &mut Ui, selected: bool, height: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    Skin::new(selected, ui.is_enabled(), false, false).paint(ui.painter(), rect);
    let inside = rect.shrink2(vec2(t.space_12.min(rect.width() / 2.0), 0.0));
    let mut row = ui.new_child(UiBuilder::new().max_rect(inside).layout(egui::Layout::left_to_right(egui::Align::Center)));
    row.shrink_clip_rect(inside);
    egui::InnerResponse { inner: add(&mut row), response }
}
