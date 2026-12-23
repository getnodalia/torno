//! A setting with a few values side by side: the one in use stands on a fill of its own.
use crate::form::label;
use crate::metrics::row_height;
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, dimension, fits_steadily};
use egui::{Color32, FontId, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_target, publish_target_as};
use torno_ui_text::tr_label;

/// Draws the symbol of a value: where, which one and in what ink.
pub type SegmentGlyph<'a> = &'a dyn Fn(&Painter, Rect, usize, Color32);

/// What a row of values may ask for. The lists go value by value and may be short.
#[derive(Default)]
pub struct Segments<'a> {
    /// The value that takes the keyboard, when a form opens a setting to edit it.
    pub focus: Option<usize>,
    /// Which can be used. All can, if it is not said.
    pub enabled: &'a [bool],
    /// Why one cannot be used. It stays in view and says so.
    pub disabled_reasons: &'a [Option<&'a str>],
    /// Names for the tests, in place of the translated words.
    pub targets: &'a [&'a str],
    /// An icon before the words.
    pub icons: &'a [&'a str],
    /// Which are on, when it is not just the one chosen.
    pub states: &'a [bool],
    /// Symbols in place of the words, which are still their names and their help.
    pub glyphs: Option<SegmentGlyph<'a>>,
    /// Uses the accent of the workspace.
    pub workspace_accent: bool,
    /// A bit lower than a field.
    pub dense: bool,
    /// Lower still, with small words.
    pub small: bool,
    /// Always in a row: cuts the words rather than turn into a list.
    pub compact: bool,
    /// As wide as the words, not as the room.
    pub intrinsic: bool,
    /// Shares the room by the length of the words, not evenly.
    pub proportional: bool,
}

impl Segments<'_> {
    fn reason(&self, index: usize) -> Option<&str> {
        self.disabled_reasons.get(index).copied().flatten()
    }

    fn usable(&self, index: usize) -> bool {
        self.enabled.get(index).copied().unwrap_or(true) && self.reason(index).is_none()
    }

    /// Whether it may turn into a list where the words do not fit.
    fn folds(&self) -> bool {
        self.enabled.is_empty() && self.disabled_reasons.is_empty() && !self.proportional && !self.compact
    }

    fn height(&self, catalog: bool) -> f32 {
        let t = Tokens::get();
        match (catalog, self.small, self.dense) {
            (true, ..) => t.space_16,
            (_, true, _) => t.control_height - t.space_4,
            (_, _, true) => t.control_height - t.space_2,
            _ => row_height(),
        }
    }
}

/// Paints one value, on or under the pointer, and returns the ink for what goes on it.
fn pill(ui: &Ui, response: &Response, on: bool, accent: Option<TabAccent>) -> Color32 {
    let t = Tokens::get();
    let rect = response.rect.shrink(if response.rect.height() < t.space_24 { 1.0 } else { t.space_2 });
    let (fill, ink) = match (on, accent) {
        (true, Some(accent)) => (accent.soft, accent.ink),
        (true, None) => (t.selected_bg, t.selected_ink),
        (false, _) if response.hovered() => (t.hover, t.form_ink),
        (false, _) => (Color32::TRANSPARENT, t.form_ink),
    };
    let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    if fill != Color32::TRANSPARENT || ring != Stroke::NONE {
        ui.painter().rect(rect, t.radius_sm, fill, ring, StrokeKind::Inside);
    }
    if let Some(bevel) = t.borders.bevel {
        bevel.paint(ui.painter(), rect, t.radius_sm, on || response.is_pointer_button_down_on(), response.enabled());
    }
    if response.enabled() { ink } else { t.form_dim }
}

/// Gives the whole row to the tests and to the guides that point at it.
fn publish_row(ui: &Ui, rect: Rect) {
    let name = label(ui);
    publish_target_as(&format!("dialog:{name}"), &format!("dialog:segments:{name}"), rect);
}

