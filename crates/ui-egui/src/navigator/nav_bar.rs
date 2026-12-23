// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 3D controls as a component. The app measures the bar, describes its slots and menus as
//! plain data ([`Bar`], [`SlotView`], [`Menu`]) and runs the [`NavAction`] that comes back. Of its
//! own the bar only remembers which menu is open. Slots, rows and context items name their rects in
//! the widget registry as they are drawn.
use super::{NavigationEdge, NavigationIdle, NavigationKind, NavigationSize};
use egui::{Rect, Response, Sense, Ui};
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface};

/// One slot as the bar draws it.
#[derive(Clone, Debug)]
pub struct SlotView<'a> {
    /// Where the slot is in the stored list (what Remove removes).
    pub index: usize,
    pub id: &'a str,
    pub kind: NavigationKind,
    pub icon: &'a str,
    /// The text on the button (or beside it, for a menu showing its value).
    pub text: String,
    /// The slot's name for assistive technology.
    pub name: String,
    /// Hover text, and the shortcut shown with it.
    pub tip: String,
    pub key: Option<String>,
    /// Its tool or toggle is on.
    pub selected: bool,
    /// Inert for now (drawn faded, still clickable).
    pub enabled: bool,
    /// Editing only: the slot is not shown on this canvas.
    pub hidden: bool,
    /// The button shows its text.
    pub show_text: bool,
    /// Where it is drawn (unused for a slot in the More menu).
    pub rect: Rect,
    /// A second registry name its handle is published under, wherever it is drawn.
    pub alias: Option<&'a str>,
}

/// Labels of the bar's own controls, in the app's language.
#[derive(Clone, Debug, Default)]
pub struct BarLabels {
    pub more: String,
    pub customise: String,
    pub hide: String,
    pub reset: String,
    pub remove: String,
}

/// A measured bar and its slots.
#[derive(Clone, Debug)]
pub struct Bar<'a> {
    pub rect: Rect,
    pub size: NavigationSize,
    pub edge: NavigationEdge,
    pub idle: NavigationIdle,
    /// The app's reasons to show the bar at full strength (the view is being turned, the pointer
    /// is over the view compass); the pointer over the bar and an open menu count on their own.
    pub active: bool,
    pub slots: Vec<SlotView<'a>>,
    /// The slots folded into More, in order.
    pub overflow: Vec<SlotView<'a>>,
    /// The More button (`Rect::NOTHING`: nothing folded).
    pub more: Rect,
    pub labels: BarLabels,
}

/// A menu a slot opens.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub entries: Vec<MenuEntry>,
    /// A pick closes the menu (otherwise it stays open for the next).
    pub close_on_pick: bool,
}

#[derive(Clone, Debug)]
pub enum MenuEntry {
    Heading(String),
    Separator,
    Row(MenuRow),
    Percent { value: u32, label: String, target: String },
}

/// One row of a slot's menu.
#[derive(Clone, Debug, Default)]
pub struct MenuRow {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub selected: bool,
    pub enabled: bool,
    /// Text at the row's end (a current value).
    pub detail: Option<String>,
    pub tip: Option<String>,
    /// The registry name its rect is published under.
    pub target: String,
    /// Rows of the menu this row opens (empty: the row is picked itself).
    pub submenu: Vec<MenuRow>,
}

impl MenuRow {
    pub fn new(id: impl Into<String>, label: impl Into<String>, icon: impl Into<String>, target: impl Into<String>) -> MenuRow {
        MenuRow { id: id.into(), label: label.into(), icon: icon.into(), enabled: true, target: target.into(), ..MenuRow::default() }
    }
}

/// An item of the bar's context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextItem {
    Customise,
    Hide,
    Reset,
    /// Remove the slot at this index of the stored list.
    Remove(usize),
}

/// What the user chose on the bar this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavAction {
    /// A slot that is not a menu was clicked (on the bar or in More).
    Slot(String),
    /// Row `item` of the menu of slot `menu` (or of its submenu) was picked.
    Item {
        menu: String,
        item: String,
    },
    Percent {
        menu: String,
        tenths: u32,
    },
    Context(ContextItem),
}

