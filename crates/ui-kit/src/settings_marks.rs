//! The small marks of a page of settings: states, chips, keys and the button of the profile.
//!
//! None has an outline. A mark is a fill, and its words say what its colour says.
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, ContentWidth, dimension, icons};
use egui::{Color32, CursorIcon, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

/// What a state means.
#[derive(Clone, Copy)]
pub enum SettingsBadgeTone {
    Neutral,
    Accent,
    Warning,
    Success,
}

impl SettingsBadgeTone {
    /// Its ink and its fill.
    fn colors(self) -> (Color32, Color32) {
        let t = Tokens::get();
        match self {
            Self::Neutral => (t.form_dim, t.dialog_footer),
            Self::Accent => (t.selected_ink, t.selected_bg),
            Self::Warning => (t.pref_note, t.pref_note_fill),
            Self::Success => (t.pref_ok, t.pref_ok_fill),
        }
    }
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x
}

fn named(ui: &Ui, response: &Response, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), name));
}

/// A state in a word or two.
pub fn settings_state_badge(ui: &mut Ui, label: &str, tone: SettingsBadgeTone) -> Response {
    let t = Tokens::get();
    let (ink, fill) = tone.colors();
    let font = semibold(t.font_small);
    let whole = (text_width(ui, label, &font) + 2.0 * t.space_8).ceil();
    let room = if crate::settings_page_active(ui) { dimension(ui.max_rect().width()) } else { whole };
    let (rect, response) = ui.allocate_exact_size(vec2(whole.min(room), t.space_16 + t.space_2), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_xl, fill);
    paint_text(ui, rect.shrink2(vec2(t.space_8.min(rect.width() / 2.0), 0.0)), label, font, ink, false);
    named(ui, &response, label);
    // The tooltip is for the words that were cut.
    if whole > room { response.backing_on_hover_text(label) } else { response }
}

/// A dot that says that something was changed. `label` tells what, to the pointer and to
/// assistive tools.
pub fn settings_change_dot(ui: &mut Ui, label: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.space_8), Sense::hover());
    ui.painter().circle_filled(rect.center(), t.space_3, t.pref_note);
    named(ui, &response, label);
    response.backing_on_hover_text(label)
}

/// The button of the profile in use, at the foot of the list of pages: what it is over its name.
pub fn settings_profile_button(ui: &mut Ui, label: &str, name: &str, edited: bool, changed_hint: &str) -> Response {
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), 2.0 * t.space_24);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    let fill = if response.hovered() { t.hover } else { t.control_fill };
    ui.painter().rect_filled(rect, t.radius_lg, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.radius_lg, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
    }

    let inside = rect.shrink2(vec2(t.space_12.min(rect.width() / 2.0), 0.0));
    let square = |x: f32, side: f32| Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(side));
    let icon = square(inside.left() + t.space_8, t.space_16);
    icons::paint_ink(ui.painter(), icon, "settings_profile", t.form_dim);
    let chevron = square(inside.right() - t.space_14 / 2.0, t.space_14);
    crate::dropdown_indicator(ui.painter(), chevron, t.form_dim);

    let dot = if edited { t.space_8 + t.space_6 } else { 0.0 };
    let left = (icon.right() + t.space_8).min(chevron.left());
    let right = (chevron.left() - t.space_6 - dot).max(left);
    let line = |from: f32, to: f32| Rect::from_min_max(pos2(left, rect.center().y + from), pos2(right, rect.center().y + to));
    let (over, under) = (line(-t.space_16, 0.0), line(0.0, t.space_16));
    paint_text(ui, over, label, FontId::proportional(t.font_small), t.form_dim, false);
    paint_text(ui, under, name, semibold(t.font_label), t.form_ink, false);
    for (part, area) in [("icon", icon), ("label", over), ("name", under), ("chevron", chevron), ("sidebar_card", rect)] {
        publish_rect(&format!("prefs:profile:{part}"), area);
    }
    if edited {
        let place = Rect::from_center_size(pos2(right + dot - t.space_4, under.center().y), Vec2::splat(t.space_8));
        let mark = settings_change_dot(&mut ui.new_child(UiBuilder::new().max_rect(place)), changed_hint);
        publish_target("prefs:profile:edited", mark.rect);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(label)
}

/// How to draw a [`settings_chip`].
#[derive(Default)]
pub struct SettingsChip<'a> {
    /// Tells it from the others of a list when it can be removed.
    pub key: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub accent: bool,
    pub monospace: bool,
    /// The name of the button that removes it. That button is then what is returned.
    pub remove: Option<&'a str>,
    pub compact: bool,
}

