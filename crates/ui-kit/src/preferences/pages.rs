//! The frame of a page: how it scrolls, its title, its groups and its cards.
use crate::frame::Side;
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{Container, Surface, Text, dimension, section_count, settings_page_active, text};
use egui::scroll_area::ScrollAreaOutput;
use egui::{Align, AsIdSalt, Frame, InnerResponse, Layout, Margin, Rect, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, rect_of};

/// The tag with the width of the margin at the right of a page, where its scroll bar runs.
pub(crate) const PAGE_SCROLL_GUTTER: &str = "torno_page_scroll_gutter";

/// The rows a page has where it could be as high as it likes.
const UNBOUNDED_ROWS: f32 = 16.0;

/// Scrolls a page in the room there is. The bar is in the middle of the margin at its right, so what
/// is in the page is as wide as without it.
pub fn settings_scroll<R>(ui: &mut Ui, id: impl AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
    let gutter = ui.stack().iter().find_map(|level| level.tags().get_downcast::<f32>(PAGE_SCROLL_GUTTER)).copied().filter(|gutter| *gutter > 0.0);
    let height = if ui.available_height().is_finite() { ui.available_height() } else { UNBOUNDED_ROWS * Tokens::get().control_height };
    let height = dimension(height);
    let scroll = ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, false]);
    let width = dimension(ui.available_width());
    let bar_reaches = gutter.map_or(0.0, |gutter| (gutter + ui.spacing().scroll.floating_width) / 2.0);
    let area = Rect::from_min_size(ui.next_widget_position(), vec2(width + bar_reaches, height));
    let area = UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min));
    let page = |ui: &mut Ui| {
        if gutter.is_none() {
            return scroll.show(ui, add);
        }
        let bar = &mut ui.spacing_mut().scroll;
        (bar.floating, bar.floating_allocated_width, bar.bar_outer_margin) = (true, 0.0, 0.0);
        let mut shown = scroll.show(ui, |ui| without_margin(ui, width, add));
        shown.inner_rect.set_width(width);
        shown
    };
    ui.scope_builder(area, page).inner
}

/// Draws a page `width` wide in an area that is wider, and cuts what goes past it.
fn without_margin<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = Rect::from_min_size(ui.next_widget_position(), vec2(width, ui.available_height()));
    let mut page = ui.new_child(UiBuilder::new().max_rect(room));
    let seen = page.clip_rect();
    page.set_clip_rect(Rect::from_x_y_ranges(seen.x_range().intersection(room.x_range()), seen.y_range()));
    let result = add(&mut page);
    ui.allocate_exact_size(vec2(width, page.min_size().y), Sense::hover());
    result
}

/// The title of a page and what it is for.
pub fn settings_heading(ui: &mut Ui, title: &str, description: &str) {
    settings_heading_with_tag(ui, title, description, None);
}

/// [`settings_heading`] with something of the page's own after the title.
pub fn settings_heading_with_tag(ui: &mut Ui, title: &str, description: &str, tag: Option<fn(&mut Ui)>) {
    if search::querying(ui) {
        return;
    }
    let t = Tokens::get();
    let is_page = settings_page_active(ui);
    let (size, height) = if is_page { (t.font_page_heading, t.space_24) } else { (t.font_intro, t.space_16 + t.space_3) };
    let heading = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = t.space_3;
        let (line, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), title));
        paint_text(ui, line, title, semibold(size), t.form_ink, false);
        if let Some(tag) = tag {
            let end = line.left() + ui.painter().layout_no_wrap(title.to_owned(), semibold(size), t.form_ink).size().x;
            let after = line.with_min_x((end + t.space_8).min(line.right()));
            let layout = if is_page { Layout::right_to_left(Align::Center) } else { *ui.layout() };
            ui.scope_builder(UiBuilder::new().max_rect(after).layout(layout), tag);
        }
        text(ui, description, Text::Hint("settings_heading"));
    };
    let drawn = ui.scope(heading).response.rect;
    if is_page {
        publish_rect("prefs:page_heading", drawn);
    }
}