/// A row of values. Returns whether one was clicked. Where the words do not fit it is a list.
pub fn segmented(ui: &mut Ui, selected: &mut usize, options: &[&str], config: Segments<'_>) -> bool {
    search::note_unlabelled(ui, options);
    if search::suppress_chrome(ui) && !search::texts_hit(ui, options) {
        return false;
    }
    if search::querying(ui) && !search::shows_all(ui) {
        search::reveal(ui);
    }
    let t = Tokens::get();
    let catalog = crate::catalog::in_catalog(ui);
    let size = if config.small || catalog { t.font_small } else { t.font_label };
    let count = options.len().max(1) as f32;
    let room = dimension(ui.available_width());
    let icon = |index: usize| if config.icons.get(index).is_some() { t.space_14 + t.space_6 } else { 0.0 };
    // Measured in the weight of the one that is on, so that choosing another moves nothing.
    let words: Vec<f32> =
        options.iter().map(|option| ui.painter().layout_no_wrap(tr_label(option).to_owned(), semibold(size), t.form_ink).size().x).collect();
    let own: Vec<f32> = words
        .iter()
        .enumerate()
        .map(|(index, width)| width.ceil() + t.space_16 + if icon(index) > 0.0 { icon(index) + t.space_4 } else { 0.0 })
        .collect();
    let total: f32 = own.iter().sum();
    // The whole row is judged, since that is what a scroll bar makes narrower.
    let widest = words.iter().copied().fold(0.0, f32::max);
    let need = if config.intrinsic { total } else { (widest + t.space_16) * count };
    if config.folds() && !fits_steadily(ui, label(ui), need, room) {
        let before = *selected;
        crate::fields::dropdown(ui, &format!("segments_fallback_{}", label(ui)), selected, options);
        return *selected != before;
    }

    let width = if config.intrinsic { total.min(room) } else { room };
    let (ground, _) = ui.allocate_exact_size(vec2(width, config.height(catalog)), Sense::hover());
    ui.painter().rect_filled(ground, t.control_radius, t.control_fill);
    let accent = config.workspace_accent.then(|| TabAccent::current(ui.ctx()));
    let by_words = (config.intrinsic || config.proportional) && total > 0.0;
    let mut clicked = false;
    let mut left = ground.left();
    for (index, (option, own)) in options.iter().zip(&own).enumerate() {
        let share = if by_words { own / total } else { 1.0 / count };
        let rect = Rect::from_min_size(pos2(left, ground.top()), vec2(share * ground.width(), ground.height()));
        left = rect.right();
        let id = ui.make_persistent_id(("segment", index));
        // Each in a child of its own: it can be out of use, and it does not move the cursor on.
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        if !config.usable(index) {
            child.disable();
        }
        let response = child.interact(rect, id, Sense::click());
        if config.focus == Some(index) && child.is_enabled() && child.is_visible() && child.is_rect_visible(rect) {
            response.request_focus();
        }
        let on = config.states.get(index).copied().unwrap_or(*selected == index);
        let ink = pill(&child, &response, on, accent);
        let text = tr_label(option);
        if let Some(glyph) = config.glyphs {
            glyph(child.painter(), rect.shrink2(vec2(t.space_4, t.space_2)), index, ink);
        } else {
            let font = if on { semibold(size) } else { FontId::proportional(size) };
            let wide = child.painter().layout_no_wrap(text.to_owned(), font.clone(), ink).size().x;
            let start = rect.center().x - (icon(index) + wide) / 2.0;
            if let Some(name) = config.icons.get(index) {
                let at = Rect::from_center_size(pos2(start + t.space_14 / 2.0, rect.center().y), vec2(t.space_14, t.space_14));
                crate::icons::paint_ink(child.painter(), at, name, ink);
            }
            let start = start + icon(index);
            let place = rect.with_min_x(start).with_max_x(start + wide);
            let place = if config.compact { place.intersect(rect.shrink2(vec2(t.space_4, 0.0))) } else { place };
            paint_text(&child, place, text, font, ink, false);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, child.is_enabled(), on, text));
        publish_target(&format!("dialog:{}:{option}", label(ui)), rect);
        let seen = rect.intersect(ui.clip_rect());
        if let (Some(target), true) = (config.targets.get(index), seen.is_positive()) {
            publish_target(target, seen);
        }
        let response = match config.reason(index) {
            Some(reason) => response.backing_on_disabled_hover_text(reason),
            None => response.backing_on_hover_text(text),
        };
        if response.clicked() && child.is_enabled() {
            *selected = index;
            clicked = true;
        }
    }
    publish_row(ui, ground);
    clicked
}

/// A value told by an icon.
pub struct IconSegment {
    /// Its name for the tests and for assistive tools.
    pub key: &'static str,
    /// The colours of the icon are its own.
    pub icon: &'static str,
    pub tip: String,
}

/// A row of icons as wide as the room. `states` says which are on when several can be. Returns
/// whether one was clicked.
pub fn segmented_icons(ui: &mut Ui, selected: &mut usize, options: &[IconSegment], states: &[bool]) -> bool {
    let t = Tokens::get();
    let catalog = crate::catalog::in_catalog(ui);
    let accent = catalog.then(|| TabAccent::current(ui.ctx()));
    let height = if catalog { t.space_24 } else { row_height() };
    let (ground, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    if !catalog {
        ui.painter().rect_filled(ground, t.control_radius, t.control_fill);
    }
    let each = vec2(ground.width() / options.len().max(1) as f32, ground.height());
    let mut clicked = false;
    for (index, option) in options.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(ground.left() + index as f32 * each.x, ground.top()), each);
        let response = ui.interact(rect, ui.make_persistent_id(("icon_segment", index)), Sense::click());
        let on = states.get(index).copied().unwrap_or(*selected == index);
        let ink = pill(ui, &response, on, accent);
        if catalog {
            let at = Rect::from_center_size(rect.center(), vec2(t.space_14, t.space_14));
            crate::icons::paint_ink(ui.painter(), at, option.icon, if on { ink } else { t.form_dim });
        } else {
            // Large: the dashes and the dots of a line need the room to read apart.
            let side = (each.min_elem() - t.space_4).max(t.space_12);
            let at = Rect::from_center_size(rect.center(), vec2(side, side));
            crate::icons::paint_icon(ui.painter(), at, option.icon, f32::from(t.icon.a()) / 255.0);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, option.key));
        publish_handle(&format!("dialog:{}:{}", label(ui), option.key), rect.center());
        publish_target(option.key, rect);
        if response.backing_on_hover_text(&option.tip).clicked() {
            *selected = index;
            clicked = true;
        }
    }
    publish_row(ui, ground);
    clicked
}
