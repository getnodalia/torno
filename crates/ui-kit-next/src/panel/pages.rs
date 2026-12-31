// SPDX-License-Identifier: MIT OR Apache-2.0
//! Paged settings sidebar and scrollable page body shared by Preferences and paged windows.

use egui::{Align, Margin, Rect, ScrollArea, Sense, Ui, UiBuilder, UiStackInfo, pos2, vec2};
use nodalia_theme::engineering::Look;
use nodalia_theme::engineering::sections::{Section, section_nav};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use crate::preferences::{PAGE_SCROLL_GUTTER, settings_scroll};
use crate::{Icon, dimension, header_height, settings_search};

const SIDEBAR: f32 = 212.0;
const NARROW_SIDEBAR: f32 = 150.0;
const NARROW_WINDOW: f32 = 698.0;
pub(super) const PAGE_ROWS: f32 = 30.0;

const NDL_ICONS: &[(&str, &str)] = &[
    ("prefs_general", "settings"),
    ("prefs_appearance", "appearance"),
    ("prefs_layout", "layout"),
    ("prefs_graphics", "monitor"),
    ("prefs_design", "ruler"),
    ("prefs_sketch", "sketch"),
    ("prefs_tools", "grid-view"),
    ("prefs_navigation", "rotate-view"),
    ("prefs_mouse3d", "move"),
    ("prefs_shortcuts", "keyboard"),
    ("prefs_assistant", "sparkle"),
    ("prefs_plugins", "layers"),
    ("shield", "shield"),
    ("settings", "settings"),
];

fn ndl_icon(icon: Icon<'_>) -> &'static str {
    let Icon::Kit(name) = icon else {
        return "";
    };
    NDL_ICONS.iter().find(|(kit, _)| *kit == name).map_or("", |(_, ndl)| *ndl)
}

/// One page entry in a sidebar-navigated window.
pub struct WindowPage<'a, S> {
    pub icon: Icon<'a>,
    pub label: &'a str,
    /// The group of pages it is in, which the paths of search results name.
    pub group: Option<&'a str>,
    pub handle: &'a str,
    pub scroll: bool,
    pub draw: &'a dyn Fn(&mut Ui, &mut S),
}

/// Optional header accessory, selection callback, and pinned sidebar footer for [`page_list`].
pub struct PageListHooks<'a, S> {
    pub header: &'a dyn Fn(&mut Ui, &mut S),
    pub on_select: &'a dyn Fn(&mut S, usize),
    pub sidebar_footer: Option<(f32, &'a dyn Fn(&mut Ui, &mut S))>,
}

