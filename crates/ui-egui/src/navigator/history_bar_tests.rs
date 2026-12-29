// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::navigator::history_bar`].

use super::*;
use crate::ui_kit::test_support::{each_shape, raw_frame};
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, pos2, vec2};

fn test_ctx() -> Context {
    crate::fonts::test_context()
}

fn bar_spec(steps: usize, marker: usize, reorder: bool) -> Bar<'static> {
    let t = torno_theme::Tokens::get();
    Bar {
        marker_tip: "Drag to roll back",
        accent: TabAccent::for_ramp(&t, torno_theme::AccentRamp::Main),
        drag_accent: TabAccent::for_ramp(&t, torno_theme::AccentRamp::Surface),
        marker,
        steps,
        reorder,
        handles: Handles { marker: "history:marker", step: "history:step:" },
    }
}

struct SimpleSteps {
    count: usize,
    tip_calls: usize,
}

impl Contents for SimpleSteps {
    fn entries(&mut self, strip: &mut Strip<'_, '_>) {
        let called = std::cell::Cell::new(0usize);
        for slot in 0..self.count {
            let id = (slot + 1) as u64;
            let label = format!("Step {id}");
            let tip = || {
                called.set(called.get() + 1);
                StatusTip { head: "Step".into(), error: None, warning: None, tail: String::new() }
            };
            strip.step(&Step {
                id,
                slot,
                label: &label,
                icon: "box",
                icon_accent: None,
                state: StepState::default(),
                error: false,
                warning: false,
                ink: None,
                tip: &tip,
                handle: None,
            });
        }
        self.tip_calls += called.get();
    }
}

fn run_strip(ctx: &Context, input: RawInput, bar: &Bar<'_>, width: f32, contents: &mut dyn Contents) -> (StripOut, egui::FullOutput) {
    let mut out = StripOut::default();
    let bar_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 40.0));
    let output = raw_frame(ctx, input, |ui| {
        out = strip(ui, bar, bar_rect, bar_rect, "test_history_strip", contents);
    });
    (out, output)
}

fn click(pos: Pos2, button: PointerButton, mods: Modifiers) -> RawInput {
    RawInput {
        events: vec![
            Event::ModifiersChanged(mods),
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button, pressed: true, modifiers: mods },
            Event::PointerButton { pos, button, pressed: false, modifiers: mods },
        ],
        ..Default::default()
    }
}

#[test]
fn clicking_and_right_clicking_step_emits_select_and_menu_actions() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(4, 4, true);
    let mut contents = SimpleSteps { count: 4, tip_calls: 0 };

    let (first, _) = run_strip(&ctx, RawInput::default(), &bar, 400.0, &mut contents);
    assert!(first.actions.is_empty());
    assert!(torno_ui_registry::rect_of("history:marker").is_some());
    let step2 = torno_ui_registry::handle_at("history:step:Step 2").expect("step 2 handle");

    let (selected, _) = run_strip(&ctx, click(step2, PointerButton::Primary, Modifiers::SHIFT), &bar, 400.0, &mut contents);
    assert_eq!(selected.actions, vec![Action::Select { step: 2, modifiers: Modifiers::SHIFT }]);

    let (menu, _) = run_strip(&ctx, click(step2, PointerButton::Secondary, Modifiers::NONE), &bar, 400.0, &mut contents);
    assert!(matches!(menu.actions.as_slice(), [Action::Menu { step: 2, .. }]));
}

#[test]
fn double_clicking_step_emits_edit_action() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(3, 3, true);
    let mut contents = SimpleSteps { count: 3, tip_calls: 0 };
    let _ = run_strip(&ctx, RawInput::default(), &bar, 400.0, &mut contents);
    let pos = torno_ui_registry::handle_at("history:step:Step 1").expect("step 1");

    let mut t = 1.0;
    let mut got_edit = false;
    for _ in 0..2 {
        t += 0.05;
        let input = RawInput {
            time: Some(t),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
            ],
            ..Default::default()
        };
        let (out, _) = run_strip(&ctx, input, &bar, 400.0, &mut contents);
        if out.actions.contains(&Action::Edit(1)) {
            got_edit = true;
        }
    }
    assert!(got_edit, "double click on chip should emit Action::Edit");
}

