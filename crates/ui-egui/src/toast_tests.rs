// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::toast`] layout, countdown math, and interactive card rendering.

use super::*;
use egui::{Event, PointerButton, RawInput};

fn run_toast(ctx: &egui::Context, input: RawInput, mut draw: impl FnMut(&egui::Ui) -> Option<Shown>) -> Option<Shown> {
    let mut shown = None;
    let mut output = ctx.run_ui(input, |ui| {
        shown = draw(ui);
    });
    output.textures_delta.clear();
    shown
}

#[test]
fn action_spots_group_primary_and_dismissal_rows() {
    let buttons = [(100.0, Action::Primary), (90.0, Action::Secondary), (70.0, Action::Dismiss)];
    let single = action_spots(&buttons, 300.0, 8.0, 28.0);
    assert_eq!(single.len(), 3);
    assert_eq!(single[0].top(), 0.0);
    assert_eq!(single[1].top(), 0.0);
    assert_eq!(single[2].top(), 0.0);
    assert!(single[0].right() < single[1].left());
    assert!(single[1].right() < single[2].left());

    let wrapped = action_spots(&buttons, 210.0, 8.0, 28.0);
    assert_eq!(wrapped[0].top(), 0.0);
    assert_eq!(wrapped[1].top(), 0.0);
    assert_eq!(wrapped[2].top(), 36.0, "dismissal group moves together onto row 2");
}

#[test]
fn trailing_spots_anchor_primary_bottom_right_and_wrap_upward() {
    let buttons = [(80.0, Action::Dismiss), (110.0, Action::Secondary), (90.0, Action::Primary)];
    let spots = action_spots_trailing(&buttons, 220.0, 8.0, 28.0);
    assert_eq!(spots.len(), 3);
    assert!((spots[2].right() - 220.0).abs() < 0.01, "primary stays flush right");
    assert_eq!(spots[1].top(), spots[2].top(), "secondary fits beside primary on bottom row");
    assert!(spots[0].top() < spots[2].top(), "dismissal wraps to the upper row");
    assert!((spots[0].right() - 220.0).abs() < 0.01);
}

#[test]
fn countdown_math_clamps_and_rejects_degenerate_arcs() {
    assert_eq!(countdown_left(10.0, 10.0, 5.0), 1.0);
    assert!((countdown_left(10.0, 12.5, 5.0) - 0.5).abs() < 1e-4);
    assert_eq!(countdown_left(10.0, 20.0, 5.0), 0.0);
    assert_eq!(countdown_left(10.0, f64::NAN, 5.0), 1.0);
    assert_eq!(countdown_left(10.0, 11.0, 0.0), 1.0);

    assert!(countdown_arc(pos2(20.0, 20.0), 10.0, 0.0).is_empty());
    assert!(countdown_arc(pos2(20.0, 20.0), 0.0, 0.5).is_empty());
    assert!(countdown_arc(pos2(20.0, 20.0), f32::NAN, 0.5).is_empty());

    let quarter = countdown_arc(pos2(20.0, 20.0), 10.0, 0.25);
    assert!(quarter.len() >= 2);
    assert!((quarter[0].x - 20.0).abs() < 0.05 && (quarter[0].y - 10.0).abs() < 0.05, "starts at 12 o'clock");
    let end = *quarter.last().expect("arc endpoint");
    assert!((end.x - 30.0).abs() < 0.05 && (end.y - 20.0).abs() < 0.05, "quarter turn ends at 3 o'clock");
}

#[test]
fn show_rejects_hostile_rects_and_handles_button_and_close_clicks() {
    let ctx = crate::ui_kit::test_support::context();
    let hostile = [Rect::NOTHING, Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 20.0)), Rect::from_min_size(pos2(1.0e8, 0.0), vec2(400.0, 200.0))];
    for free in hostile {
        let out = run_toast(&ctx, RawInput::default(), |ui| show(ui, free, Place::Corner, "Saved".into(), Lead::Dot(false), &[], Extras::default()));
        assert!(out.is_none());
    }

    let free = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 320.0));
    let extras = Extras { close: Some("toast:close"), countdown: Some((0.5, 4.0)), tips: &["Undo last step"], card_hint: Some("Open details") };
    let first = run_toast(&ctx, RawInput::default(), |ui| {
        show(ui, free, Place::Corner, "Operation completed".into(), Lead::Dot(false), &[("Undo", Action::Primary)], extras)
    })
    .expect("visible toast");
    assert!(free.contains_rect(first.rect));
    assert_eq!(first.buttons.len(), 1);
    let btn_center = first.buttons[0].center();
    let close_center = first.close.expect("close button rect").center();

    // Click primary action pill
    let click_btn = RawInput {
        events: vec![
            Event::PointerMoved(btn_center),
            Event::PointerButton { pos: btn_center, button: PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
            Event::PointerButton { pos: btn_center, button: PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
        ],
        ..Default::default()
    };
    let clicked = run_toast(&ctx, click_btn, |ui| {
        show(ui, free, Place::Corner, "Operation completed".into(), Lead::Dot(false), &[("Undo", Action::Primary)], extras)
    })
    .expect("visible toast");
    assert_eq!(clicked.clicked, Some(0));
    assert!(!clicked.closed);

    // Click close button
    let click_close = RawInput {
        events: vec![
            Event::PointerMoved(close_center),
            Event::PointerButton { pos: close_center, button: PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
            Event::PointerButton { pos: close_center, button: PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
        ],
        ..Default::default()
    };
    let closed = run_toast(&ctx, click_close, |ui| {
        show(ui, free, Place::Corner, "Operation completed".into(), Lead::Spinner, &[("Undo", Action::Primary)], extras)
    })
    .expect("visible toast");
    assert!(closed.closed);
}
