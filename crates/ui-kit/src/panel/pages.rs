//! The pages of a window: the sidebar that lists them and the body of the chosen one.
use crate::Icon;
use crate::metrics::{dimension, header_height};
use egui::epaint::MarginF32;
use egui::{Align, Id, Margin, Rect, ScrollArea, Sense, Ui, UiBuilder, UiStackInfo, pos2, vec2};
use nodalia_theme::engineering::Look;
use nodalia_theme::engineering::sections::{Section, section_nav};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};
use torno_ui_text::tr;

/// The sidebar of the Preferences in every Engineering app.
const SIDEBAR: f32 = 220.0;
/// The same in a window narrower than [`NARROW_WINDOW`].
const NARROW_SIDEBAR: f32 = 150.0;
const NARROW_WINDOW: f32 = 698.0;
/// The height of the pages of a window, in control rows.
pub(super) const PAGE_ROWS: f32 = 30.0;

/// A page: its row in the sidebar, the handle of that row, and what draws it.
pub struct WindowPage<'a, S> {
    pub icon: Icon<'a>,
    /// Key of the translated name.
    pub label: &'a str,
    pub group: Option<&'a str>,
    pub handle: &'a str,
    /// The page scrolls as a whole; one that doesn't has lists of its own.
    pub scroll: bool,
    pub draw: &'a dyn Fn(&mut Ui, &mut S),
}

/// What a window adds around its pages.
pub struct PageListHooks<'a, S> {
    /// Drawn in the heading, beside the title: the search.
    pub header: &'a dyn Fn(&mut Ui, &mut S),
    /// Runs when a page is chosen in the sidebar, before it is drawn.
    pub on_select: &'a dyn Fn(&mut S, usize),
    /// A block under the list and its height.
    pub sidebar_footer: Option<(f32, &'a dyn Fn(&mut Ui, &mut S))>,
}

/// The sidebar's NDL icon for a page known by its kit icon, or none.
fn section_icon(icon: Icon<'_>) -> &'static str {
    const NDL: &[(&str, &str)] = &[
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
    let Icon::Kit(name) = icon else { return "" };
    NDL.iter().find(|(kit, _)| *kit == name).map_or("", |(_, ndl)| ndl)
}

/// Draws the pages, `rows` control rows high or what the screen leaves.
pub fn page_list<S>(ui: &mut Ui, selected: &mut usize, pages: &[WindowPage<'_, S>], state: &mut S, rows: f32, hooks: Option<&PageListHooks<'_, S>>) {
    let t = Tokens::get();
    let screen = dimension(ui.ctx().content_rect().height());
    let room = dimension(screen - header_height() - t.form_footer_height - t.space_24 * 3.0);
    let size = vec2(dimension(ui.available_width()), room.min(t.control_height * rows));
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let sidebar = if area.width() < NARROW_WINDOW { NARROW_SIDEBAR } else { SIDEBAR }.min(area.width());
    let (sidebar, page) = area.split_left_right_at_x(area.left() + sidebar);
    publish_rect("dialog:pages", sidebar);
    *selected = (*selected).min(pages.len().saturating_sub(1));

    let block = hooks.and_then(|hooks| hooks.sidebar_footer);
    let foot = if block.is_some() { t.space_10 } else { t.space_6 };
    let inside = Rect::from_min_max(sidebar.min + vec2(t.space_8, t.space_6), sidebar.max - vec2(t.space_8, foot));
    let block_height = block.map_or(0.0, |(height, _)| dimension(height).min(dimension(inside.height())));
    let (rows, below) = inside.split_top_bottom_at_y(inside.bottom() - block_height);
    if let Some(chosen) = sidebar_rows(ui, rows, sidebar, *selected, pages, block.is_some()) {
        *selected = chosen;
        if let Some(hooks) = hooks {
            (hooks.on_select)(state, chosen);
        }
    }
    if let Some((_, draw)) = block {
        ui.scope_builder(UiBuilder::new().id_salt("sidebar_block").max_rect(below), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(below));
            draw(ui, state);
        });
        publish_rect("dialog:pages_footer", below);
    }
    if let Some(chosen) = pages.get(*selected) {
        page_body(ui, page, *selected, chosen, state, hooks.is_some());
    }
    // The page ends above its margin, and egui goes on from the last thing drawn.
    ui.advance_cursor_after_rect(area);
}

/// The rows of the sidebar. Returns the page chosen in it.
fn sidebar_rows<S>(ui: &mut Ui, rows: Rect, clip: Rect, selected: usize, pages: &[WindowPage<'_, S>], reveal: bool) -> Option<usize> {
    let names: Vec<(&str, Option<&str>)> = pages.iter().map(|page| (tr(page.label), page.group.map(tr))).collect();
    let sections: Vec<Section<'_>> =
        pages.iter().zip(&names).map(|(page, (label, group))| Section { icon: section_icon(page.icon), label, group: *group }).collect();
    ui.scope_builder(UiBuilder::new().max_rect(rows), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(clip));
        ui.spacing_mut().item_spacing.y = Tokens::get().space_2;
        let moved = selection_moved(ui, ui.scope_id().with("shown_page"), selected);
        let list = ScrollArea::vertical().id_salt("window_pages").max_height(rows.height());
        list.show(ui, |ui| {
            let look = Look::new(torno_theme::ndl::palette(torno_theme::is_dark()));
            let nav = section_nav(ui, &look, selected, &sections);
            for (index, (page, row)) in pages.iter().zip(&nav.rows).enumerate() {
                publish_target(page.handle, *row);
                // A page opened by a search or a command may be out of sight in the list.
                if reveal && moved && index == selected && !rows.contains_rect(*row) {
                    ui.scroll_to_rect(*row, Some(Align::Center));
                }
            }
            nav.clicked
        })
        .inner
    })
    .inner
}

