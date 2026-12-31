// SPDX-License-Identifier: MIT OR Apache-2.0
//! Preferences page scroll container, headings, collapsible sections, cards, and control/preview pairs.

use egui::scroll_area::ScrollAreaOutput;
use egui::{Align, AsIdSalt, Frame, InnerResponse, Layout, Margin, Rect, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, rect_of};

use super::page_card;
use crate::{
    Container, Surface, Text, dimension, frame::Side, paint_text, section_count, settings_page_active, settings_search as search, text, type_face,
};

/// Stack tag storing the right-side gutter width reserved for a floating page scrollbar.
pub const PAGE_SCROLL_GUTTER: &str = "torno_page_scroll_gutter";

/// Fallback scroll height in control rows when available height is unbounded.
const UNBOUNDED_ROWS: f32 = 16.0;

/// Vertical scroll container for a preferences page that parks its floating bar in the right gutter.
pub fn settings_scroll<R>(ui: &mut Ui, id: impl AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
    let t = Tokens::get();
    let gutter = ui.stack().iter().find_map(|frame| frame.tags().get_downcast::<f32>(PAGE_SCROLL_GUTTER).copied()).filter(|g| *g > 0.0);
    let height = dimension(if ui.available_height().is_finite() { ui.available_height() } else { UNBOUNDED_ROWS * t.control_height });
    let width = dimension(ui.available_width());
    let bar_reaches = gutter.map_or(0.0, |g| (g + ui.spacing().scroll.floating_width) / 2.0);
    let outer = Rect::from_min_size(ui.next_widget_position(), vec2(width + bar_reaches, height));

    let mut shown = ui
        .scope_builder(UiBuilder::new().max_rect(outer).layout(Layout::top_down(Align::Min)), |ui| {
            let scroll = ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, false]);
            if gutter.is_none() {
                scroll.show(ui, add)
            } else {
                let scroll_style = &mut ui.spacing_mut().scroll;
                scroll_style.floating = true;
                scroll_style.floating_allocated_width = 0.0;
                scroll_style.bar_outer_margin = 0.0;
                scroll.show(ui, |ui| {
                    let room = Rect::from_min_size(ui.next_widget_position(), vec2(width, ui.available_height()));
                    let seen = ui.clip_rect();
                    let clip = Rect::from_x_y_ranges(seen.x_range().intersection(room.x_range()), seen.y_range());
                    let mut page = ui.new_child(UiBuilder::new().max_rect(room).layout(Layout::top_down(Align::Min)));
                    page.set_clip_rect(clip);
                    let result = add(&mut page);
                    let used = page.min_size().y.max(0.0);
                    ui.allocate_exact_size(vec2(width, used), Sense::hover());
                    result
                })
            }
        })
        .inner;
    shown.inner_rect.set_width(width);
    ui.advance_cursor_after_rect(Rect::from_min_size(outer.min, vec2(width, height)));
    shown
}

/// Renders a preferences page heading and description.
pub fn settings_heading(ui: &mut Ui, title: &str, description: &str) {
    settings_heading_with_tag(ui, title, description, None);
}

/// Renders a preferences page heading with an optional right-aligned inline tag (e.g. profile pill).
pub fn settings_heading_with_tag(ui: &mut Ui, title: &str, description: &str, tag: Option<fn(&mut Ui)>) {
    if search::querying(ui) {
        return;
    }
    let t = Tokens::get();
    let is_page = settings_page_active(ui);
    if is_page {
        page_intro(ui, title, description, tag);
        return;
    }
    let (size, height) = (t.font_intro, t.space_16 + t.space_3);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = t.space_3;
        let (line, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, title));
        paint_text(ui, line, title, type_face::semibold(size), t.form_ink, false);
        if let Some(draw_tag) = tag {
            let title_width = ui.painter().layout_no_wrap(title.to_owned(), type_face::semibold(size), t.form_ink).size().x;
            let after = line.with_min_x((line.left() + title_width + t.space_8).min(line.right()));
            let layout = *ui.layout();
            ui.scope_builder(UiBuilder::new().max_rect(after).layout(layout), draw_tag);
        }
        text(ui, description, Text::Hint("settings_heading"));
    });
}

