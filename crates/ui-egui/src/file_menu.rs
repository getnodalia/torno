// SPDX-License-Identifier: MIT OR Apache-2.0
//! The File menu (and the Plugins menu, which has the same shape) as an NDL menu: NDL's surface,
//! rows, submenus and separators from `engineering::menu`, a row's shortcut in the monospaced face.

use crate::ui_kit::{Container, Surface};
use egui::{Order, Pos2};
use nodalia_theme::engineering::{self as eng, menu};

/// The height of the bar the menu hangs from.
pub const HEIGHT: f32 = 34.0;
/// Room kept between the menu's last row and the window's bottom edge.
const BOTTOM_GAP: f32 = 24.0;
/// The least room the rows get, so a short window still shows a few.
const MIN_ROOM: f32 = 100.0;

/// A row of the menu: what it runs (its `id`), its label, shortcut and NDL icon.
#[derive(Clone, Debug, PartialEq)]
pub struct FileItem {
    pub id: String,
    pub label: String,
    pub key: String,
    pub icon: String,
    pub enabled: bool,
}

/// The menu's rows, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum FileRow {
    /// A row with its shortcut.
    Item(FileItem),
    /// A row with an optional hover text.
    Button {
        item: FileItem,
        tip: Option<String>,
    },
    /// A submenu of rows (Open Recent).
    Sub {
        label: String,
        rows: Vec<FileRow>,
    },
    Separator,
}

/// The menu drawn: the row chosen (its id), and whether it closes (a row was chosen or a click
/// landed elsewhere).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileMenuOut {
    pub chosen: Option<String>,
    pub close: bool,
}

/// NDL's look for the theme in use.
pub fn look() -> eng::Look {
    eng::Look::new(torno_theme::ndl::palette(torno_theme::is_dark()))
}

fn rows_ui(ui: &mut egui::Ui, look: &eng::Look, rows: &[FileRow], chosen: &mut Option<String>, in_sub: bool) {
    // Rows without an icon of their own keep the icon column, so labels line up.
    let gutter = rows.iter().any(|r| match r {
        FileRow::Item(i) | FileRow::Button { item: i, .. } => !i.icon.is_empty(),
        _ => false,
    });
    for row in rows {
        match row {
            FileRow::Item(item) | FileRow::Button { item, .. } => {
                let mut entry = menu::Item::new(&item.label).enabled(item.enabled);
                if !item.icon.is_empty() {
                    entry = entry.icon(&item.icon);
                } else if gutter {
                    entry = entry.gutter();
                }
                if !item.key.is_empty() {
                    entry = entry.shortcut(&item.key);
                }
                let mut response = menu::item(ui, look, &entry);
                if let FileRow::Button { tip: Some(tip), .. } = row {
                    response = crate::ui_kit::BackingTooltipExt::backing_on_hover_text(response, tip);
                }
                if response.clicked() {
                    *chosen = Some(item.id.clone());
                    if in_sub {
                        ui.close();
                    }
                }
            }
            FileRow::Sub { label, rows } => {
                let entry = if gutter { menu::Item::new(label).gutter() } else { menu::Item::new(label) };
                menu::submenu(ui, look, &entry, |ui| rows_ui(ui, look, rows, chosen, true));
            }
            FileRow::Separator => menu::separator(ui, look),
        }
    }
}