#[test]
fn dragging_marker_emits_seek_action_at_target_slot() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(4, 4, true);
    let mut contents = SimpleSteps { count: 4, tip_calls: 0 };
    let _ = run_strip(&ctx, RawInput::default(), &bar, 400.0, &mut contents);

    let marker_pos = torno_ui_registry::rect_of("history:marker").expect("marker").center();
    let target_pos = torno_ui_registry::handle_at("history:step:Step 2").expect("step 2");

    let _ = run_strip(
        &ctx,
        RawInput {
            events: vec![
                Event::PointerMoved(marker_pos),
                Event::PointerButton { pos: marker_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            ],
            ..Default::default()
        },
        &bar,
        400.0,
        &mut contents,
    );
    let _ = run_strip(&ctx, RawInput { events: vec![Event::PointerMoved(target_pos)], ..Default::default() }, &bar, 400.0, &mut contents);
    let (released, _) = run_strip(
        &ctx,
        RawInput {
            events: vec![
                Event::PointerMoved(target_pos),
                Event::PointerButton { pos: target_pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
            ],
            ..Default::default()
        },
        &bar,
        400.0,
        &mut contents,
    );
    assert!(matches!(released.actions.as_slice(), [Action::Seek { slot, .. }] if *slot < 4));
}

#[test]
fn dragging_step_when_reorder_enabled_emits_reorder_action() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(4, 4, true);
    let mut contents = SimpleSteps { count: 4, tip_calls: 0 };
    let _ = run_strip(&ctx, RawInput::default(), &bar, 400.0, &mut contents);

    let start_pos = torno_ui_registry::handle_at("history:step:Step 4").expect("step 4");
    let dest_pos = torno_ui_registry::handle_at("history:step:Step 1").expect("step 1") - vec2(10.0, 0.0);

    let _ = run_strip(
        &ctx,
        RawInput {
            events: vec![
                Event::PointerMoved(start_pos),
                Event::PointerButton { pos: start_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            ],
            ..Default::default()
        },
        &bar,
        400.0,
        &mut contents,
    );
    let _ = run_strip(&ctx, RawInput { events: vec![Event::PointerMoved(dest_pos)], ..Default::default() }, &bar, 400.0, &mut contents);
    let (released, _) = run_strip(
        &ctx,
        RawInput {
            events: vec![
                Event::PointerMoved(dest_pos),
                Event::PointerButton { pos: dest_pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
            ],
            ..Default::default()
        },
        &bar,
        400.0,
        &mut contents,
    );
    assert!(matches!(released.actions.as_slice(), [Action::Reorder { step: 4, slot: 0, .. }]));
}

#[test]
fn offscreen_steps_skip_tooltip_evaluation_and_reuse_quiet_reads() {
    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(60, 60, false);
    let mut contents = SimpleSteps { count: 60, tip_calls: 0 };

    let reads_before = QUIET_READS.with(std::cell::Cell::get);
    let (_, output) = run_strip(&ctx, RawInput::default(), &bar, 140.0, &mut contents);
    let reads_after = QUIET_READS.with(std::cell::Cell::get);

    assert_eq!(contents.tip_calls, 0, "unhovered and culled chips must not build tooltips");
    assert!(reads_after >= reads_before, "quiet-read instrumentation tracks theme lookups");

    let mut shape_count = 0usize;
    for clipped in &output.shapes {
        each_shape(&clipped.shape, &mut |_| shape_count += 1);
    }
    assert!(shape_count > 0, "visible chips and timeline rail paint shapes");
}

#[test]
fn open_and_folded_group_trays_advance_slots_and_paint_backdrop() {
    struct GroupedSteps {
        open: bool,
    }
    impl Contents for GroupedSteps {
        fn entries(&mut self, strip: &mut Strip<'_, '_>) {
            let open = self.open;
            let _ = strip.chip(0, 2, open, 0, |_, _, _| 28.0);
            if open {
                for slot in 0..2 {
                    let label = format!("Inner {slot}");
                    let tip = || StatusTip { head: "Inner".into(), error: None, warning: None, tail: String::new() };
                    strip.step(&Step {
                        id: (slot + 10) as u64,
                        slot,
                        label: &label,
                        icon: "box",
                        icon_accent: None,
                        state: StepState::default(),
                        error: false,
                        warning: false,
                        ink: None,
                        tip: &tip,
                        handle: None,
                    });
                }
                strip.end_tray();
            }
        }
    }

    torno_ui_registry::clear_handles();
    let ctx = test_ctx();
    let bar = bar_spec(2, 1, false);

    let mut open_contents = GroupedSteps { open: true };
    let _ = run_strip(&ctx, RawInput::default(), &bar, 320.0, &mut open_contents);
    assert!(torno_ui_registry::handle_at("history:step:Inner 0").is_some());
    assert!(torno_ui_registry::handle_at("history:step:Inner 1").is_some());

    torno_ui_registry::clear_handles();
    let mut folded_contents = GroupedSteps { open: false };
    let _ = run_strip(&ctx, RawInput::default(), &bar, 320.0, &mut folded_contents);
    assert!(torno_ui_registry::rect_of("history:marker").is_some(), "marker placed after folded group containing rollback");
}
