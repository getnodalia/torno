// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation rail (wide two-island layout) and folded section dropdown (narrow layout).

use egui::{Frame, Margin, Painter, Rect, Ui};
use nodalia_theme::engineering::{home, layout};
use nodalia_theme::icons as ndl_icons;
use torno_theme::ndl;

use super::{Back, Kit, RailItem};
use crate::{Icon, Menu, MenuItem, dropdown_menu};

/// The rail's lines with no entry that cannot be used, and where its foot starts: after the last
/// separator.
fn sort<A>(rail: Vec<RailItem<'_, A>>) -> (Vec<RailItem<'_, A>>, usize) {
    let mut lines: Vec<RailItem<'_, A>> = Vec::with_capacity(rail.len());
    for item in rail {
        let kept = match &item {
            RailItem::Entry(entry) => entry.enabled,
            // Nothing is told apart by a rule at an end, or by two.
            RailItem::Separator => !matches!(lines.last(), None | Some(RailItem::Separator)),
            RailItem::Heading(_) | RailItem::App(_) => true,
        };
        if kept {
            lines.push(item);
        }
    }
    let foot = lines.iter().rposition(|item| matches!(item, RailItem::Separator)).map_or(lines.len(), |at| at + 1);
    (lines, foot)
}

fn face<'a, A>(item: &'a RailItem<'_, A>) -> home::Nav<'a> {
    match item {
        RailItem::Entry(entry) => home::Nav::Item { id: &entry.id, label: &entry.label, icon: entry.icon, count: "" },
        RailItem::Heading(words) => home::Nav::Heading(words),
        RailItem::App(app) => home::Nav::App { id: &app.id, name: &app.name, icon: app.icon },
        RailItem::Separator => home::Nav::Rule,
    }
}

/// The value of the line `id` names.
fn chosen<A>(lines: Vec<RailItem<'_, A>>, id: &str) -> Option<A> {
    lines.into_iter().find_map(|item| match item {
        RailItem::Entry(entry) if entry.id == id => Some(entry.chosen),
        RailItem::App(app) if app.id == id => Some(app.chosen),
        _ => None,
    })
}

fn back_label<A>(back: Option<&Back<'_, A>>) -> String {
    back.map_or_else(String::new, |b| b.template.replace("{name}", &b.document))
}

pub(super) fn island<A>(ui: &mut Ui, kit: &Kit<'_>, back: Option<Back<'_, A>>, rail: Vec<RailItem<'_, A>>, body: impl FnOnce(&mut Ui)) -> Option<A> {
    let (lines, foot) = sort(rail);
    let back_text = back_label(back.as_ref());
    let back_id = format!("{}:back", kit.id);

    let mut nav = Vec::with_capacity(lines.len() + 2);
    if back.is_some() {
        nav.push(home::Nav::Item { id: &back_id, label: &back_text, icon: "arrow-left", count: "" });
        nav.push(home::Nav::Rule);
    }
    let (upper, lower) = lines.split_at(foot);
    // The room between the two tells them apart, not the rule.
    let upper = if lower.is_empty() { upper } else { upper.split_last().map_or(upper, |(_, rest)| rest) };
    nav.extend(upper.iter().map(face));
    let foot: Vec<home::Nav<'_>> = lower.iter().map(face).collect();
    let selected = lines.iter().find_map(|item| match item {
        RailItem::Entry(entry) if entry.selected => Some(entry.id.as_ref()),
        _ => None,
    });

    let picked = home::show(ui, &kit.look, &nav, &foot, selected, |id, response| kit.publish(id, response, layout::ROW_RADIUS), body)?;
    if picked == back_id { back.map(|b| b.chosen) } else { chosen(lines, &picked) }
}

pub(super) fn drop_down<A>(ui: &mut Ui, kit: &Kit<'_>, name: &str, back: Option<Back<'_, A>>, rail: Vec<RailItem<'_, A>>) -> Option<A> {
    let (lines, _) = sort(rail);
    let back_text = back_label(back.as_ref());
    let back_id = format!("{}:back", kit.id);
    let primary = ndl::c(kit.look.palette.text_primary);

    let mut picked: Option<String> = None;
    let mut draw_item = |ui: &mut Ui, id: &str, label: &str, icon: Icon<'_>, shortcut: &str, current: bool| {
        let mut row = MenuItem::new(id, label, icon);
        row.shortcut = shortcut;
        row.highlighted = current;
        let response = row.show(ui);
        kit.publish(id, &response, 8.0);
        if response.clicked() {
            ui.close();
            picked = Some(id.to_owned());
        }
    };
    let outline = |name: &str| {
        let glyph = ndl_icons::get(name);
        move |painter: &Painter, rect: Rect, opacity: f32| {
            if let Some(icon) = glyph {
                ndl_icons::paint(painter, rect, icon, ndl_icons::Style::regular(primary.gamma_multiply(opacity)));
            }
        }
    };

    Frame::NONE.inner_margin(Margin::same(layout::GAP as i8)).show(ui, |ui| {
        dropdown_menu(ui, format!("{}_navigation", kit.id), name, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(ref b) = back {
                draw_item(ui, &back_id, &back_text, Icon::Paint(&outline("arrow-left")), &b.shortcut, false);
                Menu::separator(ui);
            }
            for item in &lines {
                match item {
                    RailItem::Entry(entry) => {
                        draw_item(ui, &entry.id, &entry.label, Icon::Paint(&outline(entry.icon)), &entry.shortcut, entry.selected);
                    }
                    RailItem::App(app) => draw_item(ui, &app.id, &app.name, app.icon.map_or(Icon::Kit(""), Icon::Texture), "", false),
                    RailItem::Heading(_) => {}
                    RailItem::Separator => Menu::separator(ui),
                }
            }
        });
    });

    let picked = picked?;
    if picked == back_id { back.map(|b| b.chosen) } else { chosen(lines, &picked) }
}