/// The top of a settings page: what it is for, and its tag at the right. The page's name is in
/// the sidebar, so it is only its accessible heading here.
fn page_intro(ui: &mut Ui, title: &str, description: &str, tag: Option<fn(&mut Ui)>) {
    let t = Tokens::get();
    let drawn = ui.allocate_ui_with_layout(vec2(dimension(ui.available_width()), 0.0), Layout::right_to_left(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = t.space_16;
        if let Some(draw_tag) = tag {
            draw_tag(ui);
        }
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            text(ui, description, Text::Hint("settings_heading"));
        });
    });
    let enabled = ui.is_enabled();
    drawn.response.widget_info(|| WidgetInfo::labeled(Role::Heading, enabled, title));
    publish_rect("prefs:page_heading", drawn.response.rect);
}

/// Renders a collapsible preferences section.
pub fn settings_section<R>(ui: &mut Ui, key: &str, title: &str, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    settings_section_count(ui, key, title, None, add)
}

/// Renders a collapsible preferences section with an optional count pill.
pub fn settings_section_count<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    if search::querying(ui) { found(ui, key, title, add) } else { group(ui, key, title, count, false, add) }
}

/// Renders a collapsible preferences list section with no leading gap above the heading.
pub fn settings_list_section<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    if search::querying(ui) { found(ui, key, title, add) } else { group(ui, key, title, count, true, add) }
}

fn found<R>(ui: &mut Ui, key: &str, title: &str, mut add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    search::begin_section(ui, title);
    if !ui.is_visible() {
        return Some(add(ui));
    }
    if !search::shows_all(ui) {
        let mark = search::search_layout_mark(ui);
        let before = search::hits(ui);
        let mut probe = search::detached_child(ui, ("found in the group, unseen", key), true);
        let result = add(&mut probe);
        let hit = search::hits(ui) > before;
        search::restore_search_layout(ui, mark);
        if !hit {
            return Some(result);
        }
        search::reveal(ui);
    }
    let mut group_ui = search::detached_child(ui, ("found in the group", key), false);
    let result = add(&mut group_ui);
    search::place_search_child(ui, &group_ui);
    Some(result)
}

fn group<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, follows: bool, mut add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let is_page = settings_page_active(ui);
    let outside = ui.spacing().item_spacing.y;
    if !is_page {
        ui.add_space(t.space_8);
    } else {
        if !follows {
            ui.add_space(t.space_10);
        }
        ui.spacing_mut().item_spacing.y = t.space_4;
    }

    let answer = section_count(ui, key, title, true, count, |ui| {
        if let Some(heading) = rect_of(&format!("dialog:section:{title}")) {
            publish_rect(&format!("prefs:section:{key}"), heading);
        }
        if !page_card::inside(ui) {
            ui.spacing_mut().item_spacing.y = if is_page { t.space_14 } else { t.space_8 };
        }
        let top = ui.next_widget_position();
        let result = add(ui);
        if is_page {
            publish_rect(&format!("prefs:section:{key}:body"), Rect::from_min_max(top, ui.min_rect().max));
        }
        result
    });

    ui.spacing_mut().item_spacing.y = outside;
    answer
}

/// Shared Navigation-surface frame used for rounded settings cards and wells.
pub fn settings_card_frame(ui: &Ui) -> Frame {
    Container::new(ui.ctx(), Surface::Navigation).frame(ui.ctx(), Tokens::get().dialog_footer, Side::Left)
}

/// Renders a rounded full-width settings card backed by `Surface::Navigation`.
pub fn settings_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let frame = settings_card_frame(ui).inner_margin(Margin::symmetric(t.space_12 as i8, t.space_10 as i8));
    Container::new(ui.ctx(), Surface::Navigation).show_frame(ui, frame, ui.max_rect(), |ui| {
        ui.set_min_width(dimension(ui.available_width()));
        add(ui)
    })
}

/// Renders controls beside a fixed-width preview (stacking vertically when narrow, or omitting preview during search).
pub fn settings_pair<R>(ui: &mut Ui, controls: impl FnOnce(&mut Ui) -> R, preview: impl FnOnce(&mut Ui, R)) {
    if search::suppress_chrome(ui) {
        controls(ui);
        return;
    }
    let t = Tokens::get();
    let picture = t.form_card_width - t.space_8;
    let gap = t.space_16 + t.space_4;
    let left = dimension(ui.available_width()) - picture - gap;
    if left < picture {
        let shown = controls(ui);
        preview(ui, shown);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let shown = ui
                .allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = t.space_6;
                    crate::preferences::page_card::settings_column(ui, controls)
                })
                .inner;
            ui.allocate_ui_with_layout(vec2(picture, 0.0), Layout::top_down(Align::Min), |ui| {
                preview(ui, shown);
            });
        });
    }
}
