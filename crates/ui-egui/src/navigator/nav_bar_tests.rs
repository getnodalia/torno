// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::navigator::nav_bar`].

use super::*;
use crate::ui_kit::test_support::raw_frame;
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, pos2, vec2};

fn test_ctx() -> Context {
    crate::fonts::test_context()
}

fn labels() -> BarLabels {
    BarLabels { more: "More".into(), customise: "Customise".into(), hide: "Hide".into(), reset: "Reset".into(), remove: "Remove".into() }
}

fn slot(index: usize, id: &'static str, kind: NavigationKind, rect: Rect) -> SlotView<'static> {
    SlotView {
        index,
        id,
        kind,
        icon: "pan",
        text: id.to_owned(),
        name: id.to_owned(),
        tip: id.to_owned(),
        key: None,
        selected: false,
        enabled: true,
        hidden: false,
        show_text: false,
        rect,
        alias: None,
    }
}

fn click_input(pos: Pos2, button: PointerButton) -> RawInput {
    RawInput {
        events: vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos, button, pressed: false, modifiers: Modifiers::NONE },
        ],
        ..Default::default()
    }
}

#[test]
fn clicking_tool_slot_emits_slot_action_and_publishes_targets() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let r_pan = Rect::from_min_size(pos2(104.0, 204.0), vec2(32.0, 32.0));
    let r_fit = Rect::from_min_size(pos2(140.0, 204.0), vec2(32.0, 32.0));
    let bar = Bar {
        rect: Rect::from_min_size(pos2(100.0, 200.0), vec2(120.0, 40.0)),
        size: NavigationSize::Regular,
        edge: NavigationEdge::Bottom,
        idle: NavigationIdle::Always,
        active: true,
        slots: vec![slot(0, "pan", NavigationKind::Tool, r_pan), slot(1, "fit", NavigationKind::Action, r_fit)],
        overflow: Vec::new(),
        more: Rect::NOTHING,
        labels: labels(),
    };

    let mut out = None;
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    assert_eq!(out, None);
    assert_eq!(torno_ui_registry::rect_of("nav:outer"), Some(bar.rect));
    assert!(torno_ui_registry::rect_of("nav:slot:pan").is_some());

    let _ = raw_frame(&ctx, click_input(r_fit.center(), PointerButton::Primary), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    assert_eq!(out, Some(NavAction::Slot("fit".into())));
}

#[test]
fn menu_slot_opens_popup_and_returns_picked_item() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let r_style = Rect::from_min_size(pos2(104.0, 204.0), vec2(44.0, 32.0));
    let bar = Bar {
        rect: Rect::from_min_size(pos2(100.0, 200.0), vec2(60.0, 40.0)),
        size: NavigationSize::Regular,
        edge: NavigationEdge::Bottom,
        idle: NavigationIdle::Always,
        active: true,
        slots: vec![slot(0, "visual_style", NavigationKind::Menu, r_style)],
        overflow: Vec::new(),
        more: Rect::NOTHING,
        labels: labels(),
    };

    let make_menu = |id: &str| {
        assert_eq!(id, "visual_style");
        Menu {
            close_on_pick: true,
            entries: vec![
                MenuEntry::Heading("Style".into()),
                MenuEntry::Row(MenuRow::new("shaded", "Shaded", "style_shaded", "nav:item:shaded")),
                MenuEntry::Separator,
                MenuEntry::Row(MenuRow::new("wire", "Wireframe", "style_wireframe", "nav:item:wire")),
            ],
        }
    };

    let mut out = None;
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, make_menu);
    });
    let _ = raw_frame(&ctx, click_input(r_style.center(), PointerButton::Primary), |ui| {
        out = show(ui, &bar, make_menu);
    });
    assert_eq!(out, None);

    // Next frame renders the open popup and publishes row targets
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, make_menu);
    });
    let shaded_rect = torno_ui_registry::rect_of("nav:item:shaded").expect("popup row target");

    let _ = raw_frame(&ctx, click_input(shaded_rect.center(), PointerButton::Primary), |ui| {
        out = show(ui, &bar, make_menu);
    });
    assert_eq!(out, Some(NavAction::Item { menu: "visual_style".into(), item: "shaded".into() }));
}

#[test]
fn overflow_more_menu_runs_hidden_slot() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let r_pan = Rect::from_min_size(pos2(104.0, 204.0), vec2(32.0, 32.0));
    let r_more = Rect::from_min_size(pos2(140.0, 204.0), vec2(32.0, 32.0));
    let bar = Bar {
        rect: Rect::from_min_size(pos2(100.0, 200.0), vec2(80.0, 40.0)),
        size: NavigationSize::Regular,
        edge: NavigationEdge::Bottom,
        idle: NavigationIdle::Always,
        active: true,
        slots: vec![slot(0, "pan", NavigationKind::Tool, r_pan)],
        overflow: vec![slot(1, "orbit", NavigationKind::Tool, Rect::NOTHING)],
        more: r_more,
        labels: labels(),
    };

    let mut out = None;
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    let _ = raw_frame(&ctx, click_input(r_more.center(), PointerButton::Primary), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    let orbit_rect = torno_ui_registry::rect_of("nav:slot:orbit").expect("overflow slot in More menu");

    let _ = raw_frame(&ctx, click_input(orbit_rect.center(), PointerButton::Primary), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    assert_eq!(out, Some(NavAction::Slot("orbit".into())));
}

#[test]
fn empty_bar_rect_is_a_no_op() {
    let ctx = test_ctx();
    let bar = Bar {
        rect: Rect::NOTHING,
        size: NavigationSize::Compact,
        edge: NavigationEdge::Bottom,
        idle: NavigationIdle::Hide,
        active: false,
        slots: Vec::new(),
        overflow: Vec::new(),
        more: Rect::NOTHING,
        labels: labels(),
    };
    let mut out = Some(NavAction::Slot("never".into()));
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        out = show(ui, &bar, |_| Menu::default());
    });
    assert_eq!(out, None);
}
