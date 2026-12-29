// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation rail (wide two-island layout) and folded section dropdown (narrow layout).

use egui::{Frame, Margin, Painter, Rect, Ui};
use nodalia_theme::{icons as ndl_icons, office};
use torno_theme::ndl;

use super::{Back, Kit, RailEntry, RailItem};
use crate::{Icon, Menu, MenuItem, dropdown_menu};

struct Sorted<'a, A> {
    top: Vec<Vec<RailEntry<'a, A>>>,
    foot: Vec<RailEntry<'a, A>>,
}

fn sort<'a, A>(rail: Vec<RailItem<'a, A>>) -> Sorted<'a, A> {
    let mut groups: Vec<Vec<RailEntry<'a, A>>> = vec![Vec::new()];
    let mut saw_separator = false;
    for item in rail {
        match item {
            RailItem::Entry(entry) if entry.enabled => {
                if let Some(current) = groups.last_mut() {
                    current.push(entry);
                }
            }
            RailItem::Entry(_) => {}
            RailItem::Separator => {
                saw_separator = true;
                groups.push(Vec::new());
            }
        }
    }

    let foot = if saw_separator { groups.pop().unwrap_or_default() } else { Vec::new() };
    let top = groups.into_iter().filter(|g| !g.is_empty()).collect();
    Sorted { top, foot }
}

fn back_label<A>(back: Option<&Back<'_, A>>) -> String {
    back.map_or_else(String::new, |b| b.template.replace("{name}", &b.document))
}

pub(super) fn island<A>(ui: &mut Ui, kit: &Kit<'_>, back: Option<Back<'_, A>>, rail: Vec<RailItem<'_, A>>, body: impl FnOnce(&mut Ui)) -> Option<A> {
    let sorted = sort(rail);
    let back_text = back_label(back.as_ref());
    let back_id = format!("{}:back", kit.id);

    let mut top_entries = Vec::new();
    for (group_idx, group) in sorted.top.iter().enumerate() {
        if group_idx > 0 {
            top_entries.push(office::Entry::Separator);
        }
        for entry in group {
            top_entries.push(office::Entry::item(entry.id.as_ref(), entry.label.as_ref(), entry.icon));
        }
    }
    let bottom_entries: Vec<office::Entry<'_>> =
        sorted.foot.iter().map(|entry| office::Entry::item(entry.id.as_ref(), entry.label.as_ref(), entry.icon)).collect();

    let selected = sorted.top.iter().flatten().chain(sorted.foot.iter()).find(|e| e.selected).map(|e| e.id.as_ref());

    let nav = office::Nav { back: &back_text, top: top_entries, bottom: bottom_entries, selected };
    let picked = office::file_view_with(
        ui,
        &kit.home,
        &nav,
        |id, response| {
            let published = if id == office::BACK { back_id.as_str() } else { id };
            kit.publish(published, response, 10.0);
        },
        body,
    );

    let picked = picked?;
    if picked == office::BACK {
        return back.map(|b| b.chosen);
    }
    sorted.top.into_iter().flatten().chain(sorted.foot).find(|e| e.id.as_ref() == picked).map(|e| e.chosen)
}

pub(super) fn drop_down<A>(ui: &mut Ui, kit: &Kit<'_>, name: &str, back: Option<Back<'_, A>>, rail: Vec<RailItem<'_, A>>) -> Option<A> {
    let sorted = sort(rail);
    let back_text = back_label(back.as_ref());
    let back_id = format!("{}:back", kit.id);
    let primary = ndl::c(kit.look.palette.text_primary);
    let accent = ndl::c(kit.look.palette.accent_default);

    let mut chosen_back = false;
    let mut chosen_entry: Option<String> = None;

    let draw_item = |ui: &mut Ui, id: &str, label: &str, icon_name: &str, shortcut: &str, current: bool| -> bool {
        let glyph = ndl_icons::get(icon_name);
        let paint = |painter: &Painter, rect: Rect, opacity: f32| {
            if let Some(icon) = glyph {
                ndl_icons::suite::paint_tool(painter, rect, icon, primary.gamma_multiply(opacity), accent);
            }
        };
        let mut row = MenuItem::new(id, label, Icon::Paint(&paint));
        row.shortcut = shortcut;
        row.highlighted = current;
        let response = row.show(ui);
        kit.publish(id, &response, 8.0);
        if response.clicked() {
            ui.close();
            true
        } else {
            false
        }
    };

    let mut groups: Vec<&[RailEntry<'_, A>]> = sorted.top.iter().map(Vec::as_slice).collect();
    if !sorted.foot.is_empty() {
        groups.push(sorted.foot.as_slice());
    }

    Frame::NONE.inner_margin(Margin::same(office::GAP as i8)).show(ui, |ui| {
        dropdown_menu(ui, format!("{}_navigation", kit.id), name, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let has_back = back.is_some();
            if let Some(ref b) = back
                && draw_item(ui, &back_id, &back_text, "arrow-left", &b.shortcut, false)
            {
                chosen_back = true;
            }
            for (group_idx, group) in groups.iter().enumerate() {
                if (has_back && group_idx == 0) || group_idx > 0 {
                    Menu::separator(ui);
                }
                for entry in *group {
                    if draw_item(ui, &entry.id, &entry.label, entry.icon, &entry.shortcut, entry.selected) {
                        chosen_entry = Some(entry.id.as_ref().to_owned());
                    }
                }
            }
        });
    });

    if chosen_back {
        return back.map(|b| b.chosen);
    }
    let picked = chosen_entry?;
    sorted.top.into_iter().flatten().chain(sorted.foot).find(|e| e.id.as_ref() == picked).map(|e| e.chosen)
}