/// Whether the page is not the one of the last frame.
fn selection_moved(ui: &Ui, id: Id, selected: usize) -> bool {
    ui.data_mut(|data| {
        let last = data.get_temp::<usize>(id);
        data.insert_temp(id, selected);
        last != Some(selected)
    })
}

/// The chosen page, inside its margins. `searched` lets a search make a page scroll that
/// otherwise wouldn't.
fn page_body<S>(ui: &mut Ui, area: Rect, index: usize, page: &WindowPage<'_, S>, state: &mut S, searched: bool) {
    let t = Tokens::get();
    let side = (t.space_24 - t.space_2) as i8;
    let margin = fitted(Margin { left: side, right: side, top: (t.space_16 + t.space_2) as i8, bottom: t.space_10 as i8 }, area);
    let inside = area - margin;
    // The scroll bar of the page runs in its right margin, which is why the clip reaches it.
    let gutter = UiStackInfo::default().with_tag_value(crate::preferences::PAGE_SCROLL_GUTTER, margin.right);
    ui.scope_builder(UiBuilder::new().max_rect(inside).ui_stack_info(gutter), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(inside.min, pos2(area.right(), inside.bottom()))));
        ui.spacing_mut().item_spacing.y = t.form_gap_y;
        let seen = if page.scroll || (searched && crate::settings_search::force_scroll(ui.ctx())) {
            crate::settings_scroll(ui, ("preferences_page", index), |ui| (page.draw)(ui, state)).inner_rect
        } else {
            (page.draw)(ui, state);
            inside
        };
        publish_rect("dialog:page_body", seen);
    });
}

/// `margin` no wider than `area` on either axis.
fn fitted(margin: Margin, area: Rect) -> MarginF32 {
    let (width, height) = (area.width().max(0.0) / 2.0, area.height().max(0.0) / 2.0);
    MarginF32 {
        left: margin.leftf().min(width),
        right: margin.rightf().min(width),
        top: margin.topf().min(height),
        bottom: margin.bottomf().min(height),
    }
}
