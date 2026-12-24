//! Groups of a form that fold, and the heading of the ones that do not.
//!
//! A heading is its words in the form's own ink, a chevron before them and, when it has one, a
//! count or a method after them. Space sets a group apart: there is no line across the card.
use crate::metrics::{dimension, row_height};
use crate::settings_search as search;
use crate::{paint_text, type_face};
use egui::{Align2, AsIdSalt, FontId, Id, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

/// The heading of a group that is always open.
pub fn section_heading(ui: &mut Ui, title: &str) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_16), Sense::hover());
    paint_text(ui, rect, tr_label(title), type_face::semibold(t.font_label), t.form_dim, false);
    publish_rect(&format!("dialog:heading:{title}"), rect);
}

/// A group that folds and remembers it, in the card it is drawn in.
pub fn section<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    Fold { title, default_open, badge: None, dense: false }.show(ui, id, add)
}

/// [`section`] with the method it uses beside its title.
pub fn section_method<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, method: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    section_count(ui, id, title, default_open, Some(method), add)
}

/// [`section`] with how many things it holds beside its title.
pub fn section_count<R>(
    ui: &mut Ui,
    id: impl AsIdSalt,
    title: &str,
    default_open: bool,
    count: Option<impl std::fmt::Display>,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let badge = count.map(|count| count.to_string());
    Fold { title, default_open, badge, dense: false }.show(ui, id, add)
}

/// [`section`] for an inspector, where the room is short.
pub fn editor_section<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    Fold { title, default_open, badge: None, dense: true }.show(ui, id, add)
}

/// [`editor_section`] with the method it uses. With a `reason` it can be read but not changed,
/// and the reason shows even while it is folded.
pub fn method_section<R>(
    ui: &mut Ui,
    id: impl AsIdSalt,
    title: &str,
    method: &str,
    reason: Option<&str>,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let fold = Fold { title, default_open: false, badge: Some(method.to_owned()), dense: true };
    let inner = fold.show(ui, id, |ui| ui.add_enabled_ui(reason.is_none(), add).inner);
    if let Some(reason) = reason {
        crate::text(ui, reason, crate::Text::Note("method_section_reason"));
    }
    inner
}

/// A group that folds.
struct Fold<'a> {
    title: &'a str,
    default_open: bool,
    badge: Option<String>,
    dense: bool,
}

impl Fold<'_> {
    fn height(&self, ui: &Ui) -> f32 {
        let t = Tokens::get();
        match (self.dense, crate::settings_page_active(ui)) {
            (true, _) => t.control_height - t.space_4,
            (false, true) => t.control_height + t.space_2,
            (false, false) => row_height(),
        }
    }

    fn show<R>(self, ui: &mut Ui, id: impl AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let searching = search::querying(ui);
        if searching && search::suppress_chrome(ui) && !search::texts_hit(ui, &[self.title]) {
            // The search looks inside a folded group too, but does not keep its heading for that.
            return Some(add(ui));
        }
        ui.add_space(Tokens::get().space_2);
        let id = ui.make_persistent_id(id);
        let kept = ui.data_mut(|data| data.get_persisted::<bool>(id)).unwrap_or(self.default_open);
        let mut open = kept || searching;
        let name = tr_label(self.title);
        let heading = heading(ui, self.height(ui), name, self.badge.as_deref(), open);
        search::follow(ui, self.title, heading.response.rect);
        describe(ui, &heading.response, open, name);
        let handle = format!("dialog:section:{}", self.title);
        publish_handle(&handle, heading.response.rect.center());
        publish_rect(&handle, heading.response.rect);
        if let Some(badge) = heading.badge {
            publish_rect(&format!("{handle}:count"), badge);
        }
        if !searching {
            // While a search holds it open, what it was stays as it was.
            open ^= heading.response.clicked();
            ui.data_mut(|data| data.insert_persisted(id, open));
        }
        let body = |ui: &mut Ui| {
            if self.dense {
                ui.spacing_mut().item_spacing.y = Tokens::get().space_6;
            }
            add(ui)
        };
        open.then(|| ui.push_id(id, body).inner)
    }
}

/// What matched a search of the Preferences beyond its pages. It starts folded, and folds again
/// when the words change, so that a short one does not lay out hundreds of rows.
pub fn search_fold<R>(ui: &mut Ui, title: &str, count: usize, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let id = Id::unique(("prefs_search_fold", title));
    let words = search::query(ui);
    // The words it was opened for, while it is open.
    let mut open = ui.data(|data| data.get_temp::<String>(id)).is_some_and(|opened_for| opened_for == words);
    search::reveal(ui);
    ui.add_space(Tokens::get().space_2);
    let heading = heading(ui, row_height(), title, Some(&count.to_string()), open);
    describe(ui, &heading.response, open, &format!("{title} ({count})"));
    publish_rect("prefs:search:shortcuts", heading.response.rect);
    publish_handle("prefs:search:shortcuts", heading.response.rect.center());
    open ^= heading.response.clicked();
    ui.data_mut(|data| {
        if open {
            data.insert_temp(id, words);
        } else {
            data.remove::<String>(id);
        }
    });
    open.then(|| {
        search::push_force(ui);
        let inner = add(ui);
        search::pop_force(ui);
        inner
    })
}

struct Heading {
    response: Response,
    badge: Option<Rect>,
}

/// Draws the heading of a group that folds: chevron, title and badge, from the left.
fn heading(ui: &mut Ui, height: f32, title: &str, badge: Option<&str>, open: bool) -> Heading {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), t.control_radius, t.hover);
    }
    let icon = t.form_section_icon_size;
    crate::disclosure(ui.painter(), pos2(rect.left() + icon / 2.0, rect.center().y), open, t.form_dim);
    let badge = badge.map(|words| ui.painter().layout_no_wrap(words.to_owned(), FontId::proportional(t.font_small), t.form_dim));
    let badge_width = badge.as_ref().map_or(0.0, |words| words.size().x.ceil() + t.space_12);
    let font = type_face::semibold(t.font_label);
    let left = (rect.left() + icon + t.form_gap_y).min(rect.right());
    let kept = if badge.is_some() { badge_width + t.space_8 } else { 0.0 };
    let wanted = ui.painter().layout_no_wrap(title.to_owned(), font.clone(), t.form_ink).size().x.ceil();
    let right = left + wanted.min(dimension(rect.right() - left - kept));
    paint_text(ui, Rect::from_x_y_ranges(left..=right, rect.y_range()), title, font, t.form_ink, false);
    let badge = badge.map(|words| {
        let from = (right + t.space_8).min(rect.right());
        let size = vec2(badge_width.min(rect.right() - from), t.space_16 + t.space_2);
        let place = Align2::LEFT_CENTER.anchor_size(pos2(from, rect.center().y), size);
        ui.painter().rect_filled(place, size.y / 2.0, t.control_fill);
        let at = Align2::CENTER_CENTER.anchor_size(place.center(), words.size()).min;
        ui.painter().with_clip_rect(ui.clip_rect().intersect(place)).galley(at, words, t.form_dim);
        place
    });
    Heading { response, badge }
}

/// Tells assistive tools that the heading folds, and how it is.
fn describe(ui: &Ui, response: &Response, open: bool, name: &str) {
    response.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, ui.is_enabled(), open, name));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
}