/// Draws the menu's `rows` at `at` (under its button) in the area `id`. `just_opened`: the click
/// that opened it this pass is not a click elsewhere. The rows scroll when the menu would run past
/// the window's bottom, so every row stays reachable in a short window.
pub fn show(ctx: &egui::Context, rows: &[FileRow], at: Pos2, id: egui::Id, just_opened: bool) -> FileMenuOut {
    let look = look();
    let mut chosen = None;
    let room = (ctx.content_rect().bottom() - at.y - BOTTOM_GAP).max(MIN_ROOM);
    let resp = Container::new(ctx, Surface::Popup).area(id).fixed_pos(at).order(Order::Foreground).show(ctx, |ui| {
        menu::style(&look)(ui.style_mut());
        menu::surface(&look).show(ui, |ui| {
            ui.set_min_width(190.0);
            // `min_scrolled_height` lets the rows grow past the size the area kept from an earlier,
            // shorter list; they still shrink to fit their content.
            egui::ScrollArea::vertical().id_salt("file_menu_rows").max_height(room).min_scrolled_height(room).show(ui, |ui| {
                rows_ui(ui, &look, rows, &mut chosen, false);
            });
        });
    });
    let close = chosen.is_some() || (!just_opened && resp.response.clicked_elsewhere());
    FileMenuOut { chosen, close }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2, vec2};

    fn file_item(id: &str, enabled: bool) -> FileItem {
        FileItem { id: id.to_string(), label: format!("Item {id}"), key: String::new(), icon: "open".to_string(), enabled }
    }

    /// The menu with `rows` in an 800 by `height` window, drawn for a frame with `events`: what it
    /// returned, and where each text was.
    fn frame(ctx: &egui::Context, rows: &[FileRow], height: f32, time: f64, events: Vec<egui::Event>) -> (FileMenuOut, Vec<(String, Pos2)>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, height))),
            time: Some(time),
            events,
            focused: true,
            ..Default::default()
        };
        let mut out = FileMenuOut::default();
        let mut output = ctx.run_ui(input, |ui| {
            out = show(ui.ctx(), rows, pos2(100.0, HEIGHT), egui::Id::unique("test_file_menu"), false);
        });
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect().center())),
                _ => None,
            })
            .collect();
        (out, texts)
    }

    fn short_rows() -> Vec<FileRow> {
        vec![FileRow::Item(file_item("new", true)), FileRow::Item(file_item("save", false)), FileRow::Separator]
    }

    /// A menu taller than the window stays inside it, and its last row scrolls into view.
    #[test]
    fn a_file_menu_taller_than_the_window_scrolls_its_rows() {
        let ctx = egui::Context::default();
        let rows: Vec<FileRow> = (0..40).map(|i| FileRow::Item(file_item(&format!("r{i}"), true))).collect();
        let height = 360.0;
        frame(&ctx, &rows, height, 0.0, Vec::new());
        frame(&ctx, &rows, height, 0.1, Vec::new());
        let menu = ctx.memory(|m| m.area_rect(egui::Id::unique("test_file_menu"))).expect("the menu is laid out");
        assert!(menu.bottom() <= height, "the menu ends at {} inside a {height} high window", menu.bottom());
        let shown = |texts: &[(String, Pos2)], text: &str| texts.iter().any(|(t, p)| t == text && menu.contains(*p));
        let over = menu.center();
        let mut texts = Vec::new();
        for i in 0..20 {
            let wheel = egui::Event::MouseWheel {
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            };
            (_, texts) = frame(&ctx, &rows, height, 0.2 + f64::from(i) * 0.1, vec![egui::Event::PointerMoved(over), wheel]);
        }
        assert!(shown(&texts, "Item r39"), "scrolling shows the last row");
        assert!(!shown(&texts, "Item r0"), "and the first has scrolled out");
    }

    /// A row returns its id and closes the menu; a disabled one returns nothing and keeps it open;
    /// a click elsewhere closes it.
    #[test]
    fn the_file_menu_returns_the_row_chosen() {
        let ctx = egui::Context::default();
        let rows = short_rows();
        let mut time = 0.0;
        let mut click = |at: Pos2| {
            let press =
                |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let mut last = FileMenuOut::default();
            for events in [vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerMoved(at), press(true)], vec![press(false)]] {
                time += 0.5;
                let (out, _) = frame(&ctx, &rows, 600.0, time, events);
                if out.chosen.is_some() || out.close {
                    last = out;
                }
            }
            last
        };
        // An area is laid out on its first frame and painted from the next.
        frame(&ctx, &rows, 600.0, 0.0, Vec::new());
        let (_, texts) = frame(&ctx, &rows, 600.0, 0.1, Vec::new());
        let at = |text: &str| texts.iter().find(|(t, _)| t == text).map(|(_, p)| *p).unwrap_or_else(|| panic!("{text} is painted"));
        let (new, save) = (at("Item new"), at("Item save"));
        assert_eq!(click(save), FileMenuOut::default(), "a disabled row chooses nothing and the menu stays");
        assert_eq!(click(new), FileMenuOut { chosen: Some("new".into()), close: true });
        assert_eq!(click(pos2(700.0, 500.0)), FileMenuOut { chosen: None, close: true }, "a click elsewhere closes it");
    }
}
