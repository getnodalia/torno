// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::ribbon_tabs`].

use super::*;
use crate::ui_kit::test_support::{context, raw_frame};
use egui::{Event, Modifiers, PointerButton, RawInput};

fn sample_handles() -> Handles<'static> {
    Handles { tab: "tab:", tab_rect: "tab_rect:", add: "tab:add", action: "tab_action:" }
}

fn sample_tabs() -> Vec<Tab<'static>> {
    let t = Tokens::get();
    vec![
        Tab { id: "SOLID", label: "Solid", accent: TabAccent::for_ramp(&t, torno_theme::AccentRamp::Main), contextual: false, aliases: &["MODEL"] },
        Tab { id: "SURFACE", label: "Surface", accent: TabAccent::for_ramp(&t, torno_theme::AccentRamp::Surface), contextual: false, aliases: &[] },
        Tab { id: "SKETCH", label: "Sketch", accent: TabAccent::for_ramp(&t, torno_theme::AccentRamp::Sketch), contextual: true, aliases: &[] },
    ]
}

fn draw_row(ctx: &egui::Context, input: RawInput, active: &str, search_width: f32) -> Out {
    let mut out = Out { actions: Vec::new(), search: Rect::NOTHING };
    let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(760.0, HEIGHT));
    let _ = raw_frame(ctx, input, |ui| {
        let row = Row {
            tabs: sample_tabs(),
            active,
            add: Some("Add workspace"),
            menu_open_from: &|_| false,
            search_width,
            buttons: vec![
                Button { id: "help", label: "Help", ready: Ok(()) },
                Button { id: "export", label: "Export", ready: Err("Nothing to export") },
            ],
            underline: None,
            handles: sample_handles(),
        };
        out = show(ui, &row, bar);
    });
    out
}

#[test]
fn publishes_tab_alias_add_and_action_targets_and_reserves_search_slot() {
    torno_ui_registry::clear_handles();
    let ctx = context();
    let out = draw_row(&ctx, RawInput::default(), "SOLID", 180.0);

    assert!(out.search.width() >= 179.0);
    assert!(torno_ui_registry::rect_of("tab:SOLID").is_some());
    assert!(torno_ui_registry::rect_of("tab_rect:SOLID").is_some());
    assert!(torno_ui_registry::handle_at("tab:MODEL").is_some(), "alias publishes handle");
    assert!(torno_ui_registry::rect_of("tab:add").is_some());
    assert!(torno_ui_registry::rect_of("tab_action:help").is_some());
    assert!(torno_ui_registry::rect_of("tab_action:export").is_some());
}

#[test]
fn clicking_tabs_add_and_ready_actions_emits_expected_actions() {
    torno_ui_registry::clear_handles();
    let ctx = context();
    let _ = draw_row(&ctx, RawInput::default(), "SOLID", 180.0);

    let click = |pos: Pos2| RawInput {
        events: vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ],
        ..Default::default()
    };

    let surface_pos = torno_ui_registry::rect_of("tab:SURFACE").expect("surface rect").center();
    let out = draw_row(&ctx, click(surface_pos), "SOLID", 180.0);
    assert_eq!(out.actions, vec![Action::Select { index: 1, already: false }]);

    let solid_pos = torno_ui_registry::rect_of("tab:SOLID").expect("solid rect").center();
    let out = draw_row(&ctx, click(solid_pos), "SOLID", 180.0);
    assert_eq!(out.actions, vec![Action::Select { index: 0, already: true }]);

    let add_rect = torno_ui_registry::rect_of("tab:add").expect("add rect");
    let out = draw_row(&ctx, click(add_rect.center()), "SOLID", 180.0);
    assert!(matches!(out.actions.as_slice(), [Action::Add { .. }]));

    let help_pos = torno_ui_registry::rect_of("tab_action:help").expect("help rect").center();
    let out = draw_row(&ctx, click(help_pos), "SOLID", 180.0);
    assert_eq!(out.actions, vec![Action::Run { id: "help".into() }]);

    let disabled_pos = torno_ui_registry::rect_of("tab_action:export").expect("export rect").center();
    let out = draw_row(&ctx, click(disabled_pos), "SOLID", 180.0);
    assert!(out.actions.is_empty(), "disabled action must not run");
}
