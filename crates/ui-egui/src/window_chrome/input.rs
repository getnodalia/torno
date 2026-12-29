// SPDX-License-Identifier: MIT OR Apache-2.0
//! OS-handed pointer release, stale input recovery across focus/dialog transitions, and cursor reapplication.

use egui::{Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, ViewportCommand, vec2};

const BUTTONS: [PointerButton; 3] = [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle];
const FAR_OFFSET: f32 = 1000.0;

#[derive(Clone, Copy, Default)]
struct InputDoubt {
    elsewhere: bool,
    gone_holding: bool,
}

fn os_press_key() -> Id {
    Id::unique("window-press-handed-to-os")
}

fn doubt_key() -> Id {
    Id::unique("window-input-doubt")
}

/// Transfers an active primary press to the OS (e.g. `StartDrag` or `BeginResize`) and records
/// its position so the next frame cleanly releases egui's held button state.
pub fn hand_press_to_os(ctx: &Context, command: ViewportCommand) {
    if let Some(pos) = ctx.input(|input| input.pointer.interact_pos()) {
        ctx.data_mut(|data| data.insert_temp(os_press_key(), pos));
    }
    ctx.send_viewport_cmd(command);
}

/// Injects a matching primary release at the front of `raw.events` when the prior frame handed
/// pointer capture to the OS.
pub fn release_press_taken_by_os(ctx: &Context, raw: &mut RawInput) {
    let handed: Option<Pos2> = ctx.data_mut(|data| data.remove_temp(os_press_key()));
    if let Some(pos) = handed {
        let modifiers = ctx.input(|input| input.modifiers);
        raw.events.insert(0, Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers });
    }
}

/// Marks pointer and modifier state as potentially stale (for example after a blocking native dialog).
pub fn mark_input_stale(ctx: &Context) {
    let mut doubt: InputDoubt = ctx.data(|data| data.get_temp(doubt_key())).unwrap_or_default();
    doubt.elsewhere = true;
    ctx.data_mut(|data| data.insert_temp(doubt_key(), doubt));
}

fn release_matching(
    out: &mut Vec<Event>,
    held: &mut Vec<PointerButton>,
    at: Pos2,
    modifiers: Modifiers,
    predicate: impl Fn(PointerButton) -> bool,
) -> bool {
    let mut released = Vec::new();
    let mut remaining = Vec::new();
    for button in held.drain(..) {
        if predicate(button) {
            released.push(button);
        } else {
            remaining.push(button);
        }
    }
    *held = remaining;
    if released.is_empty() {
        return false;
    }
    let far = at + vec2(FAR_OFFSET, FAR_OFFSET);
    out.push(Event::PointerMoved(far));
    for button in released {
        out.push(Event::PointerButton { pos: far, button, pressed: false, modifiers });
    }
    true
}

fn settle_stale(out: &mut Vec<Event>, doubt: &mut InputDoubt, held: &mut Vec<PointerButton>, at: Pos2, modifiers: Modifiers) {
    if doubt.elsewhere && release_matching(out, held, at, modifiers, |_| true) {
        out.push(Event::PointerGone);
    }
    doubt.elsewhere = false;
    doubt.gone_holding = false;
    out.push(Event::ModifiersChanged(Modifiers::NONE));
}