/// A group of settings under a title, which folds. None while it is folded.
pub fn settings_section<R>(ui: &mut Ui, key: &str, title: &str, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    settings_section_count(ui, key, title, None, add)
}

/// [`settings_section`] with how many things it has.
pub fn settings_section_count<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    if search::querying(ui) { found(ui, key, title, add) } else { group(ui, key, title, count, false, add) }
}

/// [`settings_section_count`] for a list right under what filters it.
pub fn settings_list_section<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    if search::querying(ui) { found(ui, key, title, add) } else { group(ui, key, title, count, true, add) }
}

fn group<R>(ui: &mut Ui, key: &str, title: &str, count: Option<&str>, follows: bool, mut add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let is_page = settings_page_active(ui);
    let outside = ui.spacing().item_spacing.y;
    if !is_page {
        ui.add_space(t.space_8);
    } else {
        // Between two groups of a page, with the space after the first and that over a heading.
        let between = t.space_24 + t.space_14;
        ui.add_space(if follows { 0.0 } else { between - t.space_10 - t.space_2 });
        ui.spacing_mut().item_spacing.y = t.space_10;
    }
    let shown = section_count(ui, key, title, true, count, |ui| {
        if let Some(heading) = rect_of(&format!("dialog:section:{title}")) {
            publish_rect(&format!("prefs:section:{key}"), heading);
        }
        ui.spacing_mut().item_spacing.y = if is_page { t.space_14 } else { t.space_8 };
        let top = ui.next_widget_position();
        let result = add(ui);
        if is_page {
            publish_rect(&format!("prefs:section:{key}:body"), Rect::from_min_max(top, ui.min_rect().max));
        }
        result
    });
    ui.spacing_mut().item_spacing.y = outside;
    shown
}

/// A group in a search: what was found in it, and its title only then.
fn found<R>(ui: &mut Ui, key: &str, title: &str, mut add: impl FnMut(&mut Ui) -> R) -> Option<R> {
    search::begin_section(ui, title);
    if !ui.is_visible() {
        return Some(add(ui));
    }
    if !search::shows_all(ui) {
        // Drawn out of sight first, to know if there is anything.
        let (mark, before) = (search::search_layout_mark(ui), search::hits(ui));
        let result = add(&mut search::detached_child(ui, ("found in the group, unseen", key), true));
        let found = search::hits(ui) > before;
        search::restore_search_layout(ui, mark);
        if !found {
            return Some(result);
        }
        // Here, and not in one of its rows.
        search::reveal(ui);
    }
    let mut group = search::detached_child(ui, ("found in the group", key), false);
    let result = add(&mut group);
    search::place_search_child(ui, &group);
    Some(result)
}

/// A card across the page.
pub fn settings_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let frame = settings_card_frame(ui).inner_margin(Margin::symmetric(t.space_12 as i8, t.space_10 as i8));
    let card = |ui: &mut Ui| {
        ui.set_min_width(dimension(ui.available_width()));
        add(ui)
    };
    Container::new(ui.ctx(), Surface::Navigation).show_frame(ui, frame, ui.max_rect(), card)
}

/// The ground of a card, which the list of themes has too.
pub(crate) fn settings_card_frame(ui: &Ui) -> Frame {
    Container::new(ui.ctx(), Surface::Navigation).frame(ui.ctx(), Tokens::get().dialog_footer, Side::Left)
}

/// Settings with a picture of what they do at their right, or under them where the page is narrow.
/// `controls` answers what `preview` is to show.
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
        return;
    }
    let column = Layout::top_down(Align::Min);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let settings = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = t.space_6;
            controls(ui)
        };
        let shown = ui.allocate_ui_with_layout(vec2(left, 0.0), column, settings).inner;
        ui.allocate_ui_with_layout(vec2(picture, 0.0), column, |ui| preview(ui, shown));
    });
}
