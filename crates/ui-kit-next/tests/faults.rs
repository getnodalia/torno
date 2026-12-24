// SPDX-License-Identifier: MIT OR Apache-2.0
//! Regressions for faults the specifications list in the code this crate replaces.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{Color32, Context, Pos2, Rect, Stroke, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit_next::dashed_line;
use torno_ui_kit_next::icons::glyphs::{self, Glyphs};

static DRAWN: AtomicU32 = AtomicU32::new(0);

static GLYPHS: Glyphs = Glyphs {
    transport: |_, _, _, _| {},
    badge: |_, _, _, _| {},
    pin: |_, _, _, _| {},
    cross: |_, _, _| {},
    breadcrumb: |_, _, _| {},
    // A table that, like a host's, cannot take a scale that is not a positive number.
    axis_tip: |_, _, _, _, _, _, _, _, scale| {
        assert!(scale.is_finite() && scale > 0.0, "{scale}");
        DRAWN.fetch_add(1, Ordering::Relaxed);
    },
    axis_radius: 30.0,
    pointer: |_, _| {},
    brand_mark: |_, _, _, _| {},
};

#[test]
fn a_bad_axis_scale_draws_nothing() {
    assert_eq!(glyphs::axis_radius(), 0.0, "nothing is installed yet");
    glyphs::install(&GLYPHS);
    assert_eq!(glyphs::axis_radius(), 30.0);
    let ctx = Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let at = pos2(10.0, 10.0);
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            glyphs::axis_tip_scaled(ui.painter(), at, "X", [1.0, 0.0, 0.0], at, 0.0, false, Tokens::get(), scale);
        }
        assert_eq!(DRAWN.load(Ordering::Relaxed), 0);
        glyphs::axis_tip(ui.painter(), at, "X", [1.0, 0.0, 0.0], at, 0.0, false, Tokens::get());
    });
    out.textures_delta.clear();
    assert_eq!(DRAWN.load(Ordering::Relaxed), 1);
}

#[test]
fn a_dash_pattern_without_length_gives_no_dashes() {
    let clip = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
    let line = [pos2(1.0, 1.0), pos2(99.0, 99.0)];
    let stroke = Stroke::new(1.0, Color32::WHITE);
    for (dash, gap) in [(0.0, 0.0), (-4.0, 1.0), (1.0, -1.0), (f32::NAN, 2.0)] {
        assert!(dashed_line(&line, clip, stroke, dash, gap).is_empty(), "{dash} {gap}");
    }
}