/// A short fact in a pill.
pub fn settings_chip(ui: &mut Ui, label: &str, chip: SettingsChip<'_>) -> Response {
    search::note_unlabelled(ui, &[label]);
    if search::querying(ui) && !search::visible(ui, &[label]) {
        return search::hidden_response(ui);
    }
    let t = Tokens::get();
    let (ink, fill) = if chip.accent { (t.selected_ink, t.selected_bg) } else { (t.form_dim, t.control_fill) };
    let font = match (chip.accent, chip.monospace) {
        (true, _) => semibold(t.font_caption),
        (false, true) => FontId::monospace(t.font_caption),
        (false, false) => FontId::proportional(t.font_caption),
    };
    let lead = t.space_8 + if chip.icon.is_some() { t.space_12 + t.space_4 } else { 0.0 };
    let trail = if chip.remove.is_some() { t.space_24 } else { t.space_8 };
    let height = t.space_24 - if chip.compact { t.space_2 } else { 0.0 };
    let whole = (lead + text_width(ui, label, &font) + trail).ceil();
    let (rect, response) = ui.allocate_exact_size(vec2(whole.min(dimension(ui.max_rect().width())), height), Sense::hover());
    if crate::form::label(ui).is_empty() {
        search::remember(ui, label, rect);
        search::follow(ui, label, rect);
    }
    ui.painter().rect_filled(rect, t.radius_xl, fill);
    if let Some(icon) = chip.icon {
        let place = Rect::from_center_size(pos2(rect.left() + t.space_8 + t.space_6, rect.center().y), Vec2::splat(t.space_12));
        if icon == "lock" {
            icons::glyphs::badge(ui.painter(), place, icon, ink);
        } else {
            icons::paint_ink(ui.painter(), place, icon, ink);
        }
    }
    let left = (rect.left() + lead).min(rect.right());
    let words = Rect::from_x_y_ranges(left..=(rect.right() - trail).max(left), rect.y_range());
    paint_text(ui, words, label, font, ink, false);
    named(ui, &response, label);
    let Some(remove) = chip.remove else {
        return response.backing_on_hover_text(label);
    };
    let place = rect.with_min_x((rect.right() - t.space_24).max(rect.left()));
    let button = match chip.key {
        Some(key) => crate::quiet_icon_button_at(&mut ui.new_child(UiBuilder::new().id_salt(key).max_rect(place)), place, "close", remove),
        None => crate::quiet_icon_button_at(ui, place, "close", remove),
    };
    button.backing_on_hover_text(label)
}

/// The keys of a shortcut laid in lines no wider than `limit`, from the origin.
struct Keys<'a> {
    caps: Vec<(&'a str, Rect)>,
    height: f32,
}

impl<'a> Keys<'a> {
    fn width(ui: &Ui, key: &str) -> f32 {
        let t = Tokens::get();
        text_width(ui, key, &FontId::proportional(t.font_small)).ceil() + 2.0 * t.space_6
    }

    /// How wide they are in one line.
    fn line(ui: &Ui, keys: &[&str]) -> f32 {
        let gap = Tokens::get().space_4;
        keys.iter().map(|key| Self::width(ui, key) + gap).sum()
    }

    fn new(ui: &Ui, keys: &[&'a str], limit: f32) -> Self {
        let t = Tokens::get();
        let side = t.control_height - t.space_8;
        let mut at = pos2(0.0, t.space_4);
        let mut caps = Vec::with_capacity(keys.len());
        for key in keys {
            let width = Self::width(ui, key).min(limit);
            if at.x > 0.0 && at.x + width > limit {
                at = pos2(0.0, at.y + side + t.space_4);
            }
            caps.push((*key, Rect::from_min_size(at, vec2(width, side))));
            at.x += width + t.space_4;
        }
        Self { caps, height: at.y + side + t.space_4 }
    }

    fn paint(&self, ui: &Ui, origin: Vec2) {
        let t = Tokens::get();
        for (key, cap) in &self.caps {
            let cap = cap.translate(origin);
            ui.painter().rect_filled(cap, t.radius_sm, t.control_fill);
            let words = cap.shrink2(vec2(t.space_6.min(cap.width() / 2.0), 0.0));
            paint_text(ui, words, key, FontId::proportional(t.font_small), t.form_ink, false);
        }
    }
}

/// What each group of keys or buttons does, in lines.
pub fn settings_bindings(ui: &mut Ui, bindings: &[(&[&str], &str)]) {
    let t = Tokens::get();
    let column = bindings.iter().map(|(keys, _)| Keys::line(ui, keys)).fold(8.0 * t.space_24, f32::max);
    for (keys, action) in bindings {
        let spoken = keys.join(" + ");
        if search::querying(ui) && !search::shows_all(ui) {
            if !search::texts_hit(ui, &[action, &keys.join(" ")]) {
                continue;
            }
            search::reveal(ui);
        }
        let width = dimension(ui.available_width());
        let left = column + t.space_10;
        // The action goes under the keys where it does not fit beside them.
        let beside = left + ContentWidth::label(ui, action) <= width;
        let left = if beside { left } else { 0.0 };
        let caps = Keys::new(ui, keys, if beside { column } else { width });
        let words = ui.painter().layout((*action).to_owned(), FontId::proportional(t.font_label), t.form_ink, (width - left).max(0.0));
        let height = if beside { caps.height.max(words.size().y + t.space_4) } else { caps.height + words.size().y + t.space_4 };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height.max(t.control_height)), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), format!("{spoken}: {action}")));
        caps.paint(ui, rect.min.to_vec2());
        let top = if beside { rect.center().y - words.size().y / 2.0 } else { rect.top() + caps.height };
        ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley(pos2(rect.left() + left, top), words, t.form_ink);
    }
}

/// How a number looks with the precision chosen beside it.
pub fn settings_precision_sample(ui: &mut Ui, text: &str) {
    let t = Tokens::get();
    let sample = ui.painter().layout_no_wrap(text.to_owned(), FontId::monospace(t.font_body), t.form_dim);
    let (rect, response) = ui.allocate_exact_size(sample.size(), Sense::hover());
    named(ui, &response, text);
    ui.painter().galley(rect.min, sample, t.form_dim);
}
