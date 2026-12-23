//! The page's sections: an island of rows, or a drop-down where there is no room for one.
use super::{Back, Kit, RailEntry, RailItem};
use crate::{Icon, MenuItem};
use egui::{Rect, Ui};
use nodalia_theme::office;

/// The rail, split where the island splits it.
pub(super) struct Entries<'a, A> {
    /// Groups from the top, a rule between each.
    top: Vec<Vec<RailEntry<'a, A>>>,
    foot: Vec<RailEntry<'a, A>>,
}

impl<'a, A> Entries<'a, A> {
    fn groups(&self) -> impl Iterator<Item = &Vec<RailEntry<'a, A>>> {
        self.top.iter().chain(std::iter::once(&self.foot)).filter(|group| !group.is_empty())
    }

    fn take(self, id: &str) -> Option<A> {
        self.top.into_iter().flatten().chain(self.foot).find(|entry| entry.id == id).map(|entry| entry.chosen)
    }
}

/// Groups the entries that can be used. What follows the last separator belongs at the foot.
pub(super) fn sort<A>(rail: Vec<RailItem<'_, A>>) -> Entries<'_, A> {
    let mut groups = vec![Vec::new()];
    for item in rail {
        match item {
            RailItem::Separator => groups.push(Vec::new()),
            RailItem::Entry(entry) if entry.enabled => {
                if let Some(group) = groups.last_mut() {
                    group.push(entry);
                }
            }
            RailItem::Entry(_) => {}
        }
    }
    let foot = if groups.len() > 1 { groups.pop() } else { None };
    groups.retain(|group| !group.is_empty());
    Entries { top: groups, foot: foot.unwrap_or_default() }
}

fn back_words<A>(back: Option<&Back<'_, A>>) -> String {
    back.map(|back| back.template.replace("{name}", &back.document)).unwrap_or_default()
}

/// The two islands: the sections, and `read` beside them.
pub(super) fn island<A>(ui: &mut Ui, kit: &Kit<'_>, back: Option<Back<'_, A>>, entries: Entries<'_, A>, read: impl FnOnce(&mut Ui)) -> Option<A> {
    let words = back_words(back.as_ref());
    let mut selected = None;
    let mut top = Vec::new();
    for (index, group) in entries.top.iter().enumerate() {
        if index > 0 {
            top.push(office::Entry::Separator);
        }
        top.extend(group.iter().map(row));
    }
    for entry in entries.groups().flatten().filter(|entry| entry.selected) {
        selected = Some(entry.id.as_ref());
    }
    // An empty `back` draws no row: at launch there is no design to return to.
    let nav = office::Nav { back: &words, top, bottom: entries.foot.iter().map(row).collect(), selected };
    let back_id = back_id(kit);
    let mut rows = Vec::new();
    let picked = office::file_view_with(ui, &kit.home, &nav, |id, response| rows.push((id.to_owned(), response.clone())), read);
    for (id, response) in &rows {
        kit.publish(ui, if id == office::BACK { &back_id } else { id }, response, 10.0);
    }
    let picked = picked?;
    if picked == office::BACK { back.map(|back| back.chosen) } else { entries.take(&picked) }
}

fn row<'a, A>(entry: &'a RailEntry<'_, A>) -> office::Entry<'a> {
    office::Entry::item(&entry.id, &entry.label, entry.icon)
}

fn back_id(kit: &Kit<'_>) -> String {
    format!("{}:back", kit.id)
}

/// The same rows as a menu, under a button across the top of the window.
pub(super) fn drop_down<A>(ui: &mut Ui, kit: &Kit<'_>, name: &str, back: Option<Back<'_, A>>, entries: Entries<'_, A>) -> Option<A> {
    let words = back_words(back.as_ref());
    let back_id = back_id(kit);
    let mut picked = None;
    let menu = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if let Some(back) = &back
            && choice(ui, kit, (&back_id, &words, "arrow-left", &back.shortcut), false)
        {
            picked = Some(None);
        }
        for (index, group) in entries.groups().enumerate() {
            if index > 0 || back.is_some() {
                crate::Menu::separator(ui);
            }
            for entry in group {
                if choice(ui, kit, (&entry.id, &entry.label, entry.icon, &entry.shortcut), entry.selected) {
                    picked = Some(Some(entry.id.to_string()));
                }
            }
        }
    };
    let gap = office::GAP;
    egui::Frame::NONE.inner_margin(egui::Margin::same(gap as i8)).show(ui, |ui| {
        crate::dropdown_menu(ui, format!("{}_navigation", kit.id).as_str(), name, menu);
    });
    match picked? {
        None => back.map(|back| back.chosen),
        Some(id) => entries.take(&id),
    }
}

fn choice(ui: &mut Ui, kit: &Kit<'_>, (id, label, icon, shortcut): (&str, &str, &str, &str), current: bool) -> bool {
    let draw = |painter: &egui::Painter, rect: Rect, opacity: f32| {
        super::paint_icon(kit, painter, rect, icon, kit.ink(|p| p.text_primary).gamma_multiply(opacity));
    };
    let mut row = MenuItem::new(id, label, Icon::Paint(&draw));
    row.shortcut = shortcut;
    row.highlighted = current;
    let response = row.show(ui);
    kit.publish(ui, id, &response, 8.0);
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}