/// Rewrites `raw.events` to release stale buttons/modifiers without generating spurious clicks
/// after focus loss, native dialogs, or pointers that disappeared mid-press.
pub fn release_stale_input(ctx: &Context, raw: &mut RawInput) {
    let window = raw.screen_rect.unwrap_or_else(|| ctx.viewport_rect());
    let mut doubt: InputDoubt = ctx.data(|data| data.get_temp(doubt_key())).unwrap_or_default();
    let (mut held, mut at, modifiers) = ctx.input(|input| {
        let down: Vec<PointerButton> = BUTTONS.into_iter().filter(|&b| input.pointer.button_down(b)).collect();
        let pos = input.pointer.latest_pos().or(input.pointer.interact_pos()).unwrap_or_default();
        (down, pos, input.modifiers)
    });

    let mut rewritten = Vec::with_capacity(raw.events.len() + 4);
    let has_focus_event = raw.events.iter().any(|event| matches!(event, Event::WindowFocused(_)));
    if doubt.elsewhere && raw.focused && !has_focus_event {
        settle_stale(&mut rewritten, &mut doubt, &mut held, at, modifiers);
    }

    for event in raw.events.drain(..) {
        match &event {
            Event::WindowFocused(true) => {
                settle_stale(&mut rewritten, &mut doubt, &mut held, at, modifiers);
            }
            Event::WindowFocused(false) => {
                doubt.elsewhere = true;
            }
            Event::PointerGone => {
                doubt.gone_holding = !held.is_empty();
            }
            Event::PointerMoved(to) => {
                if doubt.gone_holding && window.contains(*to) {
                    release_matching(&mut rewritten, &mut held, at, modifiers, |_| true);
                }
                doubt.gone_holding = false;
                at = *to;
            }
            Event::PointerButton { pos, button, pressed, .. } => {
                doubt.gone_holding = false;
                at = *pos;
                if *pressed {
                    if release_matching(&mut rewritten, &mut held, at, modifiers, |b| b == *button) {
                        rewritten.push(Event::PointerMoved(*pos));
                    }
                    held.push(*button);
                } else {
                    held.retain(|b| b != button);
                }
            }
            _ => {}
        }
        rewritten.push(event);
    }

    raw.events = rewritten;
    ctx.data_mut(|data| data.insert_temp(doubt_key(), doubt));
}

