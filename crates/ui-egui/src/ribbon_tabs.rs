// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ribbon's tab row: the workspaces as NDL tabs (`engineering::ribbon_tab`), a + button
//! after the last one, room for the command search and the app's own buttons after it.
//!
//! Ordinary tabs are NDL's: text, no box, the workspace's accent as the underline when selected.
//! A contextual tab (the sketch being edited) is the one pill, so the context stays visible.

use crate::ui_kit::{self, BackingTooltipExt as _};
use egui::{Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};
use nodalia_theme::Rgba;
use nodalia_theme::engineering as eng;
use torno_theme::{TabAccent, Tokens};

/// The row's height.
pub const HEIGHT: f32 = 32.0;
/// The room around the row's content, so the search field and the first tab share their edges.
const INSET: f32 = 1.0;

/// Where the row publishes its parts: each prefix is followed by a tab's id (or alias) or an
/// action's id.
#[derive(Clone, Copy, Debug)]
pub struct Handles<'a> {
    /// A tab's rect as a target, and the centre of each of its aliases.
    pub tab: &'a str,
    /// A tab's rect.
    pub tab_rect: &'a str,
    /// The + button.
    pub add: &'a str,
    /// Each action button after the search field.
    pub action: &'a str,
}

/// One tab.
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a> {
    pub id: &'a str,
    /// Its label, already translated.
    pub label: &'a str,
    pub accent: TabAccent,
    /// It stands for what is being edited: drawn as a pill, loudest when selected.
    pub contextual: bool,
    /// Other names it is published under (tabs it took over).
    pub aliases: &'a [&'a str],
}

/// A button after the search field; `ready` says why it cannot run now.
#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub ready: Result<(), &'a str>,
}

/// The row as the app describes it this frame.
pub struct Row<'a> {
    pub tabs: Vec<Tab<'a>>,
    pub active: &'a str,
    /// The + button after the last tab, with its hover text (None: no button).
    pub add: Option<&'a str>,
    /// Whether the app's menu is open from this rect now: the + button then shows held.
    pub menu_open_from: &'a dyn Fn(Rect) -> bool,
    /// Room kept at the right for the search field (0: the field is elsewhere).
    pub search_width: f32,
    pub buttons: Vec<Button<'a>>,
    /// The row's bottom edge as a 2 px line in this colour (a contextual tab is selected), or
    /// the quiet hairline.
    pub underline: Option<Color32>,
    pub handles: Handles<'a>,
}

/// What the user chose this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Tab `index` was clicked; `already`: it was the selected one.
    Select { index: usize, already: bool },
    /// A tab's menu, at `at`.
    Menu { at: Pos2 },
    /// The + button, at `rect`.
    Add { rect: Rect },
    /// A button after the search field.
    Run { id: String },
}

/// The row drawn: what was chosen, and where the search field goes.
pub struct Out {
    pub actions: Vec<Action>,
    pub search: Rect,
}

fn handle(prefix: &str, key: &str) -> String {
    format!("{prefix}{key}")
}

fn rgba(c: Color32) -> Rgba {
    Rgba { r: c.r(), g: c.g(), b: c.b(), a: c.a() }
}

fn label_width(ui: &egui::Ui, text: &str) -> f32 {
    let t = Tokens::get();
    ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(t.font_button), t.text).size().x + 24.0
}

/// A tab's look: NDL's palette with this workspace's accent as the underline and selected ink.
fn look_for(accent: TabAccent) -> eng::Look {
    let mut palette = torno_theme::ndl::palette(torno_theme::is_dark());
    palette.accent_default = rgba(accent.color);
    palette.accent_text = palette.text_primary;
    eng::Look::new(palette)
}

