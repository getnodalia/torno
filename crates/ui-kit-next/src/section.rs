// SPDX-License-Identifier: MIT OR Apache-2.0
//! Headings and folding groups.

use std::fmt::Display;

use egui::{AsIdSalt, Id, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use crate::preferences::page_card;
use crate::widget::{self, held};
use crate::{Text, disclosure, row_height, settings_block, settings_search, style, text, type_face};

/// Draws the heading of a search result group: whether it should be seen, and lets the body be
/// shown whole when the title is what matched. Returns `(draw the heading, show everything)`.
fn search_heading(ui: &mut Ui, title: &str, shown: &str) -> (bool, bool) {
    if !settings_search::querying(ui) {
        return (true, false);
    }
    settings_search::begin_section(ui, title);
    let matched = settings_search::texts_hit(ui, &[title, shown]);
    if matched || settings_search::shows_all(ui) {
        settings_search::announce_heading(ui);
        (true, matched)
    } else {
        (false, false)
    }
}

/// A heading that does not fold.
pub fn section_heading(ui: &mut Ui, title: &str) {
    let t = Tokens::get();
    let shown = torno_ui_text::tr_label(title);
    if settings_search::querying(ui) {
        let matched = settings_search::texts_hit(ui, &[title, shown]);
        settings_search::set_heading_open(ui, matched);
        if matched {
            settings_search::announce_heading(ui);
        } else if !settings_search::shows_all(ui) {
            return;
        }
    }
    let width = widget::available(ui);
    if ui.min_rect().height() > 0.0 {
        ui.add_space(t.space_6);
    }
    let galley = widget::line(ui, shown, type_face::semibold(t.font_caption), t.form_dim, width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y + t.space_4), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, enabled, shown));
    if ui.is_rect_visible(rect) {
        let rule = rect.left() + galley.size().x + t.space_8;
        widget::paint_left(ui.painter(), rect, galley, t.form_dim);
        if rule < rect.right() {
            t.secondary_hline(ui.painter(), egui::Rangef::new(rule, rect.right()), rect.center().y, t.border);
        }
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:heading:{title}"), rect);
    }
    settings_search::remember(ui, title, rect);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Height {
    Usual,
    Dense,
}

fn heading_height(ui: &Ui, height: Height) -> f32 {
    let t = Tokens::get();
    if height == Height::Dense {
        t.control_height - t.space_4
    } else if settings_block::settings_page_active(ui) {
        t.control_height + t.space_2
    } else {
        row_height()
    }
}

/// The heading row of a folding group. Returns its rect and whether it was asked to toggle.
fn heading(ui: &mut Ui, key: Id, title: &str, badge: Option<&str>, open: bool, height: Height) -> (Rect, bool) {
    let t = Tokens::get();
    let shown = torno_ui_text::tr_label(title);
    let width = widget::available(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, heading_height(ui, height)), Sense::hover());
    let response = widget::hand(ui.interact(rect, key.with("heading"), Sense::click()));
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, shown));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
    let mut badge_rect = None;
    let on_page = height == Height::Usual && settings_block::settings_page_active(ui);
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        if response.hovered() || response.has_focus() || held(ui, &response) {
            ui.painter().rect_filled(rect, radius, style::surface(&t));
        }
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        // On a settings page the title stands over its card, so the chevron goes to the far end.
        let half = t.form_section_icon_size / 2.0;
        let chevron = if on_page { rect.right() - half - t.space_4 } else { rect.left() + half };
        disclosure(ui.painter(), pos2(chevron, rect.center().y), open, t.form_dim);
        let start = if on_page { rect.left() + t.space_2 } else { rect.left() + t.form_section_icon_size + style::ICON_GAP };
        let font = type_face::semibold(if height == Height::Dense { t.font_body } else { t.font_label });
        let badge_galley = badge.map(|text| widget::line(ui, text, type_face::medium(t.font_badge), t.form_dim, rect.width() / 2.0));
        let badge_width = badge_galley.as_ref().map_or(0.0, |g| g.size().x + 2.0 * t.space_4);
        let room = (rect.right() - t.space_4 - start - if badge_width > 0.0 { badge_width + t.space_8 } else { 0.0 }).max(0.0);
        let title_galley = widget::line(ui, shown, font, t.form_ink, room);
        let title_width = title_galley.size().x;
        widget::paint_left(ui.painter(), Rect::from_min_max(pos2(start, rect.top()), rect.max), title_galley, t.form_ink);
        if let Some(galley) = badge_galley {
            let size = vec2(badge_width, galley.size().y + t.space_2);
            let left = (start + title_width + t.space_8).min(rect.right() - badge_width).max(rect.left());
            let pill = Rect::from_min_size(pos2(left, rect.center().y - size.y / 2.0), size).intersect(rect);
            ui.painter().rect_filled(pill, style::pill(pill.height()), t.control_fill);
            widget::paint_centred(ui.painter(), pill, galley, t.form_dim);
            badge_rect = Some(pill);
        }
    }
    if ui.is_visible() {
        publish_target(&format!("dialog:section:{title}"), rect);
        if let Some(pill) = badge_rect {
            publish_rect(&format!("dialog:section:{title}:count"), pill);
        }
    }
    (rect, response.clicked())
}

