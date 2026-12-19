// SPDX-License-Identifier: MIT OR Apache-2.0
//! The workspace switcher at the ribbon's left end: the workspace's icon and name over a caption
//! with a chevron (one line while the ribbon is folded, the stage bar's own look in a staged
//! workspace). It is a quiet rounded tile in NDL's palette; the icon alone carries the colour.

use crate::ui_kit::{BackingTooltipExt as _, ribbon_paint};
use egui::{Color32, Rect, Sense, pos2, vec2};
use nodalia_theme::Rgba;
use nodalia_theme::engineering as eng;

/// What the switcher shows this frame.
pub struct Switcher<'a> {
    pub name: &'a str,
    pub caption: &'a str,
    /// A kit icon name.
    pub icon: &'a str,
    pub tip: &'a str,
    /// Its menu is open: drawn held.
    pub open: bool,
    /// On a floating card (rounder).
    pub floating: bool,
    /// The ribbon shows button labels (a taller switcher).
    pub labels: bool,
    /// The ribbon is folded to its tab row.
    pub folded: bool,
    /// The staged workspace's look.
    pub stage: bool,
    /// Its rect, and its rect as a target.
    pub handle_rect: &'a str,
    pub handle_target: &'a str,
}

fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Draws the switcher in `ws`; returns whether it was clicked (the app opens its workspace menu
/// from `ws`).
pub fn show(ui: &mut egui::Ui, data: &Switcher, ws: Rect) -> bool {
    let look = eng::Look::new(torno_theme::ndl::palette(torno_theme::is_dark()));
    let p = &look.palette;
    let (text, dim) = (color(p.text_primary), color(p.text_secondary));
    let painter = ui.painter().clone();
    let resp = ui.interact(ws, ui.scope_id().with("workspace_switcher"), Sense::click());
    let held = resp.hovered() || data.open;
    // Docked and unfolded, the switcher is an inset rounded tile with the accent's wash while its
    // menu is open; folded, staged or floating it keeps the flat look of those bars.
    let tile = !data.floating && !data.stage && !data.folded;
    let radius = if data.floating { 12 } else { 0 };
    if tile {
        let body = ws.shrink2(vec2(7.0, 8.0));
        let fill = if data.open {
            color(p.accent_subtle)
        } else if held {
            color(p.accent_subtle)
        } else {
            color(p.accent_subtle).gamma_multiply(0.5)
        };
        painter.rect_filled(body, eng::layout::ROW_RADIUS + 3.0, fill);
    } else if held {
        painter.rect_filled(ws, radius, color(p.control_bg_hover));
    } else if data.floating {
        painter.rect_filled(ws.shrink(2.0), radius, color(p.control_bg_hover).gamma_multiply(0.4));
    }
    if !data.floating && !tile {
        painter.line_segment([ws.right_top(), ws.right_bottom()], egui::Stroke::new(1.0, color(p.border_subtle)));
    }
    let size = 13.0;
    let caption_room = (ws.width() - 28.0).max(0.0);
    let galley = |ui: &egui::Ui, s: &str, size: f32, ink: Color32| {
        egui::WidgetText::from(egui::RichText::new(s).size(size).color(ink)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            caption_room,
            egui::TextStyle::Button,
        )
    };
    if data.stage {
        crate::ui_kit::StageBar::workspace(ui, ws, data.icon, data.name, data.caption);
    } else if data.folded {
        // Folded to the tab row: the workspace's name and its arrow, on one line.
        let g = galley(ui, data.name, size, text);
        let w = g.size().x;
        ribbon_paint::galley_at(ui, pos2(ws.center().x - 6.0, ws.center().y + 1.0), g, text);
        ribbon_paint::dropdown_arrow(&painter, pos2(ws.center().x - 6.0 + w / 2.0 + 7.0, ws.center().y + 1.5), dim);
    } else {
        let labels = data.labels;
        let icon = Rect::from_center_size(pos2(ws.center().x, ws.top() + if labels { 39.0 } else { 25.0 }), vec2(30.0, 30.0));
        crate::ui_kit::icons::paint_icon(&painter, icon, data.icon, 1.0);
        ribbon_paint::text(ui, pos2(ws.center().x, ws.top() + if labels { 69.0 } else { 50.0 }), data.name, size, text, true);
        let g = galley(ui, data.caption, 11.0, dim);
        let w = g.size().x;
        let y = ws.top() + if labels { 89.0 } else { 70.0 };
        ribbon_paint::galley_at(ui, pos2(ws.center().x - 6.0, y), g, dim);
        ribbon_paint::dropdown_arrow(&painter, pos2(ws.center().x - 6.0 + w / 2.0 + 7.0, y + 0.5), dim);
    }
    let clicked = resp.backing_on_hover_text(data.tip).clicked();
    torno_ui_registry::publish_rect(data.handle_rect, ws);
    torno_ui_registry::publish_target(data.handle_target, ws);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// The switcher returns its click and publishes where it is.
    #[test]
    fn the_workspace_switcher_returns_its_click() {
        let ctx = egui::Context::default();
        let ws = Rect::from_min_size(egui::Pos2::ZERO, vec2(88.0, 117.0));
        let data = Switcher {
            name: "Design",
            caption: "Workspace",
            icon: "ws_design",
            tip: "Change",
            open: false,
            floating: false,
            labels: true,
            folded: false,
            stage: false,
            handle_rect: "t:ws",
            handle_target: "t:ws_target",
        };
        let mut clicked = Vec::new();
        for (i, events) in
            [vec![egui::Event::PointerMoved(ws.center())], vec![press(ws.center(), true)], vec![press(ws.center(), false)]].into_iter().enumerate()
        {
            let input = egui::RawInput { time: Some(i as f64 * 0.1), events, focused: true, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| clicked.push(show(ui, &data, ws)));
            out.textures_delta.clear();
        }
        assert_eq!(clicked, [false, false, true]);
        assert_eq!(torno_ui_registry::rect_of("t:ws"), Some(ws));
    }
}
