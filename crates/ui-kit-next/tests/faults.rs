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

#[test]
fn a_popup_without_a_proper_anchor_draws_nothing() {
    let ctx = Context::default();
    let id = egui::Id::unique("completions");
    let options = [torno_ui_kit_next::PopupOption { text: "width", detail: "", kind: "", color: Color32::WHITE }];
    let inverted = Rect::from_min_max(pos2(80.0, 40.0), pos2(20.0, 10.0));
    let anchors = [
        Rect::NOTHING,
        Rect::EVERYTHING,
        inverted,
        Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(10.0, 10.0)),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(f32::INFINITY, 10.0)),
    ];
    for anchor in anchors {
        torno_ui_registry::clear_handles();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(torno_ui_kit_next::popup_list(ui.ctx(), id, anchor, Some(0), &options, "hint"), None);
        });
        out.textures_delta.clear();
        assert!(torno_ui_registry::rect_of("dialog:suggestions").is_none(), "{anchor:?}");
        let rows: Vec<Rect> = ctx.data(|d| d.get_temp(id.with("rows"))).unwrap();
        assert!(rows.is_empty(), "no stale rows are left for the host");
    }
}

#[test]
fn a_right_click_opens_the_text_menu_and_escape_closes_only_it() {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let id = egui::Id::unique("menu-field");
    let mut value = "thread".to_owned();
    let mut leaked = false;
    let mut frame = |events: Vec<egui::Event>| {
        torno_ui_registry::clear_handles();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(240.0, 30.0));
            let search = torno_ui_kit_next::SearchBox::frame(ui, rect, id, 6.0, None, "faults");
            search.editor(ui, &mut value, "", 0, 0.0);
            leaked |= ui.input(|input| input.key_pressed(egui::Key::Escape));
        });
        out.textures_delta.clear();
    };
    let at = pos2(120.0, 25.0);
    let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    frame(vec![]);
    frame(vec![egui::Event::PointerMoved(at), click(true)]);
    frame(vec![click(false)]);
    frame(vec![]);
    assert!(torno_ui_kit_next::text_menu_open(&ctx, id));
    for entry in ["text_cut", "text_copy", "text_paste", "text_select_all"] {
        assert!(torno_ui_registry::handle_at(entry).is_some(), "{entry}");
    }
    let escape = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    frame(vec![escape(true)]);
    frame(vec![escape(false)]);
    frame(vec![]);
    assert!(!torno_ui_kit_next::text_menu_open(&ctx, id));
    assert!(!leaked, "nothing behind the menu saw Escape");
    assert_eq!(value, "thread");
}

/// The line index of a long text is kept between frames, so it must follow the text.
#[test]
fn a_long_text_that_changes_is_indexed_again() {
    let ctx = Context::default();
    let shown = |text: &str| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| torno_ui_kit_next::text_lines(ui, "licence", text));
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for _ in 0..3 {
        shown("first\r\nsecond");
    }
    assert_eq!(shown("first\r\nsecond"), ["first", "second"]);
    // Same length, so nothing short of reading the text tells them apart.
    assert_eq!(shown("third\r\nfourth"), ["third", "fourth"]);
    assert_eq!(shown("one"), ["one"]);
    assert!(shown("").is_empty());
}
