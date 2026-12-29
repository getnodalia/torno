// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::ribbon`] responsive fitting, label wrapping, grid layout,
//! tooltip delay, and row interactions.

use super::*;
use crate::ui_kit::test_support::{context, raw_frame, text_shapes};
use egui::{Event, Modifiers, PointerButton, RawInput};

fn standard_panel(count: usize) -> PanelSize {
    PanelSize { buttons: (0..count).map(|_| ButtonSize { width: 68.0, min_width: BUTTON_MIN_WIDTH }).collect() }
}

fn fixed_panel(width: f32) -> PanelSize {
    PanelSize { buttons: vec![ButtonSize { width, min_width: width }] }
}

fn test_handles() -> Handles<'static> {
    Handles {
        button: &["btn:"],
        button_rect: "btn_rect:",
        split: "split:",
        cell: &["cell:"],
        collapsed: "collapsed:",
        section: "section:",
        section_target: "section_target:",
        group: "group:",
        running: "running:",
        reveal: "reveal",
        more: "more",
        more_row: "more_row:",
        collapsed_count: "count:collapsed",
        more_count: "count:more",
        trimmed_count: "count:trimmed",
        drag: "drag",
        drag_remove: "drag_remove",
    }
}

#[test]
fn fit_shows_all_buttons_when_room_is_ample_and_handles_zero_and_nan() {
    let panels = vec![standard_panel(3), standard_panel(2), fixed_panel(GALLERY_WIDTH)];
    let full: f32 = panels.iter().map(|p| Plan::full(p).width() + PANEL_GAP).sum();
    let plans = fit(&panels, full + 40.0);
    assert_eq!(plans.len(), 3);
    assert!(plans.iter().all(|p| p.fit == Fit::Buttons));
    assert_eq!(plans[0].shown, 3);
    assert_eq!(plans[1].shown, 2);

    let zero = fit(&panels, 0.0);
    assert!(zero.iter().all(|p| p.fit == Fit::More));

    let nan = fit(&panels, f32::NAN);
    assert_eq!(nan.len(), panels.len());
}

#[test]
fn fit_shrinks_trims_collapses_and_overflows_monotonically_without_overrun() {
    let panels = vec![standard_panel(4), standard_panel(3), fixed_panel(GALLERY_WIDTH), standard_panel(2)];
    let mut prev_more = 0usize;

    for step in (0..=900).rev().step_by(15) {
        let room = step as f32;
        let plans = fit(&panels, room);
        let more_count = plans.iter().filter(|p| p.fit == Fit::More).count();
        assert!(more_count >= prev_more, "decreasing room must not move panels back out of More at {room}");
        prev_more = more_count;

        let visible = plans.iter().any(|p| p.fit != Fit::More);
        if visible {
            let reserved = if more_count > 0 { MORE_ROOM } else { 0.0 };
            assert!(used(&plans) + reserved <= room + 0.01, "overran room {room}: used={} reserved={reserved}", used(&plans));
        }
        for plan in &plans {
            if plan.fit == Fit::Buttons {
                assert!(plan.shown >= 1, "non-empty visible panel must show at least one button");
            }
        }
    }
}

#[test]
fn cjk_word_break_splits_only_between_natural_script_boundaries() {
    let s = "新規スケッチ";
    let split = "新規".len();
    assert!(cjk_word_break(s, split));
    assert!(!cjk_word_break(s, "新".len()));

    let surf = "サーフェスロフト";
    assert!(cjk_word_break(surf, "サーフェス".len()));

    let drive = "ジョイントを駆動";
    assert!(cjk_word_break(drive, "ジョイントを".len()));
    assert!(!cjk_word_break(drive, 0));
    assert!(!cjk_word_break(drive, drive.len()));
}

