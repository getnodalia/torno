//! The list of the application's workspaces: a tall row for each, saying what it is for.
use super::{Item, Menu, row::one_line};
use egui::{Color32, FontId, Rect, Response, RichText, ScrollArea, Sense, Ui, Vec2, pos2, vec2};
use torno_theme::{AccentRamp, TabAccent, Tokens};
use torno_ui_text::{tr, tr_label};

const WIDTH: f32 = 450.0;
/// Rows with a line of tabs, and rows of workspaces still to come.
const TALL: f32 = 72.0;
const SHORT: f32 = 60.0;
const TILE: f32 = 44.0;

/// What a workspace's row says beyond its name.
#[derive(Clone, Copy)]
pub struct WorkspaceStyle {
    /// The row is also published as `workspace:menu:<slug>`.
    pub slug: &'static str,
    /// The message that says what it is for.
    pub description: &'static str,
    /// The message that names its tabs, split by `·`. None for a workspace still to come.
    pub tabs: Option<&'static str>,
    /// The colour of its tile; None for the application's accent.
    pub ramp: Option<AccentRamp>,
}

pub struct WorkspaceMenu<'a> {
    pub items: &'a [Item],
    /// An item it knows nothing about is not listed.
    pub style: &'a dyn Fn(&Item) -> Option<WorkspaceStyle>,
    /// Said under the list.
    pub footer: &'a str,
}

/// The list, in at most `height` points. `key_row` is the item the keys are on.
pub fn workspace_menu(ui: &mut Ui, menu: &WorkspaceMenu<'_>, key_row: Option<usize>, height: f32) -> Option<Item> {
    let t = Tokens::get();
    let frame = Menu::frame().inner_margin(Tokens::get().space_8);
    let mut picked = None;
    Menu::show_frame(ui, frame, |ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = Tokens::get().space_2;
        Menu::heading(ui, tr("ui.ribbon_workspace"));
        // The heading, the note and the frame around them.
        let room = (height - 116.0).max(SHORT);
        ScrollArea::vertical().id_salt("workspaces").max_height(room).show(ui, |ui| {
            for (index, item) in menu.items.iter().enumerate() {
                if let Some(style) = (menu.style)(item)
                    && workspace_row(ui, item, style, key_row == Some(index)).clicked()
                    && item.enabled
                {
                    picked = Some(item.clone());
                }
            }
        });
        Menu::separator(ui);
        egui::Frame::NONE.inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 6 }).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(menu.footer).size(t.font_small).color(t.text_dim)).wrap());
        });
    });
    picked
}

fn workspace_row(ui: &mut Ui, item: &Item, style: WorkspaceStyle, keyed: bool) -> Response {
    let t = Tokens::get();
    let to_come = style.tabs.is_none();
    let in_use = item.shortcut == "current";
    let accent = TabAccent::for_ramp(&t, style.ramp.unwrap_or(AccentRamp::Main));
    let name = tr_label(&item.label);
    let sense = if item.enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, if to_come { SHORT } else { TALL }), sense);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

    if in_use {
        painter.rect_filled(rect, t.radius_xl, accent.soft);
    } else if item.enabled && (keyed || response.hovered()) {
        painter.rect_filled(rect, t.radius_xl, t.hover);
    }
    let tile = Rect::from_center_size(pos2(rect.left() + 8.0 + TILE / 2.0, rect.center().y), Vec2::splat(TILE));
    let ground = match (to_come, in_use) {
        (true, _) => t.panel_header,
        // The row is already the soft tint; the tile has to show on it.
        (_, true) => t.dialog_body,
        _ => accent.soft,
    };
    painter.rect_filled(tile, t.radius_xl, ground);
    let strength = if item.enabled { 1.0 } else { 0.35 };
    item.icon.as_icon().paint_plain(&painter, tile.shrink(Tokens::get().space_10), strength);

    let ink = if item.enabled { t.text } else { t.text_dim };
    let left = tile.right() + 14.0;
    let right = rect.right() - 12.0;
    let words = |text: &str, font: FontId, ink: Color32, end: f32| one_line(&painter, text, font, ink, end - left);
    let state = if to_come { Some(("ui.workspace_planned", t.text_dim)) } else { in_use.then_some(("ui.workspace_current", accent.color)) };
    let mut name_end = right;
    if let Some((state, ink)) = state {
        let state = painter.layout_no_wrap(tr(state).to_owned(), crate::type_face::semibold(t.font_small), ink);
        name_end = right - state.size().x;
        painter.galley(pos2(name_end, rect.top() + 11.0), state, ink);
        name_end -= 12.0;
    }
    let title = words(name, crate::type_face::semibold(t.font_heading), ink, name_end);
    let about = words(tr(style.description), FontId::proportional(t.font_body), t.text_dim, right);
    let mut lines = vec![title, about];
    if let Some(tabs) = style.tabs {
        // A tab without its own place in the message still gets its translated name.
        let tabs: Vec<_> = tr(tabs).split('·').map(|tab| tr_label(tab.trim())).collect();
        lines.push(words(&tabs.join(" · "), FontId::proportional(t.font_small), t.text_dim, right));
    }
    let gaps = 2.0 * (lines.len() - 1) as f32;
    let mut top = rect.center().y - (lines.iter().map(|line| line.size().y).sum::<f32>() + gaps) / 2.0;
    for line in lines {
        let next = top + line.size().y + 2.0;
        painter.galley(pos2(left, top), line, ink);
        top = next;
    }

    for id in [format!("menu:{}", item.id), format!("workspace:menu:{}", style.slug)] {
        torno_ui_registry::publish_target(&id, rect);
    }
    if item.enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, item.enabled, name));
    response
}
