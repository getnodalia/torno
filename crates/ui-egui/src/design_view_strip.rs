// SPDX-License-Identifier: MIT OR Apache-2.0
//! The shown design's views (Model, Sketch, Sheet, Render, Animation) as a row of NDL tabs under
//! the title bar. It appears only while the design has more than one view; a "+" opens another
//! (or copies the shown one, or brings back the last closed), a tab's menu renames, copies,
//! moves to a window or closes it, and the active view's × closes it.

use egui::{Sense, vec2};
use nodalia_theme::engineering::{self as eng, menu};

use crate::bar_layout::TabAction;
use crate::design_view_ui as actions;
use crate::ui_kit::{self, BackingTooltipExt as _, Container, Edge, Surface};
use crate::{SolveApp, documents};

/// The strip's height.
pub const HEIGHT: f32 = 30.0;
/// The width of the field a view is renamed in.
const RENAME_WIDTH: f32 = 140.0;

/// Whether the strip is shown: a design with several views, not Home.
pub fn shown(app: &SolveApp) -> bool {
    !app.home.open && !app.embedded && !app.embed_editor && app.docs.views.len() > 1
}

/// Draws the strip as a top panel and carries out what was chosen in it.
pub fn show(app: &mut SolveApp, ui: &mut egui::Ui) {
    if !shown(app) {
        return;
    }
    let dark = torno_theme::is_dark();
    let look = eng::Look::new(torno_theme::ndl::palette(dark));
    let t = torno_theme::Tokens::get();
    let frame = egui::Frame::NONE.fill(t.app_bar).inner_margin(egui::Margin::symmetric(8, 0));
    let mut chosen: Option<TabAction> = None;
    let mut rename_done: Option<(u64, Option<String>)> = None;
    let views: Vec<(u64, String, bool)> = app.docs.views.views().iter().map(|v| (v.id, v.name.clone(), v.id == app.docs.views.active().id)).collect();
    let panel = Container::new(ui.ctx(), Surface::ApplicationBar).edge("sc_view_strip", Edge::Top).exact_size(HEIGHT).show_separator_line(false);
    Container::new(ui.ctx(), Surface::ApplicationBar).show_edge(ui, panel, frame, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (place, (id, name, active)) in views.iter().enumerate() {
                // The tab whose name is being typed shows its field instead.
                if let Some(rename) = app.docs.view_rename.as_mut().filter(|r| r.view == *id) {
                    let field = ui.scope_id().with(("view_rename", *id));
                    let resp = ui
                        .allocate_ui(egui::vec2(RENAME_WIDTH, HEIGHT), |ui| {
                            ui_kit::bounded_cell_editor(ui, field, &mut rename.text, "", false, usize::MAX)
                        })
                        .inner;
                    if !rename.focused {
                        resp.request_focus();
                        rename.focused = true;
                    }
                    if resp.lost_focus() {
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        rename_done = Some((*id, enter.then(|| rename.text.clone())));
                    }
                    continue;
                }
                let resp = eng::ribbon_tab(ui, &look, name, *active);
                torno_ui_registry::publish_target(&format!("tab:view:{place}"), resp.rect);
                if resp.clicked() {
                    chosen = Some(TabAction::SelectView(place));
                }
                if resp.middle_clicked() {
                    chosen = Some(TabAction::CloseView(place));
                }
                Container::new(ui.ctx(), Surface::Popup).context_menu(&resp).show(|ui| {
                    menu::style(&look)(ui.style_mut());
                    for (row, label) in [
                        (actions::VIEW_RENAME, "Rename view"),
                        (actions::VIEW_DUPLICATE, "Duplicate view"),
                        (actions::VIEW_NEW_WINDOW, "Open in new window"),
                        (actions::VIEW_CLOSE, "Close view"),
                        (actions::VIEW_CLOSE_OTHERS, "Close other views"),
                        (actions::VIEW_CLOSE_RIGHT, "Close views to the right"),
                    ] {
                        if menu::item(ui, &look, &menu::Item::new(torno_ui_text::tr_label(label))).clicked() {
                            chosen = Some(TabAction::ViewMenu { view: place, id: row.to_string() });
                            ui.close();
                        }
                    }
                });
                if *active {
                    let close = icon_button(ui, "close", torno_ui_text::tr_label("Close view"), 22.0, 12.0, &look);
                    torno_ui_registry::publish_target(&format!("tab:view_close:{place}"), close.rect);
                    if close.clicked() {
                        chosen = Some(TabAction::CloseView(place));
                    }
                }
            }
            let plus = icon_button(ui, "plus", torno_ui_text::tr_label("Open as a view"), 26.0, 16.0, &look);
            torno_ui_registry::publish_target("tab:view_new", plus.rect);
            Container::new(ui.ctx(), Surface::Popup).menu(&plus).show(|ui| {
                menu::style(&look)(ui.style_mut());
                for (row, label) in [
                    ("plus.model", "Model"),
                    ("plus.sketch", "Sketch"),
                    ("plus.sheet", "Sheet"),
                    ("plus.render", "Render"),
                    ("plus.animation", "Animation"),
                    (actions::PLUS_DUPLICATE, "Duplicate this view"),
                    (actions::PLUS_REOPEN, "Reopen closed view"),
                ] {
                    if menu::item(ui, &look, &menu::Item::new(torno_ui_text::tr_label(label))).clicked() {
                        chosen = Some(TabAction::PlusMenu { id: row.to_string() });
                        ui.close();
                    }
                }
            });
        });
    });
    if let Some((id, name)) = rename_done {
        app.docs.view_rename = None;
        if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
            documents::view_rename(app, id, name.trim());
        }
    }
    if let Some(action) = chosen {
        actions::handle(app, action);
    }
}

/// A small icon button of the strip: a rounded hover fill and the icon in the text colour.
fn icon_button(ui: &mut egui::Ui, icon: &str, name: &str, side: f32, glyph: f32, look: &eng::Look) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let p = &look.palette;
    let rgba = nodalia_theme::for_egui::color;
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, rgba(p.control_bg_hover));
    }
    if let Some(shape) = nodalia_theme::icons::get(icon) {
        let r = egui::Rect::from_center_size(rect.center(), vec2(glyph, glyph));
        nodalia_theme::icons::suite::paint_color_tool(ui.painter(), r, shape, rgba(p.text_secondary), rgba(p.accent_default));
    }
    resp.backing_on_hover_text(name)
}
