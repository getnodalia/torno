// SPDX-License-Identifier: MIT OR Apache-2.0
//! The navigator's specimens: the navigation bar and its menu, the Browser tree, the history strip
//! pieces. Each is drawn in both themes and must keep its paint inside its allocation.
use super::*;
use crate::ink::Ink;
use crate::ui_kit::element;
use crate::ui_kit::gallery::{Element, check_elements};
use crate::ui_kit::*;
use egui::{Ui, vec2};

fn navigation_sample(ui: &mut Ui, size: NavigationSize) {
    let metrics = NavigationMetrics::for_size(size);
    let inset = NAV_PADDING + NAV_BORDER;
    let menu_width = metrics.icon + NAV_MENU_LEFT + NAV_MENU_RIGHT + NAV_MENU_GAP + NAV_CHEVRON;
    let (rect, _) =
        ui.allocate_exact_size(vec2(2.0 * metrics.button + menu_width + 2.0 * NAV_GAP + 2.0 * inset, metrics.height()), egui::Sense::hover());
    navigation_surface(ui, rect, size, true);
    let mut x = rect.left() + inset;
    for (id, icon, kind, selected, width) in [
        ("pan", "pan", NavigationKind::Tool, true, metrics.button),
        ("fit", "fit", NavigationKind::Action, false, metrics.button),
        ("visual_style", "style_shaded_edges", NavigationKind::Menu, false, menu_width),
    ] {
        let bounds = egui::Rect::from_min_size(egui::pos2(x, rect.top() + inset), vec2(width, metrics.button));
        navigation_button(ui, bounds, NavigationButton { id, icon, label: id, kind, selected, labels: false, menu: kind == NavigationKind::Menu });
        if id == "fit" {
            navigation_edit_outline(ui, bounds, true, false);
        }
        x += width + NAV_GAP;
    }
}
const ELEMENTS: &[Element] = &[
    element!("navigation_regular", |ui, _| navigation_sample(ui, NavigationSize::Regular)),
    element!("navigation_compact", |ui, _| navigation_sample(ui, NavigationSize::Compact)),
    element!("navigation_popup", |ui, _| {
        // A popup's elevation is painted outside its layout rectangle; reserve it.
        let popup = ui
            .scope(|ui| {
                navigation_menu(ui, NAV_POPUP_WIDTH, |ui| {
                    navigation_menu_heading(ui, "Visual style");
                    let mut row = NavigationMenuRow::new("shaded", "Shaded", "style_shaded");
                    row.selected = true;
                    row.show(ui);
                    navigation_menu_separator(ui);
                    NavigationMenuRow::new("fit", "Fit", "fit").show(ui);
                    let mut later = NavigationMenuRow::new("translucent", "Translucent", "style_translucent");
                    later.enabled = false;
                    later.detail = Some("Later");
                    later.show(ui);
                })
            })
            .response
            .rect;
        ui.expand_to_include_rect(egui::Rect::from_min_max(popup.min - vec2(24.0, 24.0), popup.max + vec2(48.0, 48.0)));
    }),
    element!("navigation_settings", |ui, state| {
        settings_section(ui, "gallery_navigation", "Navigation bar", |ui| {
            text(ui, "Choose the controls on the bar at the bottom of the 3D view.", Text::Hint("gallery_navigation"));
            let width = ui.available_width();
            navigation_stage(ui, width);
            settings_card(ui, |ui| {
                text(ui, "Fit", Text::NameCell(true));
                text(ui, "Action · Runs once and never stays lit.", Text::Hint("gallery_navigation_action"));
            });
            navigation_tile(ui, "grid", "Grid", "style", false);
            row(ui, "Position", |ui| {
                segmented(ui, &mut state.selected, &["Left", "Center", "Right"], Default::default());
            });
            checkbox(ui, "Show navigation bar", &mut state.checked);
            button(ui, "Reset to default", Button::Normal);
        });
    }),
    element!("tree_row_rect", |ui, _| {
        for (index, row) in [
            Row { label: "Objects", ..Default::default() },
            Row { label: "Output", subtitle: "1920 × 1080 · PNG", ..Default::default() },
            Row { compact: true, label: "Environment", subtitle: "Studio Soft 2K", ..Default::default() },
        ]
        .iter()
        .enumerate()
        {
            let rect = tree_row_rect(ui, row);
            assert_eq!(tree_row(ui, ui.scope_id().with(("tree_geometry", index)), row).rect, Some(rect));
        }
    }),
    element!("tree_row", |ui, _| {
        let actions = [TreeAction { icon: "plus", hover_only: false, label: "Add", reason: None, target: "gallery:tree:add" }];
        tree_row(ui, ui.scope_id().with("tree_plain"), &Row { label: "Objects", fold: Some(true), actions: &actions, ..Default::default() });
        tree_row(
            ui,
            ui.scope_id().with("tree_subtitle"),
            &Row { label: "Output", subtitle: "1920 × 1080 · PNG", selected: true, ..Default::default() },
        );
    }),
    element!("tree_header", |ui, state| {
        tree_header(ui, "Scene", &mut state.selected, &["By object", "By look"], "Search objects");
        tree_row(
            ui,
            ui.scope_id().with("compact_environment"),
            &Row { compact: true, label: "Environment", icon: "environment_map", subtitle: "Studio Soft 2K", ..Default::default() },
        );
        tree_row(
            ui,
            ui.scope_id().with("compact_object"),
            &Row {
                compact: true,
                depth: 1,
                label: "Boss",
                swatch: Some(Ink::get().accent),
                eye: Some(true),
                secondary: "Anodized Blue",
                selected: true,
                ..Default::default()
            },
        );
    }),
    element!("browser", |ui, _| {
        let mut state = browser::BrowserState::default();
        let header = browser::Header { title: "Objects", count: "2 objects", collapsible: true, search: Some("Search objects") };
        let _ = browser::Browser::new(&mut state, browser::Style::default(), 0).header(header).show(ui, |rows| {
            rows.row(browser::Node {
                id: 1,
                key: "layer",
                row: Row { fold: Some(true), eye: Some(true), icon: "folder", label: "Default", radio: Some(true), count: "2", ..Default::default() },
                click_folds: true,
                ..Default::default()
            });
            for (id, label, selected) in [(2, "Body 1", true), (3, "Body 2", false)] {
                rows.row(browser::Node {
                    id,
                    key: label,
                    row: Row {
                        depth: 1,
                        eye: Some(true),
                        icon: "body",
                        label,
                        name: true,
                        selected,
                        mark: if selected { Mark::Here } else { Mark::None },
                        ..Default::default()
                    },
                    select: browser::Selectable::Yes(0),
                    rename: browser::Rename::Inline,
                    ..Default::default()
                });
            }
        });
    }),
    element!("tree_row_disabled_actions", |ui, _| {
        let actions =
            [TreeAction { icon: "lookat", hover_only: true, label: "Solo", reason: Some("Not available yet"), target: "gallery:tree:solo" }];
        tree_row(ui, ui.scope_id().with("tree_actions"), &Row { label: "Light", actions: &actions, ..Default::default() });
    }),
    element!("strip_toggle", |ui, _| {
        ui.horizontal(|ui| {
            strip_toggle(ui, true, "Hide Shots strip");
            strip_toggle(ui, false, "Shots");
        });
    }),
    element!("strip_heading", |ui, _| {
        StripHeading::new(ui.painter(), "History").show(ui);
    }),
    element!("history_transport", |ui, _| {
        ui.horizontal(|ui| {
            let side = Ink::get().space_24;
            for control in HistoryTransport::ALL {
                let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
                control.show(ui, rect, false, PlayLabels { play: "Play", stop: "Stop" });
            }
        });
    }),
    element!("history_marker", |ui, _| {
        let t = Ink::get();
        let accent = torno_theme::TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Surface);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(t.space_24 * 7.0, t.space_12), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, t.panel);
            history_marker(ui.painter(), rect, true, accent);
            let (rect, _) = ui.allocate_exact_size(vec2(t.space_12, t.control_height), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, t.timeline);
            history_marker(ui.painter(), rect, false, accent);
        });
    }),
];

#[test]
fn navigator_elements_have_geometry_and_stay_in_their_allocation_in_both_themes() {
    check_elements(ELEMENTS, crate::fonts::test_context);
}

#[test]
fn tree_icon_actions_keep_repeated_light_rows_independent() {
    let ctx = crate::fonts::test_context();
    let mut ids = std::collections::HashSet::new();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        for index in 0..3 {
            let target = format!("light:{index}:visibility");
            let actions = [TreeAction { icon: "eye", hover_only: false, label: "Hide", reason: Some("Not available yet"), target: &target }];
            let row = tree_row(ui, ui.scope_id().with(index), &Row { compact: true, label: "Directional", actions: &actions, ..Default::default() });
            for action in row.actions {
                assert!(ids.insert(action.id), "each light action must have its own widget identity");
            }
        }
    });
    out.textures_delta.clear();
    assert_eq!(ids.len(), 3);
}