struct Group<'a> {
    title: &'a str,
    default_open: bool,
    badge: Option<&'a str>,
    height: Height,
    /// Why the group cannot be used.
    reason: Option<&'a str>,
}

fn group<R>(ui: &mut Ui, id: impl AsIdSalt, group: &Group<'_>, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let key = ui.make_persistent_id(id);
    let querying = settings_search::querying(ui);
    let shown = torno_ui_text::tr_label(group.title);
    let (draw, whole) = search_heading(ui, group.title, shown);
    let mut open = ui.data_mut(|d| d.get_persisted::<bool>(key)).unwrap_or(group.default_open);
    if draw {
        ui.add_space(t.space_2);
        let (rect, toggled) = heading(ui, key, group.title, group.badge, open || querying, group.height);
        if toggled && !querying {
            open = !open;
            ui.data_mut(|d| d.insert_persisted(key, open));
            ui.ctx().request_repaint();
        }
        settings_search::remember(ui, group.title, rect);
    }
    if let Some(reason) = group.reason {
        crate::note::text(ui, reason, Text::Note("method_section_reason"));
    }
    if !(open || querying) {
        return None;
    }
    if whole {
        settings_search::push_force(ui);
    }
    let out = ui
        .push_id(key, |ui| {
            if group.height == Height::Dense {
                ui.spacing_mut().item_spacing.y = t.space_4;
            }
            if group.reason.is_some() {
                ui.disable();
            }
            let on_page = group.height == Height::Usual && !querying && settings_block::settings_page_active(ui) && !page_card::inside(ui);
            if on_page { page_card::card(ui, add) } else { add(ui) }
        })
        .inner;
    if whole {
        settings_search::pop_force(ui);
    }
    Some(out)
}

/// A folding group. Returns the body's value while it is open.
pub fn section<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    group(ui, id, &Group { title, default_open, badge: None, height: Height::Usual, reason: None }, add)
}

/// A [`section`] with the name of the method it uses.
pub fn section_method<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, method: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    group(ui, id, &Group { title, default_open, badge: Some(method), height: Height::Usual, reason: None }, add)
}

/// A [`section`] with a count.
pub fn section_count<R>(
    ui: &mut Ui,
    id: impl AsIdSalt,
    title: &str,
    default_open: bool,
    count: Option<impl Display>,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let count = count.map(|count| count.to_string());
    group(ui, id, &Group { title, default_open, badge: count.as_deref(), height: Height::Usual, reason: None }, add)
}

/// A lower, tighter [`section`] for editors.
pub fn editor_section<R>(ui: &mut Ui, id: impl AsIdSalt, title: &str, default_open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    group(ui, id, &Group { title, default_open, badge: None, height: Height::Dense, reason: None }, add)
}

/// The group of one method. It starts closed; with a `reason` it cannot be used, and says why.
pub fn method_section<R>(
    ui: &mut Ui,
    id: impl AsIdSalt,
    title: &str,
    method: &str,
    reason: Option<&str>,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    group(ui, id, &Group { title, default_open: false, badge: Some(method), height: Height::Usual, reason }, add)
}

/// A group of search results that starts closed and stays open only for the query it was opened in.
pub fn search_fold<R>(ui: &mut Ui, title: &str, count: usize, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let key = ui.make_persistent_id(("search-fold", title));
    let query = settings_search::query(ui);
    let mut open = ui.data(|d| d.get_temp::<String>(key)).is_some_and(|at| at == query);
    let shown = torno_ui_text::tr_label(title);
    // The fold stands for results, so the page it is on is one to show.
    if count > 0 {
        settings_search::reveal(ui);
    }
    let width = widget::available(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
    let response = widget::hand(ui.interact(rect, key.with("heading"), Sense::click()));
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, shown));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| {
            if open {
                d.insert_temp(key, query);
            } else {
                d.remove_temp::<String>(key);
            }
        });
        ui.ctx().request_repaint();
    }
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, radius, style::surface(&t));
        }
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        let chevron = pos2(rect.left() + t.form_section_icon_size / 2.0, rect.center().y);
        disclosure(ui.painter(), chevron, open, t.form_dim);
        let start = rect.left() + t.form_section_icon_size + style::ICON_GAP;
        let words = format!("{shown} ({count})");
        let font = type_face::semibold(t.font_label);
        let need = text::width(ui, &words, font.clone());
        let galley = widget::line(ui, &words, font, t.form_ink, need.min((rect.right() - start - t.space_4).max(0.0)));
        widget::paint_left(ui.painter(), Rect::from_min_max(pos2(start, rect.top()), rect.max), galley, t.form_ink);
    }
    if ui.is_visible() {
        publish_target("prefs:search:shortcuts", rect);
    }
    if !open {
        return None;
    }
    settings_search::push_force(ui);
    let out = ui.push_id(key, add).inner;
    settings_search::pop_force(ui);
    Some(out)
}