/// Ensures the OS cursor becomes visible again when focus or the pointer returns to the window.
pub fn reapply_cursor_on_return(ctx: &Context, raw: &RawInput) {
    let was_away = ctx.input(|input| input.pointer.latest_pos().is_none());
    let returned =
        raw.events.iter().any(|event| matches!(event, Event::WindowFocused(true)) || (was_away && matches!(event, Event::PointerMoved(_))));
    if returned {
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, Sense, pos2};

    fn frame(ctx: &Context, focused: bool, events: Vec<Event>, clicks: &mut usize) -> (Vec<Event>, Vec<ViewportCommand>) {
        let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), focused, events, ..Default::default() };
        release_press_taken_by_os(ctx, &mut raw);
        release_stale_input(ctx, &mut raw);
        reapply_cursor_on_return(ctx, &raw);
        let fed = raw.events.clone();
        let mut out = ctx.run_ui(raw, |ui| {
            let r = ui.interact(Rect::from_min_size(pos2(20.0, 20.0), vec2(100.0, 80.0)), Id::unique("test-widget"), Sense::click());
            if r.clicked() {
                *clicks += 1;
            }
        });
        out.textures_delta.clear();
        let cmds = out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default();
        (fed, cmds)
    }

    fn press(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton { pos, button, pressed, modifiers }
    }

    #[test]
    fn what_was_held_when_the_focus_went_is_let_go_when_it_returns() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(
            &ctx,
            true,
            vec![Event::PointerMoved(at), Event::ModifiersChanged(Modifiers::CTRL), press(at, PointerButton::Primary, true, Modifiers::CTRL)],
            &mut clicks,
        );
        frame(&ctx, false, vec![Event::PointerGone, Event::WindowFocused(false)], &mut clicks);
        frame(&ctx, false, vec![], &mut clicks);
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        frame(&ctx, true, vec![Event::WindowFocused(true)], &mut clicks);
        assert!(!ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        assert_eq!(ctx.input(|i| i.modifiers), Modifiers::NONE);
        assert_eq!(clicks, 0);
        let (fed, _) = frame(&ctx, true, vec![], &mut clicks);
        assert!(fed.is_empty());
    }

    #[test]
    fn a_native_dialog_that_closed_leaves_nothing_held() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(
            &ctx,
            true,
            vec![Event::PointerMoved(at), Event::ModifiersChanged(Modifiers::CTRL), press(at, PointerButton::Primary, true, Modifiers::CTRL)],
            &mut clicks,
        );
        frame(&ctx, true, vec![], &mut clicks);
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        mark_input_stale(&ctx);
        frame(&ctx, true, vec![], &mut clicks);
        assert!(!ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        assert_eq!(ctx.input(|i| i.modifiers), Modifiers::NONE);
    }

    #[test]
    fn a_new_press_survives_the_focus_coming_back() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(
            &ctx,
            true,
            vec![Event::PointerMoved(at), Event::ModifiersChanged(Modifiers::CTRL), press(at, PointerButton::Primary, true, Modifiers::CTRL)],
            &mut clicks,
        );
        let next = pos2(300.0, 100.0);
        frame(
            &ctx,
            true,
            vec![
                Event::WindowFocused(false),
                Event::WindowFocused(true),
                Event::PointerMoved(next),
                press(next, PointerButton::Primary, true, Modifiers::NONE),
            ],
            &mut clicks,
        );
        let (fed, _) = frame(&ctx, true, vec![], &mut clicks);
        assert!(fed.is_empty());
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        assert_eq!(ctx.input(|i| i.pointer.press_origin()), Some(next));
    }

    #[test]
    fn a_pointer_that_vanished_mid_press_comes_back_free() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(&ctx, true, vec![Event::PointerMoved(at), press(at, PointerButton::Primary, true, Modifiers::NONE)], &mut clicks);
        frame(&ctx, true, vec![Event::PointerGone], &mut clicks);
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        frame(&ctx, true, vec![Event::PointerMoved(pos2(70.0, 40.0))], &mut clicks);
        assert!(!ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        assert_eq!(ctx.input(|i| i.pointer.latest_pos()), Some(pos2(70.0, 40.0)));
        assert_eq!(clicks, 0);
    }

    #[test]
    fn a_drag_followed_outside_the_window_goes_on() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(&ctx, true, vec![Event::PointerMoved(at), press(at, PointerButton::Primary, true, Modifiers::NONE)], &mut clicks);
        frame(&ctx, true, vec![Event::PointerGone, Event::PointerMoved(pos2(480.0, 200.0))], &mut clicks);
        frame(&ctx, true, vec![Event::PointerMoved(pos2(300.0, 200.0))], &mut clicks);
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
    }

    #[test]
    fn pressing_a_button_that_is_down_starts_a_new_press() {
        let ctx = Context::default();
        let mut clicks = 0;
        let first = pos2(40.0, 40.0);
        let second = pos2(200.0, 200.0);
        frame(&ctx, true, vec![Event::PointerMoved(first), press(first, PointerButton::Secondary, true, Modifiers::NONE)], &mut clicks);
        frame(&ctx, true, vec![Event::PointerMoved(second), press(second, PointerButton::Secondary, true, Modifiers::NONE)], &mut clicks);
        assert!(ctx.input(|i| i.pointer.button_down(PointerButton::Secondary)));
        assert_eq!(ctx.input(|i| i.pointer.press_origin()), Some(second));
        frame(&ctx, true, vec![press(second, PointerButton::Secondary, false, Modifiers::NONE)], &mut clicks);
        assert!(!ctx.input(|i| i.pointer.button_down(PointerButton::Secondary)));
    }

    #[test]
    fn a_press_given_to_the_system_ends_in_the_next_frame() {
        let ctx = Context::default();
        let mut clicks = 0;
        let at = pos2(50.0, 50.0);
        frame(&ctx, true, vec![Event::PointerMoved(at), press(at, PointerButton::Primary, true, Modifiers::NONE)], &mut clicks);
        hand_press_to_os(&ctx, ViewportCommand::StartDrag);
        frame(&ctx, true, vec![], &mut clicks);
        assert!(!ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
        let (fed, _) = frame(&ctx, true, vec![], &mut clicks);
        assert!(fed.is_empty());
    }

    #[test]
    fn the_cursor_is_sent_again_when_the_focus_or_the_pointer_returns() {
        let ctx = Context::default();
        let mut clicks = 0;
        let (_, cmds1) = frame(&ctx, true, vec![Event::PointerMoved(pos2(5.0, 5.0))], &mut clicks);
        assert!(cmds1.contains(&ViewportCommand::CursorVisible(true)));
        let (_, cmds2) = frame(&ctx, true, vec![Event::PointerMoved(pos2(6.0, 6.0))], &mut clicks);
        assert!(!cmds2.contains(&ViewportCommand::CursorVisible(true)));
        let (_, cmds3) = frame(&ctx, false, vec![Event::WindowFocused(false)], &mut clicks);
        assert!(!cmds3.contains(&ViewportCommand::CursorVisible(true)));
        let (_, cmds4) = frame(&ctx, true, vec![Event::WindowFocused(true)], &mut clicks);
        assert!(cmds4.contains(&ViewportCommand::CursorVisible(true)));
    }
}
