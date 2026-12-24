//! Menus: the lists that open under a button, beside a row or at the pointer.
//!
//! A host describes a list as [`Item`]s and runs what was picked; a row can also be drawn on its
//! own as a [`MenuItem`]. Whatever opens it, a menu has one surface ([`Menu::frame`]) and one row.
use crate::{Container, Surface};
use egui::{Context, Frame, Id, InnerResponse, Response, Sense, Ui, Vec2, vec2};
use torno_theme::Tokens;
use torno_ui_text::tr_label;

mod flyout;
mod item;
mod naming;
mod popup;
mod row;
mod scroll;
#[cfg(test)]
mod tests;
mod workspaces;

pub use flyout::SUBMENU_CLOSE_DELAY;
pub use item::{Item, ItemIcon};
pub use naming::rename_menu;
pub use row::MenuItem;
pub use scroll::scroll_rows;
pub use workspaces::{WorkspaceMenu, WorkspaceStyle, workspace_menu};

/// How wide a list of items is, its frame included.
pub const LIST_W: f32 = 250.0;

/// Opening menus and drawing what they are made of.
pub struct Menu;

impl Menu {
    /// The surface every menu sits on.
    pub fn frame() -> Frame {
        Container::menu_frame()
    }

    /// What a right click on `response` opens.
    pub fn context<R>(response: &Response, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        let popup = Container::new(&response.ctx, Surface::Popup).context_menu(response);
        popup.frame(Self::frame()).show(add)
    }

    /// `add` on a surface of the caller's, for a menu that is not an egui popup.
    pub fn show_frame<R>(ui: &mut Ui, frame: Frame, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let room = ui.max_rect();
        Container::new(ui.ctx(), Surface::Popup).show_frame(ui, frame, room, add)
    }

    /// Rows on the menu surface, `width` points across with its frame.
    pub fn show<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
        let frame = Self::frame();
        let inside = (width - frame.total_margin().sum().x).max(0.0);
        let shown = Self::show_frame(ui, frame, |ui| {
            ui.set_width(inside);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.vertical(add).inner
        });
        shown.inner
    }

    /// A flyout at the side of `row`, over everything else. `height` is a guess for the one frame
    /// before it has been measured; see [`Self::flyout_at`] for `leftward`.
    pub fn submenu<R>(ctx: &Context, id: Id, row: egui::Rect, height: f32, leftward: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let screen = ctx.content_rect();
        let known = ctx.memory(|memory| memory.area_rect(id)).map(|rect| rect.height());
        let at = Self::flyout_at(screen, row, vec2(LIST_W, known.unwrap_or(height)), leftward);
        let area = Container::new(ctx, Surface::Popup).area(id).order(egui::Order::Foreground).fixed_pos(at);
        // Without the window's height as its first size, egui would measure a long list at 400
        // points and leave it scrolling there.
        area.default_size(vec2(LIST_W, screen.height())).show(ctx, |ui| Self::show(ui, LIST_W, add))
    }

    /// A rule between two groups of rows.
    pub fn separator(ui: &mut Ui) {
        let t = Tokens::get();
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.space_10 + 1.0), Sense::hover());
        ui.painter().hline(line.x_range().shrink(t.space_8), line.center().y, t.tertiary_border(t.dialog_rule));
    }

    /// The name of the group of rows under it.
    pub fn heading(ui: &mut Ui, label: &str) {
        let t = Tokens::get();
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.space_24), Sense::hover());
        let words = ui.painter().layout_no_wrap(tr_label(label).to_string(), crate::type_face::semibold(t.font_small), t.form_dim);
        let at = line.left_center() + vec2(t.space_8, -words.size().y / 2.0);
        ui.painter().galley(at, words, t.form_dim);
    }

    /// Moves `selected` with the arrow keys over the rows that are `enabled`, round the ends.
    /// Whether Enter picked the selected one.
    pub fn navigate(ctx: &Context, enabled: &[bool], selected: &mut Option<usize>) -> bool {
        use egui::Key;
        let [up, down, enter] = [Key::ArrowUp, Key::ArrowDown, Key::Enter].map(|key| ctx.input(|input| input.key_pressed(key)));
        let usable = |row: &usize| enabled.get(*row) == Some(&true);
        let count = enabled.len();
        if (up || down) && count > 0 {
            // Every row once, starting next to the selected one; with none, from the near end.
            let step = |away: usize| match (*selected, down) {
                (Some(row), true) => (row + away) % count,
                (Some(row), false) => (row + count - away) % count,
                (None, true) => away - 1,
                (None, false) => count - away,
            };
            *selected = (1..=count).map(step).find(usable);
        }
        enter && selected.as_ref().is_some_and(usable)
    }
}

/// A list's surface, [`LIST_W`] across.
pub fn menu_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Menu::show(ui, LIST_W, add)
}

/// A row that does one thing.
pub fn button(ui: &mut Ui, label: &str, icon: &str) -> Response {
    button_enabled(ui, label, icon, true)
}

/// [`button`], or its dimmed twin that takes no click.
pub fn button_enabled(ui: &mut Ui, label: &str, icon: &str, enabled: bool) -> Response {
    MenuItem { enabled, ..MenuItem::new(label, label, icon) }.show(ui)
}

/// One of a host's items: its row, heading or rule. Hands the item back when it is picked.
pub fn list_row(ui: &mut Ui, item: &Item) -> Option<Item> {
    list_row_lit(ui, item, false)
}

/// [`list_row`], drawn as if pointed at when `lit`: the keys are on it, or its flyout is open.
pub fn list_row_lit(ui: &mut Ui, item: &Item, lit: bool) -> Option<Item> {
    if item.is_sep() {
        Menu::separator(ui);
    } else if item.is_heading() {
        Menu::heading(ui, &item.label);
    } else if MenuItem::from_item(item, lit).show(ui).clicked() && item.enabled {
        return Some(item.clone());
    }
    None
}

/// A chevron as wide as `size.x` and as deep as `size.y`, pointing where `size` is positive.
fn chevron(painter: &egui::Painter, center: egui::Pos2, size: Vec2, along_x: bool, stroke: egui::Stroke) {
    let half = size / 2.0;
    let ends =
        if along_x { [vec2(-half.x, -half.y), vec2(half.x, 0.0), vec2(-half.x, half.y)] } else { [-half, vec2(0.0, half.y), vec2(half.x, -half.y)] };
    painter.add(egui::Shape::line(ends.map(|end| center + end).to_vec(), stroke));
}
