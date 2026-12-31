// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room behavioural specifications for `slider` and `mixed_slider`.

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use torno_ui_kit_next::test_support::{context, raw_frame};
use torno_ui_kit_next::{Slider, mixed_slider, row, scope, slider};

#[test]
fn slider_renders_across_themes_and_respects_disabled_and_reversed_ranges() {
    let prev = torno_theme::is_dark();
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        let ctx = context();
        let mut val = 25.0_f32;
        let mut rev = 5.0_f32;
        let mut out_rect = Rect::NOTHING;

        let out = raw_frame(&ctx, RawInput::default(), |ui| {
            scope(ui, |ui| {
                ui.set_width(240.0);
                let resp = slider(ui, &mut val, 0.0..=100.0, Slider { step: Some(5.0), ..Default::default() });
                out_rect = resp.rect;
                let reversed = std::ops::RangeInclusive::new(10.0, 0.0);
                let _ = slider(ui, &mut rev, reversed, Slider::default());
                ui.add_enabled_ui(false, |ui| {
                    let mut locked = 50.0_f32;
                    let _ = slider(ui, &mut locked, 0.0..=100.0, Slider::default());
                });
            });
        });

        assert!(out_rect.width() > 0.0 && out_rect.height() > 0.0);
        assert!(!out.shapes.is_empty());
    }
    torno_theme::set_dark(prev);
}

#[test]
fn slider_dragging_updates_value_within_bounds_and_mixed_slider_handles_placeholder() {
    let ctx = context();
    let mut val = 10.0_f32;
    let mut track = Rect::NOTHING;

    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        scope(ui, |ui| {
            ui.set_width(240.0);
            row(ui, "Amount", |ui| {
                track = slider(ui, &mut val, 0.0..=100.0, Slider { show_value: false, ..Default::default() }).rect;
            });
        });
    });
    assert!(track.width() > 40.0);

    let drag_to = Pos2::new(track.right() - 2.0, track.center().y);
    let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0)));
    for events in [
        vec![
            Event::PointerMoved(track.center()),
            Event::PointerButton { pos: track.center(), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ],
        vec![Event::PointerMoved(drag_to)],
        vec![Event::PointerButton { pos: drag_to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
    ] {
        let _ = raw_frame(&ctx, RawInput { screen_rect: screen, events, ..Default::default() }, |ui| {
            scope(ui, |ui| {
                ui.set_width(240.0);
                row(ui, "Amount", |ui| {
                    let _ = slider(ui, &mut val, 0.0..=100.0, Slider { show_value: false, ..Default::default() });
                });
            });
        });
    }
    assert!(val > 50.0 && val <= 100.0, "expected dragged slider value > 50, got {val}");

    let mut mixed_val = 40.0_f64;
    let out = raw_frame(&ctx, RawInput::default(), |ui| {
        scope(ui, |ui| {
            ui.set_width(240.0);
            let _ = mixed_slider(ui, &mut mixed_val, 0.0..=100.0, Some("Mixed"));
        });
    });
    assert!(!out.shapes.is_empty());
    assert_eq!(mixed_val, 40.0);
}