#[test]
fn button_lines_wraps_at_word_boundaries_and_ellipsizes_long_single_words() {
    let ctx = context();
    let _ = raw_frame(&ctx, RawInput::default(), |ui| {
        let painter = ui.painter();
        let explicit = label_lines(painter, "Extrude\nFace", 50.0);
        assert_eq!(explicit, vec!["Extrude", "Face"]);

        let two = button_lines(painter, "Offset Plane", 56.0);
        assert!(two.len() <= 2);
        for line in &two {
            assert!(label_width(painter, line) <= 56.0 + 0.1);
        }

        let long_word = button_lines(painter, "Supercalifragilisticexpialidocious", 48.0);
        assert_eq!(long_word.len(), 1);
        assert!(long_word[0].ends_with('\u{2026}'));
        assert!(label_width(painter, &long_word[0]) <= 48.0 + 0.1);

        let whole = Rect::from_min_size(pos2(0.0, 0.0), vec2(64.0, BUTTON_HEIGHT));
        assert_eq!(label_top(whole, 12.0), BUTTON_LABEL_TOP);
        assert!(label_top(whole, 30.0) <= BUTTON_HEIGHT - BUTTON_LABEL_BOTTOM - 30.0 + 0.01);
    });
}

#[test]
fn grid_layout_switches_between_side_by_side_and_stacked_sections() {
    let entries = [(Some("Solid"), "box"), (None, "cylinder"), (None, "sphere"), (Some("Modify"), "fillet"), (None, "chamfer"), (None, "delete")];

    let wide = grid_layout(&entries, &["delete"], 600.0);
    assert_eq!(wide.cells.len(), entries.len());
    assert_eq!(wide.headings.len(), 2);
    assert_eq!(wide.separators.len(), 2, "two headed groups plus loose delete section");
    assert!(wide.headings[1].0.x > wide.headings[0].0.x, "side-by-side groups advance horizontally");

    let narrow = grid_layout(&entries, &["delete"], GRID_CELL * 3.0);
    assert!(narrow.separators.is_empty(), "stacked layout emits no vertical separators");
    assert!(narrow.headings[1].0.y > narrow.headings[0].0.y, "stacked headings advance vertically");
}

#[test]
fn grid_step_navigates_and_wraps_across_rows_and_columns() {
    let coords = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 2)];
    let enabled = [0, 1, 2, 3, 4];

    assert_eq!(grid_step(&coords, &[], None, GridKey::Right), None);
    assert_eq!(grid_step(&coords, &enabled, None, GridKey::Right), Some(0));
    assert_eq!(grid_step(&coords, &enabled, None, GridKey::Left), Some(4));
    assert_eq!(grid_step(&coords, &enabled, Some(4), GridKey::Right), Some(0));
    assert_eq!(grid_step(&coords, &enabled, Some(0), GridKey::Left), Some(4));
    // Down from (0, 1) lands on nearest column in row 1: (1, 0) or (1, 2) both distance 1 -> first match (index 3)
    assert_eq!(grid_step(&coords, &enabled, Some(1), GridKey::Down), Some(3));
    // Up from (0, 2) wraps to bottom row (row 1) closest column -> (1, 2) at index 4
    assert_eq!(grid_step(&coords, &enabled, Some(2), GridKey::Up), Some(4));
}

#[test]
fn heading_font_stays_smaller_than_caption_and_gallery_columns_match_mode() {
    assert!(heading_font().size < torno_theme::Tokens::get().font_caption);
    assert_eq!(gallery_columns(true, 4), 3);
    assert_eq!(gallery_columns(true, 8), 4);
    assert_eq!(gallery_columns(false, 4), 6);
    assert_eq!(gallery_columns(false, 9), 9);
}

#[test]
fn menu_tip_waits_full_delay_independently_for_each_newly_hovered_row() {
    let ctx = context();
    let menu = Rect::from_min_size(pos2(20.0, 20.0), vec2(220.0, 120.0));

    let step = |time: f64, pos: Pos2| -> (Option<Rect>, Option<Rect>, Rect, Rect) {
        let mut t1 = None;
        let mut t2 = None;
        let mut r1 = Rect::NOTHING;
        let mut r2 = Rect::NOTHING;
        let input = RawInput { time: Some(time), events: vec![Event::PointerMoved(pos)], ..Default::default() };
        let _ = raw_frame(&ctx, input, |ui| {
            ui.style_mut().interaction.tooltip_delay = 0.5;
            let (a, ra) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::click());
            let (b, rb) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::click());
            r1 = a;
            r2 = b;
            t1 = menu_tip(ui, menu, &ra, |ui| {
                ui.label("First");
            });
            t2 = menu_tip(ui, menu, &rb, |ui| {
                ui.label("Second");
            });
        });
        (t1, t2, r1, r2)
    };

    let (_, _, r1, r2) = step(1.0, pos2(0.0, 0.0));
    let (a0, _, _, _) = step(1.0, r1.center());
    assert!(a0.is_none(), "delay not elapsed yet");
    let (a1, _, _, _) = step(1.6, r1.center());
    assert!(a1.is_some(), "tip opens after delay");

    // Moving straight to row 2 must wait the full delay again
    let (_, b0, _, _) = step(1.7, r2.center());
    assert!(b0.is_none(), "newly hovered row waits full delay");
    let (_, b1, _, _) = step(2.3, r2.center());
    assert!(b1.is_some(), "row 2 tip opens after its own delay");
}

