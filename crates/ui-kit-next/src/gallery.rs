// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room specimen gallery harness for verifying UI-kit and host elements in light and dark themes.

use egui::{Context, Painter, Pos2, RawInput, Rect, Shadow, Shape, Ui, Visuals};
use torno_theme::Tokens;

use crate::menu::{Item, Menu, MenuItem, rename_menu};
use crate::test_support::each_shape;
use crate::{
    Button, Card, Container, Slider, button, checkbox, dropdown, number_field, picture_card, preset_card, row, scope, search_field, segmented,
    slider, toggle_tile,
};

/// Shared mutable specimen state passed to each [`Element::draw`] callback.
#[derive(Clone, Debug)]
pub struct Sample {
    pub value: String,
    pub second: String,
    pub selected: usize,
    pub checked: bool,
}

impl Default for Sample {
    fn default() -> Self {
        Self { value: String::from("12.0"), second: String::from("4.0"), selected: 0, checked: true }
    }
}

/// A named gallery specimen verifying layout geometry, published targets, and paint bounds.
#[derive(Clone, Copy)]
pub struct Element {
    pub name: &'static str,
    pub rect: &'static str,
    pub handle: Option<&'static str>,
    pub draw: fn(&mut Ui, &mut Sample),
}

/// Declares a gallery [`Element`], either with explicit registry checks or bounds-only checks.
#[macro_export]
macro_rules! element {
    ($name:expr, $draw:expr) => {
        $crate::gallery::Element { name: $name, rect: "", handle: None, draw: $draw }
    };
    ($name:expr, $rect:expr, $handle:expr, $draw:expr) => {
        $crate::gallery::Element { name: $name, rect: $rect, handle: $handle, draw: $draw }
    };
}

fn fill_figure(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, Tokens::get().panel);
}

fn fill_preset_icon(painter: &Painter, rect: Rect, color: egui::Color32) {
    painter.rect_filled(rect, 0.0, color);
}

/// Core UI-kit specimen catalog, including menu board specimens referenced by host integration tests.
pub const ELEMENTS: &[Element] = &[
    element!("button_normal", |ui, _| {
        let _ = button(ui, "Apply", Button::Normal);
    }),
    element!("button_primary", |ui, _| {
        let _ = button(ui, "Create", Button::Primary);
    }),
    element!("checkbox", |ui, s| {
        let _ = checkbox(ui, "Show grid", &mut s.checked);
    }),
    element!("segmented", |ui, s| {
        let _ = segmented(ui, &mut s.selected, &["One", "Two", "Three"], Default::default());
    }),
    element!("dropdown", |ui, s| {
        let _ = dropdown(ui, "Mode", &mut s.selected, &["New Body", "Join", "Cut"]);
    }),
    element!("number_field", |ui, _| {
        let mut n = 12.0_f32;
        let _ = number_field(ui, &mut n, 0.0..=100.0, 0.5, "mm");
    }),
    element!("slider", |ui, _| {
        let mut n = 25.0_f32;
        let _ = slider(ui, &mut n, 0.0..=100.0, Slider::default());
    }),
    element!("search_field", |ui, s| {
        let _ = search_field(ui, ui.scope_id().with("gallery_search"), &mut s.value, "Search");
    }),
    element!("form_row", |ui, _| {
        let mut n = 12.0_f32;
        row(ui, "Distance", |ui| {
            let _ = number_field(ui, &mut n, 0.0..=50.0, 0.5, "mm");
        });
    }),
    element!("cards", |ui, s| {
        let fig = &fill_figure;
        let card = Card { label: "Studio", sub: Some("Soft light"), selected: s.checked, enabled: true, aspect: 1.5, figure: fig };
        let _ = picture_card(ui, &card, 120.0);
        let tile = Card { label: "Ambient", sub: None, selected: s.checked, enabled: true, aspect: 1.0, figure: fig };
        let _ = toggle_tile(ui, &tile, 120.0);
        let _ = preset_card(ui, "Default", "Balanced", !s.checked, true, &fill_preset_icon, 120.0);
    }),
    element!("menu", |ui, _| {
        let _ = Menu::show_frame(ui, Container::menu_frame(), |ui| {
            Menu::heading(ui, "Body");
            let mut active = MenuItem::new("show", "Show", "eye");
            active.checked = Some(true);
            active.shortcut = "V";
            let _ = active.show(ui);
            Menu::separator(ui);
            let mut edit = MenuItem::new("rename", "Rename", "");
            edit.shortcut = "F2";
            let _ = edit.show(ui);
            let mut remove = MenuItem::new("delete", "Delete", "delete");
            remove.danger = true;
            let _ = remove.show(ui);
        });
    }),
    element!("menu_submenu", |ui, _| {
        let _ = Menu::show_frame(ui, Container::menu_frame(), |ui| {
            let mut parent = MenuItem::new("move", "Move to", "folder");
            parent.submenu = true;
            parent.highlighted = true;
            let _ = parent.show(ui);
            Menu::separator(ui);
            let items = [Item::action("top", "Top Level", ""), Item::action("sub", "Subassembly", "")];
            for item in &items {
                let _ = MenuItem::from_item(item, false).show(ui);
            }
        });
    }),
    element!("rename_menu", |ui, _| {
        let mut name = String::from("Bracket");
        let mut focused = false;
        let _ = Menu::show_frame(ui, Container::menu_frame(), |ui| {
            let _ = rename_menu(ui, &mut name, &mut focused);
        });
    }),
];