/// Paint the bar and its slots; the slots' responses in order. The live bar and the Preferences
/// editor (`editing`: the chosen slot's index, if any) share it.
pub fn paint_slots(
    ui: &mut Ui,
    rect: Rect,
    size: NavigationSize,
    edge: NavigationEdge,
    slots: &[SlotView<'_>],
    editing: Option<Option<usize>>,
) -> Vec<Response> {
    super::navigation_surface(ui, rect, size);
    // An open menu stands where the names would be shown.
    let menu_open = slots.iter().any(|slot| slot.kind == NavigationKind::Menu && slot.selected);
    slots
        .iter()
        .map(|slot| {
            let response = ui.push_id(slot.index, |ui| ui.scope(|ui| paint_slot(ui, slot, editing.is_some())).inner).inner;
            let chosen = editing.map_or(slot.selected, |index| index == Some(slot.index));
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), chosen, &slot.name));
            if editing.is_some() {
                super::navigation_edit_outline(ui, slot.rect, slot.hidden, chosen);
            }
            if !menu_open {
                super::navigation_tooltip(&response, rect, edge, &slot.tip, slot.key.as_deref());
            }
            response
        })
        .collect()
}

fn paint_slot(ui: &mut Ui, slot: &SlotView<'_>, editing: bool) -> Response {
    match (slot.hidden, slot.enabled) {
        (true, _) => ui.set_opacity(super::NAV_HIDDEN_OPACITY),
        (false, false) => ui.set_opacity(ui.visuals().disabled_alpha),
        (false, true) => {}
    }
    if slot.kind == NavigationKind::Separator {
        super::navigation_separator(ui, slot.rect);
        let sense = if editing { Sense::click_and_drag() } else { Sense::click() };
        return ui.interact(slot.rect, ui.scope_id().with("separator"), sense);
    }
    let button = super::NavigationButton {
        id: slot.id,
        kind: slot.kind,
        icon: slot.icon,
        label: &slot.text,
        selected: slot.selected,
        labels: slot.show_text,
        menu: slot.kind == NavigationKind::Menu,
    };
    super::navigation_button_editable(ui, slot.rect, button, editing)
}

/// The bar while it is drawn: which menu is open (a slot's id, [`MORE`], or none), where the open
/// one hangs from, and what the user has chosen.
struct Live<'a> {
    bar: &'a Bar<'a>,
    open: String,
    anchor: Rect,
    action: Option<NavAction>,
}

const MORE: &str = "more";