#[test]
fn show_renders_buttons_section_click_and_overflow_menu_cleanly() {
    torno_ui_registry::clear_handles();
    let ctx = context();
    let accent = TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Main);
    let make_btn = |id: &'static str, label: &'static str| Button {
        id,
        run: id,
        label,
        name: label,
        icon: "box",
        size: ButtonSize { width: 64.0, min_width: BUTTON_MIN_WIDTH },
        enabled: true,
        planned: false,
        pressed: false,
        exit: false,
        split: None,
        app_paints: false,
        covers: &[],
    };

    let run_bar = |input: RawInput, width: f32| -> (Out, Vec<String>) {
        let mut out = Out { actions: Vec::new(), groups: Vec::new(), buttons: Vec::new() };
        let output = raw_frame(&ctx, input, |ui| {
            let row = Row {
                groups: vec![
                    Group {
                        key: "CREATE",
                        name: "Create",
                        label: "CREATE",
                        tip: "Create tools",
                        buttons: vec![make_btn("solid.box", "Box"), make_btn("solid.cylinder", "Cylinder")],
                        cells: Vec::new(),
                        commands: vec!["solid.box", "solid.cylinder", "solid.sphere"],
                        icon: Some("box"),
                        enabled: true,
                        open: false,
                        running: Some("solid.sphere"),
                        more: vec![MoreRow { id: "solid.box", label: "Box", icon: "box", shortcut: "", enabled: true, checked: None, hint: None }],
                    },
                    Group {
                        key: "MODIFY",
                        name: "Modify",
                        label: "MODIFY",
                        tip: "Modify tools",
                        buttons: vec![make_btn("solid.fillet", "Fillet")],
                        cells: Vec::new(),
                        commands: vec!["solid.fillet"],
                        icon: Some("fillet"),
                        enabled: true,
                        open: false,
                        running: None,
                        more: Vec::new(),
                    },
                ],
                labels: true,
                accent,
                exit: false,
                reveal: None,
                more_tip: "More panels",
                handles: test_handles(),
            };
            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, GROUP_HEIGHT));
            out = show(ui, &row, rect, &mut |_, _| false);
        });
        let texts = text_shapes(&output).into_iter().map(|t| t.galley.text().to_owned()).collect();
        (out, texts)
    };

    let (wide, texts) = run_bar(RawInput::default(), 500.0);
    assert_eq!(wide.groups.len(), 2);
    assert_eq!(wide.buttons.len(), 3);
    assert!(texts.iter().any(|t| t.contains("Box")));
    assert!(torno_ui_registry::rect_of("running:CREATE").is_some(), "hidden running command highlights section");

    let box_pos = torno_ui_registry::handle_at("btn:solid.box").expect("box button handle");
    let click = RawInput {
        events: vec![
            Event::PointerMoved(box_pos),
            Event::PointerButton { pos: box_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos: box_pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ],
        ..Default::default()
    };
    let (clicked, _) = run_bar(click, 500.0);
    assert!(matches!(clicked.actions.as_slice(), [Action::Run { id, place: Place::Button, .. }] if id == "solid.box"));

    let (tiny, _) = run_bar(RawInput::default(), 130.0);
    assert!(tiny.groups.len() < 2, "narrow ribbon overflows trailing group to More");
    assert!(torno_ui_registry::rect_of("more").is_some());
}