fn expand_for_shadow(rect: Rect, shadow: Shadow) -> Rect {
    let reach = f32::from(shadow.spread) + f32::from(shadow.blur) * 0.5;
    let ox = f32::from(shadow.offset[0]);
    let oy = f32::from(shadow.offset[1]);
    Rect::from_min_max(
        Pos2::new(rect.min.x + ox.min(0.0) - reach, rect.min.y + oy.min(0.0) - reach),
        Pos2::new(rect.max.x + ox.max(0.0) + reach, rect.max.y + oy.max(0.0) + reach),
    )
}

fn needs_shadow_allowance(name: &str) -> bool {
    name.contains("menu") || name.starts_with("history_")
}

/// Renders one gallery specimen with default sample state and publishes `"gallery:allocation"`.
pub fn example(ui: &mut Ui, element: &Element) {
    let mut state = Sample::default();
    let resp = ui.scope(|ui| {
        (element.draw)(ui, &mut state);
    });
    let mut rect = resp.response.rect;
    if needs_shadow_allowance(element.name) {
        rect = expand_for_shadow(rect, Container::menu_frame().shadow);
        ui.expand_to_include_rect(rect);
    }
    torno_ui_registry::publish_target("gallery:allocation", rect);
}

fn shape_bounds(shape: &Shape) -> Rect {
    match shape {
        Shape::Noop => Rect::NOTHING,
        Shape::Text(text) if text.galley.num_vertices == 0 => Rect::NOTHING,
        other => other.visual_bounding_rect(),
    }
}

/// Runs every [`Element`] in both light and dark themes, verifying non-empty geometry,
/// declared registry handles/rects, and that painted shapes stay inside allocated bounds.
pub fn check_elements(elements: &[Element], make_ctx: fn() -> Context) {
    let previous = torno_theme::is_dark();
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(400.0, 600.0));

    for dark in [false, true] {
        torno_theme::set_dark(dark);
        let theme_name = if dark { "dark" } else { "light" };
        let ctx = make_ctx();
        ctx.set_visuals(if dark { Visuals::dark() } else { Visuals::light() });

        for element in elements {
            let mut allocated = Rect::NOTHING;
            let mut final_output = None;

            for _ in 0..3 {
                torno_ui_registry::clear_handles();
                let mut output = ctx.run_ui(RawInput { screen_rect: Some(screen), focused: true, ..Default::default() }, |ui| {
                    ui.set_width(320.0);
                    let resp = ui.scope(|ui| {
                        scope(ui, |ui| {
                            example(ui, element);
                        });
                    });
                    allocated = resp.response.rect;
                });
                output.textures_delta.clear();
                final_output = Some(output);
            }

            assert!(
                allocated.is_finite() && allocated.width() > 0.0 && allocated.height() > 0.0,
                "{} ({theme_name}): empty or non-finite allocation {allocated:?}",
                element.name
            );

            let allowed = allocated.expand(1.0);

            if !element.rect.is_empty() {
                let Some(reg) = torno_ui_registry::rect_of(element.rect) else {
                    panic!("{} ({theme_name}): missing registry rect '{}'", element.name, element.rect);
                };
                assert!(
                    reg.is_finite() && reg.width() > 0.0 && reg.height() > 0.0 && allowed.contains_rect(reg),
                    "{} ({theme_name}): registry rect '{}' ({reg:?}) outside {allocated:?}",
                    element.name,
                    element.rect
                );
            }
            if let Some(handle) = element.handle {
                assert!(
                    torno_ui_registry::handle_at(handle).is_some() || torno_ui_registry::rect_of(handle).is_some(),
                    "{} ({theme_name}): missing registry handle '{handle}'",
                    element.name
                );
            }

            if let Some(output) = final_output {
                for clipped in &output.shapes {
                    each_shape(&clipped.shape, &mut |shape| {
                        let bounds = shape_bounds(shape).intersect(clipped.clip_rect);
                        if !bounds.is_positive() {
                            return;
                        }
                        assert!(
                            allowed.contains_rect(bounds),
                            "{} ({theme_name}): painted {bounds:?} outside allocation {allocated:?}",
                            element.name
                        );
                    });
                }
            }
        }
    }

    torno_theme::set_dark(previous);
}
