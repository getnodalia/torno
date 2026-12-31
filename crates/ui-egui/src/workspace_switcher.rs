// SPDX-License-Identifier: MIT OR Apache-2.0
//! The workspace switcher at the ribbon's left end: an island of its own with the workspace's
//! drawing, its name and a chevron under it, and the app's accent along the island's top edge
//! (one line while the ribbon is folded, the stage bar's own look in a staged workspace).

use crate::ui_kit::{BackingTooltipExt as _, ribbon_paint, type_face::RichTextExt as _};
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

/// The islands' corner.
const ISLAND_RADIUS: u8 = 8;
const NAME_SIZE: f32 = 14.0;

fn color(c: Rgba) -> Color32 {
    nodalia_theme::for_egui::color(c)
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
    // The island's own corners when it floats, the bar's square ones when it is docked.
    let corner = if data.floating { ISLAND_RADIUS } else { 0 };
    if held {
        painter.rect_filled(ws, corner, color(p.control_bg_hover).gamma_multiply(if data.open { 1.0 } else { 0.6 }));
    }
    if !data.floating {
        painter.line_segment([ws.right_top(), ws.right_bottom()], egui::Stroke::new(1.0, color(p.border_subtle)));
    }
    if !data.folded && !data.stage {
        let edge = Rect::from_min_size(ws.min, vec2(ws.width(), 2.0));
        painter.with_clip_rect(edge.intersect(painter.clip_rect())).rect_filled(ws, corner, color(p.accent_default));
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
        // The drawing, the name and the chevron are one block, centred in the island.
        let side = if data.labels { 44.0 } else { 34.0 };
        let (name_gap, chevron_gap) = if data.labels { (16.0, 18.0) } else { (12.0, 14.0) };
        let block = side + name_gap + chevron_gap + 4.0;
        let top = ws.center().y - block / 2.0 + 1.0;
        let icon = Rect::from_min_size(pos2(ws.center().x - side / 2.0, top), vec2(side, side));
        crate::ui_kit::icons::paint_icon(&painter, icon, data.icon, 1.0);
        let name = egui::WidgetText::from(egui::RichText::new(data.name).size(NAME_SIZE).color(text).semibold()).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (ws.width() - 16.0).max(0.0),
            egui::TextStyle::Button,
        );
        ribbon_paint::galley_at(ui, pos2(ws.center().x, icon.bottom() + name_gap), name, text);
        ribbon_paint::dropdown_arrow(&painter, pos2(ws.center().x, icon.bottom() + name_gap + chevron_gap), dim);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {}", data.caption, data.name)));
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
        let ws = Rect::from_min_size(egui::Pos2::ZERO, vec2(124.0, 128.0));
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
