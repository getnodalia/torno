// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a person does to an open design's tab in the title bar beyond a click: double-click to
//! rename it in place, middle-click or the context menu to close it. The bar is NDL's
//! (`engineering::title_bar_with`); this lays those gestures over the rectangles it reports.

use crate::SolveApp;
use crate::ui_kit::{Container, Surface};
use egui::{Id, Key, Rect, Sense, vec2};
use nodalia_theme::engineering::{TitleAction, menu};
use torno_theme::Tokens;

/// The longest name a design takes (as `component.rename` accepts).
const MAX_NAME: usize = 128;

/// Publishes the tabs' handles and gives each its gestures. `targets` are the title bar's.
pub fn show(app: &mut SolveApp, ui: &mut egui::Ui, targets: &[(TitleAction, Rect)]) {
    let closes: Vec<(usize, Rect)> =
        targets.iter().filter_map(|(a, r)| if let TitleAction::CloseDocument(i) = a { Some((*i, *r)) } else { None }).collect();
    let count = targets.iter().filter(|(a, _)| matches!(a, TitleAction::Document(_))).count();
    let info = crate::documents::tabs_info(app);
    let mut chosen: Option<Chosen> = None;
    for (action, rect) in targets {
        let TitleAction::Document(i) = *action else { continue };
        torno_ui_registry::publish_target(&format!("tab:design:{i}"), *rect);
        // The gestures cover the tab but not its × button, which keeps its own click.
        let mut area = *rect;
        if let Some((_, close)) = closes.iter().find(|(k, _)| *k == i) {
            torno_ui_registry::publish_target(&format!("tab:close:{i}"), *close);
            area.set_right(close.left());
        }
        let resp = ui.interact(area, ui.scope_id().with(("design_tab", i)), Sense::click());
        // A middle click closes the tab, over its × as well.
        let middle = ui.input(|input| {
            input.pointer.button_clicked(egui::PointerButton::Middle) && input.pointer.interact_pos().is_some_and(|at| rect.contains(at))
        });
        if resp.clicked() && !resp.double_clicked() {
            chosen = Some(Chosen::Switch(i));
        }
        if middle {
            chosen = Some(Chosen::Close(i));
        }
        if resp.double_clicked() && app.preferences.tab_double_click_renames {
            if let Some((name, _)) = info.get(i) {
                chosen = Some(Chosen::Rename(i, name.clone(), *rect));
            }
        }
        Container::new(ui.ctx(), Surface::Popup).context_menu(&resp).show(|ui| {
            let look = crate::file_menu::look();
            menu::style(&look)(ui.style_mut());
            for (id, label, shortcut, needs_others) in [
                ("ui.closeTab", "Close", "Ctrl+W", false),
                ("ui.closeOtherTabs", "Close Other Tabs", "", true),
                ("ui.closeAllTabs", "Close All Tabs", "", false),
            ] {
                let row =
                    menu::item(ui, &look, &menu::Item::new(torno_ui_text::tr_label(label)).shortcut(shortcut).enabled(!needs_others || count > 1));
                torno_ui_registry::publish_target(&format!("tab_menu:{id}"), row.rect);
                if row.clicked() {
                    chosen = Some(Chosen::Menu(i, id));
                    ui.close();
                }
            }
        });
    }
    match chosen {
        Some(Chosen::Switch(i)) => crate::documents::switch(app, i),
        Some(Chosen::Close(i)) => crate::documents::close(app, i, false),
        Some(Chosen::Rename(i, name, rect)) => {
            crate::documents::switch(app, i);
            crate::documents::start_tab_rename(app, &name, rect);
        }
        Some(Chosen::Menu(i, "ui.closeTab")) => crate::documents::close(app, i, false),
        Some(Chosen::Menu(i, "ui.closeOtherTabs")) => crate::documents::close_many(app, (0..count).filter(|k| *k != i).collect()),
        Some(Chosen::Menu(_, _)) => crate::documents::close_many(app, (0..count).collect()),
        None => {}
    }
    rename_field(app, ui, targets, &info);
}

enum Chosen {
    Switch(usize),
    Close(usize),
    Rename(usize, String, Rect),
    Menu(usize, &'static str),
}

/// The field a design is renamed in, over the selected tab: Enter or a click elsewhere keeps the
/// name, Escape gives it up, and a refused name keeps the field open with the name selected.
fn rename_field(app: &mut SolveApp, ui: &mut egui::Ui, targets: &[(TitleAction, Rect)], info: &[(String, bool)]) {
    // Only the tab's own rename is taken: the browser's and the history's stay where they are.
    let session = app.session.uid;
    let Some(mut editing) =
        app.menu.rename.take_if(|r| r.session == session && r.inline && matches!(r.what, crate::context_menu::RenameWhat::Component(0)))
    else {
        return;
    };
    let selected = app.docs.active.min(info.len().saturating_sub(1));
    let Some(tab) = targets.iter().find_map(|(a, r)| (*a == TitleAction::Document(selected)).then_some(*r)) else {
        return;
    };
    let id = Id::unique("design_tab_rename");
    let width = ui
        .painter()
        .layout_no_wrap(editing.text.clone(), egui::FontId::proportional(Tokens::get().font_heading), egui::Color32::PLACEHOLDER)
        .size()
        .x
        + 28.0;
    let rect = Rect::from_min_size(tab.min, vec2(width.max(tab.width()), tab.height())).shrink2(vec2(4.0, 5.0));
    let out = ui.put(rect, |ui: &mut egui::Ui| crate::ui_kit::bounded_cell_editor(ui, id, &mut editing.text, "", false, MAX_NAME));
    torno_ui_registry::publish_rect("tab:rename", out.rect);
    if !editing.focused {
        out.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(editing.text.chars().count()),
            )));
            state.store(ui.ctx(), id);
        }
        editing.focused = true;
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if escape {
        return;
    }
    if enter || (out.lost_focus() && editing.focused) {
        let unchanged = info.get(selected).is_some_and(|(shown, _)| editing.text.trim() == shown.trim());
        if unchanged || editing.text.trim().is_empty() {
            return;
        }
        if crate::context_menu::commit_rename(app, &editing).is_err() {
            editing.focused = false;
            app.menu.rename = Some(editing);
        }
        return;
    }
    app.menu.rename = Some(editing);
}