/// Draws the row in `row`: the tabs (scrolled sideways when they do not fit), the + button, room
/// for the search field and the buttons after it.
pub fn show(ui: &mut egui::Ui, data: &Row, row: Rect) -> Out {
    let t = Tokens::get();
    let h = &data.handles;
    let height = HEIGHT - 2.0 * INSET;
    let widths: Vec<f32> = data.tabs.iter().map(|tab| label_width(ui, tab.label)).collect();
    let add_size = height - 2.0;
    let tabs_width: f32 = widths.iter().sum::<f32>()
        + data.tabs.len().saturating_sub(1) as f32 * 2.0
        + data.tabs.iter().filter(|tab| tab.contextual).count() as f32 * 6.0
        + if data.add.is_some() { 2.0 + add_size } else { 0.0 };
    let button_widths: Vec<f32> = data.buttons.iter().map(|b| label_width(ui, b.label)).collect();
    let buttons_width = if data.buttons.is_empty() { 0.0 } else { button_widths.iter().sum::<f32>() + 2.0 * t.space_2 };
    let search = Rect::from_min_size(pos2(row.right() - data.search_width - 4.0 - buttons_width, row.top() + INSET), vec2(data.search_width, height));
    let mut actions = Vec::new();
    let mut x = search.right() + t.space_2;
    for (b, width) in data.buttons.iter().zip(button_widths) {
        let rect = Rect::from_min_size(pos2(x, row.top() + INSET), vec2(width, height));
        let response = ui_kit::button_at(ui, b.id, rect, b.label, ui_kit::Button::Enabled(b.ready.is_ok()));
        torno_ui_registry::publish_target(&handle(h.action, b.id), response.rect);
        if response.clicked() {
            actions.push(Action::Run { id: b.id.to_string() });
        }
        if let Err(reason) = b.ready {
            response.backing_on_disabled_hover_text(reason);
        }
        x += width + t.space_2;
    }
    // The selected tab is scrolled into view when it or the row's width changes.
    let changed = ui.ctx().data_mut(|d| {
        let id = ui.scope_id().with("visible_tab");
        let state = (data.active.to_string(), row.width());
        let changed = d.get_temp::<(String, f32)>(id) != Some(state.clone());
        d.insert_temp(id, state);
        changed
    });
    let end = if data.search_width > 0.0 { search.left() - 6.0 } else { row.right() - 4.0 };
    let span = Rect::from_min_max(row.left_top() + vec2(4.0, 0.0), pos2(end.max(row.left() + 4.0), row.bottom()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(span), |ui| {
        ui.set_clip_rect(span);
        // A plain mouse wheel scrolls the tabs sideways.
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal()
            .id_salt("ribbon_tabs")
            .animated(false)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let (all, _) = ui.allocate_exact_size(vec2(tabs_width, HEIGHT), Sense::hover());
                let mut x = all.left();
                for (index, (tab, width)) in data.tabs.iter().zip(widths).enumerate() {
                    if tab.contextual {
                        x += 6.0;
                    }
                    let tr = Rect::from_min_size(pos2(x, all.top() + INSET), vec2(width, height));
                    let active = data.active == tab.id;
                    if active && changed {
                        ui.scroll_to_rect(tr, Some(egui::Align::Center));
                    }
                    let response = if tab.contextual {
                        contextual_tab(ui, tr, tab, active)
                    } else {
                        let look = look_for(tab.accent);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(tr).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                            ui.set_clip_rect(tr.expand(1.0));
                            let r = eng::ribbon_tab(ui, &look, tab.label, active);
                            ui.interact(tr, ui.scope_id().with(("tab", tab.id)), Sense::click()) | r
                        })
                        .inner
                    };
                    if ui.clip_rect().contains(tr.center()) {
                        torno_ui_registry::publish_target(&handle(h.tab, tab.id), tr);
                        torno_ui_registry::publish_rect(&handle(h.tab_rect, tab.id), tr);
                        for alias in tab.aliases {
                            torno_ui_registry::publish_handle(&handle(h.tab, alias), tr.center());
                        }
                    }
                    if response.clicked() {
                        actions.push(Action::Select { index, already: active });
                    }
                    if response.secondary_clicked() {
                        actions.push(Action::Menu { at: response.interact_pointer_pos().unwrap_or(tr.left_bottom()) });
                    }
                    x += width + 2.0;
                }
                if let Some(tip) = data.add {
                    let pr = Rect::from_min_size(pos2(x, all.top() + INSET + 1.0), vec2(add_size, add_size));
                    if (data.menu_open_from)(pr) && !ui.rect_contains_pointer(pr) {
                        ui.painter().rect_filled(pr, t.control_radius, t.hover);
                    }
                    let response = ui_kit::quiet_icon_button_at(ui, pr, "plus", tip);
                    if ui.clip_rect().contains(pr.center()) {
                        torno_ui_registry::publish_target(h.add, pr);
                    }
                    if response.clicked() {
                        // A click leaves no keyboard focus here, so single-key shortcuts still work.
                        response.surrender_focus();
                        actions.push(Action::Add { rect: pr });
                    }
                }
            });
    });
    let p = torno_theme::ndl::palette(torno_theme::is_dark());
    let (from, to) = (row.left_bottom() - vec2(0.0, 1.0), row.right_bottom() - vec2(0.0, 1.0));
    let stroke = match data.underline {
        Some(color) => Stroke::new(2.0, color),
        None => Stroke::new(1.0, nodalia_theme::for_egui::color(p.border_subtle)),
    };
    ui.painter().line_segment([from, to], stroke);
    Out { actions, search }
}

/// How the contextual tab is painted: its fill, its label colour and an outline
/// (`Color32::TRANSPARENT` for none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub fill: Color32,
    pub ink: Color32,
    pub outline: Color32,
}

/// The contextual tab is the loudest tab when selected: the solid accent pill. Unselected it is
/// quiet with its accent as an outline, so it marks the context without outshining the selected
/// tab.
pub fn style(t: &Tokens, accent: TabAccent, active: bool, hovered: bool) -> Style {
    if active {
        Style { fill: accent.color, ink: accent.on_fill(t), outline: Color32::TRANSPARENT }
    } else {
        Style { fill: if hovered { t.hover } else { Color32::TRANSPARENT }, ink: t.text, outline: accent.color }
    }
}

/// The contextual tab: the accent pill when selected, an accent outline when not.
fn contextual_tab(ui: &mut egui::Ui, rect: Rect, tab: &Tab, active: bool) -> egui::Response {
    let t = Tokens::get();
    let response = ui.interact(rect, ui.scope_id().with(("tab", tab.id)), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, true, tab.label));
    let Style { fill, ink, outline } = style(&t, tab.accent, active, response.hovered());
    let corner = t.control_radius.saturating_sub(1);
    ui.painter().rect(rect, corner, fill, Stroke::new(1.0, outline), egui::StrokeKind::Inside);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, tab.label, egui::FontId::proportional(t.font_button), ink);
    response
}

#[cfg(test)]
#[path = "ribbon_tabs_tests.rs"]
mod tests;