/// Renders a two-column sidebar navigation list and active page body.
pub fn page_list<S>(ui: &mut Ui, selected: &mut usize, pages: &[WindowPage<'_, S>], state: &mut S, rows: f32, hooks: Option<&PageListHooks<'_, S>>) {
    let t = Tokens::get();
    let screen = dimension(ui.ctx().content_rect().height());
    let room = dimension(screen - header_height() - t.form_footer_height - t.space_24 * 3.0);
    let size = vec2(dimension(ui.available_width()), room.min(t.control_height * rows));
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());

    let sidebar_w = (if area.width() < NARROW_WINDOW { NARROW_SIDEBAR } else { SIDEBAR }).min(area.width());
    let (sidebar, page_rect) = area.split_left_right_at_x((area.left() + sidebar_w).min(area.right()));
    publish_rect("dialog:pages", sidebar);
    t.secondary_vline(ui.painter(), sidebar.right() - 0.5, sidebar.y_range(), t.border);

    *selected = (*selected).min(pages.len().saturating_sub(1));

    let block = hooks.and_then(|h| h.sidebar_footer);
    let foot = if block.is_some() { t.space_10 } else { t.space_6 };
    let inside = Rect::from_min_max(
        pos2((sidebar.left() + t.space_8).min(sidebar.right()), (sidebar.top() + t.space_6).min(sidebar.bottom())),
        pos2((sidebar.right() - t.space_8).max(sidebar.left()), (sidebar.bottom() - foot).max(sidebar.top())),
    );
    let block_height = block.map_or(0.0, |(h, _)| dimension(h).min(dimension(inside.height())));
    let (rows_rect, below_rect) = inside.split_top_bottom_at_y((inside.bottom() - block_height).max(inside.top()));

    let mut chosen_click: Option<usize> = None;
    {
        let mut nav_ui = ui.new_child(UiBuilder::new().max_rect(rows_rect));
        nav_ui.set_clip_rect(ui.clip_rect().intersect(sidebar));
        nav_ui.spacing_mut().item_spacing.y = t.space_2;

        let shown_key = ui.scope_id().with("shown_page");
        let last = ui.data(|d| d.get_temp::<usize>(shown_key));
        let moved = last != Some(*selected);
        ui.data_mut(|d| d.insert_temp(shown_key, *selected));

        let sections: Vec<Section<'_>> =
            pages.iter().map(|p| Section { icon: ndl_icon(p.icon), label: torno_ui_text::tr(p.label), group: None }).collect();
        let look = Look::new(torno_theme::ndl::palette(torno_theme::is_dark()));

        ScrollArea::vertical().id_salt("window_pages").max_height(rows_rect.height()).show(&mut nav_ui, |ui| {
            let out = section_nav(ui, &look, *selected, &sections);
            for (index, (page, row)) in pages.iter().zip(out.rows.iter()).enumerate() {
                publish_target(page.handle, *row);
                if block.is_some() && moved && index == *selected && !rows_rect.contains_rect(*row) {
                    ui.scroll_to_rect(*row, Some(Align::Center));
                }
            }
            chosen_click = out.clicked;
        });
    }

    if let Some(clicked) = chosen_click {
        *selected = clicked;
        if let Some(h) = hooks {
            (h.on_select)(state, clicked);
        }
    }

    if let Some((_, draw_footer)) = block {
        let mut foot_ui = ui.new_child(UiBuilder::new().id_salt("sidebar_block").max_rect(below_rect));
        foot_ui.set_clip_rect(ui.clip_rect().intersect(below_rect));
        draw_footer(&mut foot_ui, state);
        publish_rect("dialog:pages_footer", below_rect);
    }

    if let Some(chosen) = pages.get(*selected) {
        let max_x = (page_rect.width().max(0.0) / 2.0).floor().min(f32::from(i8::MAX)) as i8;
        let max_y = (page_rect.height().max(0.0) / 2.0).floor().min(f32::from(i8::MAX)) as i8;
        let side = ((t.space_24 - t.space_2) as i8).min(max_x);
        let top = ((t.space_16 + t.space_2) as i8).min(max_y);
        let bottom = (t.space_10 as i8).min(max_y);
        let margin = Margin { left: side, right: side, top, bottom };
        let body_inside = page_rect - margin;

        let stack_info = UiStackInfo::default().with_tag_value(PAGE_SCROLL_GUTTER, f32::from(margin.right));
        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body_inside).ui_stack_info(stack_info));
        let clip_rect = Rect::from_min_max(body_inside.min, pos2(page_rect.right(), body_inside.bottom()));
        body_ui.set_clip_rect(ui.clip_rect().intersect(clip_rect));
        body_ui.spacing_mut().item_spacing.y = t.form_gap_y;

        let should_scroll = chosen.scroll || (hooks.is_some() && settings_search::force_scroll(ui.ctx()));
        let seen = if should_scroll {
            let output = settings_scroll(&mut body_ui, ("preferences_page", *selected), |ui| (chosen.draw)(ui, state));
            output.inner_rect
        } else {
            (chosen.draw)(&mut body_ui, state);
            body_inside
        };
        publish_rect("dialog:page_body", seen);
    }

    ui.advance_cursor_after_rect(area);
}