impl Live<'_> {
    /// Open the menu `id`, or close it if it is the open one.
    fn toggle(&mut self, id: &str) {
        self.open = if self.open == id { String::new() } else { id.to_owned() };
    }

    /// `part` of the bar as the anchor of a menu: as deep as the whole bar, so that the menu
    /// clears the bar and not only the button.
    fn anchor_of(&self, part: Rect) -> Rect {
        let bar = self.bar.rect;
        if self.bar.edge.is_side() {
            Rect::from_x_y_ranges(bar.x_range(), part.y_range())
        } else {
            Rect::from_x_y_ranges(part.x_range(), bar.y_range())
        }
    }

    fn slots(&mut self, ui: &mut Ui) {
        let bar = self.bar;
        let views: Vec<_> = bar.slots.iter().map(|slot| SlotView { selected: slot.selected || self.open == slot.id, ..slot.clone() }).collect();
        for (slot, response) in views.iter().zip(paint_slots(ui, bar.rect, bar.size, bar.edge, &views, None)) {
            publish(slot, response.rect);
            self.slot_menu(&response, slot.removable());
            if response.clicked() {
                match slot.kind {
                    NavigationKind::Separator => {}
                    NavigationKind::Menu => self.toggle(slot.id),
                    _ => self.action = Some(NavAction::Slot(slot.id.to_owned())),
                }
            }
            if self.open == slot.id {
                self.anchor = self.anchor_of(response.rect);
            }
        }
    }

    fn more(&mut self, ui: &mut Ui) {
        let bar = self.bar;
        if !bar.more.is_positive() {
            return;
        }
        let selected = self.open == MORE || bar.overflow.iter().any(|slot| slot.id == self.open);
        let button = super::NavigationButton {
            id: MORE,
            kind: NavigationKind::Menu,
            icon: "dots",
            label: &bar.labels.more,
            selected,
            labels: false,
            menu: false,
        };
        let response = super::navigation_button(ui, bar.more, button);
        if self.open.is_empty() {
            super::navigation_tooltip(&response, bar.rect, bar.edge, &bar.labels.more, None);
        }
        torno_ui_registry::publish_target("nav:more", response.rect);
        self.slot_menu(&response, None);
        if response.clicked() {
            self.toggle(MORE);
        }
        if selected {
            self.anchor = self.anchor_of(bar.more);
        }
    }

    /// A right click: Remove on a slot (its index in the stored list), and Customise, Hide and
    /// Reset on the bar.
    fn slot_menu(&mut self, response: &Response, slot: Option<usize>) {
        let labels = &self.bar.labels;
        super::navigation_context(response, |ui| {
            let mut item = |id: &str, label: &str, item: ContextItem| {
                let row = super::NavigationMenuRow::new(id, label, "").show(ui);
                torno_ui_registry::publish_target(&format!("nav:context:{id}"), row.rect);
                if row.clicked() {
                    self.action = Some(NavAction::Context(item));
                    ui.close();
                }
            };
            if let Some(index) = slot {
                item("remove", &labels.remove, ContextItem::Remove(index));
            } else {
                item("customise", &labels.customise, ContextItem::Customise);
                item("hide", &labels.hide, ContextItem::Hide);
                item("reset", &labels.reset, ContextItem::Reset);
            }
        });
    }

    /// The open menu, in an area of its own beside the bar. A press outside both, or Escape,
    /// closes it, unless that press was for a menu this one opened.
    fn open_menu(&mut self, ui: &Ui, id: egui::Id, menu: impl FnOnce(&str) -> Menu) {
        let ctx = ui.ctx();
        let nested = egui::Popup::is_any_open(ctx);
        let (pivot, at) = self.bar.edge.popup(self.anchor, super::NAV_POPUP_GAP);
        let area = Container::new(ctx, Surface::Popup).area(id).order(egui::Order::Foreground).pivot(pivot).fixed_pos(at);
        let popup = if self.open == MORE {
            area.show(ctx, |ui| super::navigation_menu(ui, super::NAV_MORE_WIDTH, |ui| self.folded(ui)))
        } else {
            let menu = menu(&self.open);
            if menu.entries.is_empty() {
                self.open.clear();
                return;
            }
            area.show(ctx, |ui| super::navigation_menu(ui, super::NAV_POPUP_WIDTH, |ui| self.entries(ui, &menu)))
        };
        let (escape, pressed) = ctx.input(|input| {
            let at = if input.pointer.any_pressed() { input.pointer.interact_pos() } else { None };
            (input.key_pressed(egui::Key::Escape), at)
        });
        let outside = pressed.is_some_and(|at| !popup.response.rect.contains(at) && !self.bar.rect.contains(at));
        if escape || (outside && !nested) {
            self.open.clear();
        }
    }

    /// The folded slots as rows. A menu slot opens its menu in place of this one.
    fn folded(&mut self, ui: &mut Ui) {
        let bar = self.bar;
        for slot in &bar.overflow {
            if slot.kind == NavigationKind::Separator {
                let line = ui.scope(super::navigation_menu_separator).response;
                publish(slot, line.rect);
                continue;
            }
            let mut row = super::NavigationMenuRow::new(slot.id, &slot.name, slot.icon);
            row.selected = slot.selected && slot.kind != NavigationKind::Action;
            row.submenu = slot.kind == NavigationKind::Menu;
            let response = row.show(ui);
            publish(slot, response.rect);
            self.slot_menu(&response, slot.removable());
            if response.clicked() {
                if slot.kind == NavigationKind::Menu {
                    self.open = slot.id.to_owned();
                } else {
                    self.action = Some(NavAction::Slot(slot.id.to_owned()));
                    self.open.clear();
                }
            }
        }
    }

    /// The rows of the open slot's menu.
    fn entries(&mut self, ui: &mut Ui, menu: &Menu) {
        let slot = self.open.clone();
        let mut picked = None;
        for entry in &menu.entries {
            match entry {
                MenuEntry::Heading(title) => super::navigation_menu_heading(ui, title),
                MenuEntry::Separator => super::navigation_menu_separator(ui),
                MenuEntry::Percent { value, label, target } => {
                    let mut percent = *value as f32 / 10.0;
                    let field = torno_ui_kit::number_field(ui, &mut percent, 5.0..=3200.0, 1.0, " %").backing_on_hover_text(label);
                    torno_ui_registry::publish_target(target, field.rect);
                    if field.changed() {
                        self.action = Some(NavAction::Percent { menu: slot.clone(), tenths: (percent * 10.0).round() as u32 });
                    }
                }
                MenuEntry::Row(row) => {
                    let response = menu_row(ui, row);
                    if row.submenu.is_empty() {
                        if response.clicked() {
                            picked = Some(row.id.clone());
                        }
                        continue;
                    }
                    super::navigation_submenu(ui, &response, |ui| {
                        for row in &row.submenu {
                            if menu_row(ui, row).clicked() {
                                picked = Some(row.id.clone());
                                ui.close();
                            }
                        }
                    });
                }
            }
        }
        if let Some(item) = picked {
            self.action = Some(NavAction::Item { menu: slot, item });
            if menu.close_on_pick {
                self.open.clear();
            }
        }
    }
}

impl SlotView<'_> {
    /// The index Remove removes; none for a slot the host added to the stored ones.
    fn removable(&self) -> Option<usize> {
        (self.index != usize::MAX).then_some(self.index)
    }
}

/// Name the slot's rect, on the bar or in More, for tests and the control channel.
fn publish(slot: &SlotView<'_>, rect: Rect) {
    torno_ui_registry::publish_target(&format!("nav:slot:{}", slot.id), rect);
    if let Some(alias) = slot.alias {
        torno_ui_registry::publish_handle(alias, rect.center());
    }
}

fn menu_row(ui: &mut Ui, row: &MenuRow) -> Response {
    let drawn = super::NavigationMenuRow {
        id: &row.id,
        label: &row.label,
        icon: &row.icon,
        selected: row.selected,
        enabled: row.enabled,
        detail: row.detail.as_deref(),
        submenu: !row.submenu.is_empty(),
    };
    let mut response = drawn.show(ui);
    if let Some(tip) = &row.tip {
        response = response.backing_on_hover_text(tip);
    }
    if !row.target.is_empty() {
        torno_ui_registry::publish_target(&row.target, response.rect);
    }
    response
}

/// Draw the live bar with its menus (`menu` gives a menu slot's rows by its id); what the user
/// chose, for the app to run.
pub fn show(ui: &mut Ui, bar: &Bar<'_>, menu: impl FnOnce(&str) -> Menu) -> Option<NavAction> {
    if !bar.rect.is_positive() {
        return None;
    }
    torno_ui_registry::publish_rect("nav:outer", bar.rect);
    let id = ui.scope_id().with("navigation_bar_menu");
    let open = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
    let awake = bar.active || !open.is_empty() || ui.rect_contains_pointer(bar.rect);
    let mut live = Live { bar, open, anchor: Rect::NOTHING, action: None };
    // Under the slots: a right click between them is for the bar.
    let background = ui.interact(bar.rect, id.with("background"), Sense::click());
    let mut opacity = super::navigation_opacity(bar.idle, awake);
    if bar.idle == NavigationIdle::Hide {
        // It fades in, and goes at once.
        opacity = ui.ctx().animate_value_with_time(id.with("opacity"), opacity, if awake { super::NAV_FADE_SECONDS } else { 0.0 });
    }
    ui.scope(|ui| {
        ui.set_opacity(opacity);
        live.slots(ui);
        live.more(ui);
    });
    live.slot_menu(&background, None);
    if !live.open.is_empty() && live.anchor.is_positive() {
        live.open_menu(ui, id.with("popup"), menu);
    }
    let Live { open, action, .. } = live;
    ui.data_mut(|data| data.insert_temp(id, open));
    action
}

#[cfg(test)]
#[path = "nav_bar_tests.rs"]
mod tests;
