// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input the system keeps for itself. A window move, a native dialog, a compositor gesture or
//! another window can take a press and never tell the app it ended; egui then holds the button
//! down and the 3D view refuses every pick (#16460). The app's raw-input hook runs these before
//! egui sees a frame's events.

use egui::{Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, ViewportCommand, vec2};

/// The press that started a window move or resize.
fn handed_over() -> Id {
    Id::unique("window-press-handed-to-os")
}

/// Asks the system to move or resize the window with the press in progress. The system then owns
/// that press: [`release_press_taken_by_os`] ends it for egui.
pub fn hand_press_to_os(ctx: &Context, command: ViewportCommand) {
    if let Some(at) = ctx.input(|i| i.pointer.interact_pos()) {
        ctx.data_mut(|d| d.insert_temp(handed_over(), at));
    }
    ctx.send_viewport_cmd(command);
}

/// Ends the press given to the system in the last frame, first of all this frame's events. On X11
/// its release never comes; elsewhere it comes later and finds no button down.
pub fn release_press_taken_by_os(ctx: &Context, raw: &mut RawInput) {
    let Some(at) = ctx.data_mut(|d| d.remove_temp::<Pos2>(handed_over())) else { return };
    raw.events.insert(0, release(PointerButton::Primary, at, ctx.input(|i| i.modifiers)));
}

fn release(button: PointerButton, pos: Pos2, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button, pressed: false, modifiers }
}

/// What this module keeps between frames.
#[derive(Clone, Copy, Default)]
struct Doubt {
    /// The window lost the focus or a native dialog was open: whatever is held may be over.
    elsewhere: bool,
    /// The pointer left the window with a button held and nothing has been heard of it since.
    gone_holding: bool,
}

impl Doubt {
    fn id() -> Id {
        Id::unique("window-input-doubt")
    }

    fn load(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp(Self::id())).unwrap_or_default()
    }

    fn store(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Self::id(), self));
    }
}

/// Says that a native dialog has just closed, so a button or a modifier released inside it may
/// still look held.
pub fn mark_input_stale(ctx: &Context) {
    Doubt { elsewhere: true, ..Doubt::load(ctx) }.store(ctx);
}

/// The pointer as egui will know it, followed through a frame's events.
struct Pointer {
    held: Vec<PointerButton>,
    at: Pos2,
    modifiers: Modifiers,
}

impl Pointer {
    fn load(ctx: &Context) -> Self {
        ctx.input(|i| {
            let buttons = [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle];
            Self {
                held: buttons.into_iter().filter(|b| i.pointer.button_down(*b)).collect(),
                at: i.pointer.latest_pos().or(i.pointer.interact_pos()).unwrap_or_default(),
                modifiers: i.modifiers,
            }
        })
    }

    /// Releases the held buttons that `which` picks. The release happens far from the press, so
    /// egui does not take the two for a click on whatever is under the pointer.
    fn let_go(&mut self, which: impl Fn(PointerButton) -> bool, events: &mut Vec<Event>) -> bool {
        let far = self.at + vec2(1000.0, 1000.0);
        let (over, still): (Vec<_>, Vec<_>) = self.held.iter().partition(|b| which(**b));
        self.held = still;
        if !over.is_empty() {
            events.push(Event::PointerMoved(far));
            events.extend(over.iter().map(|b| release(*b, far, self.modifiers)));
        }
        !over.is_empty()
    }
}

/// Ends the presses whose release the app never got:
///
/// - after the window was without the focus or behind a native dialog, everything held, the
///   modifiers included, once it has the focus again;
/// - when the pointer comes back to a window it left with a button held, with no motion reported in
///   between. While a button is held X11, Windows and macOS report the motion outside too, and
///   Wayland keeps the pointer in, so that silence means the system took the press;
/// - when a button that is down is pressed again.
pub fn release_stale_input(ctx: &Context, raw: &mut RawInput) {
    let window = raw.screen_rect.unwrap_or_else(|| ctx.viewport_rect());
    let mut doubt = Doubt::load(ctx);
    let mut pointer = Pointer::load(ctx);
    let mut events = Vec::with_capacity(raw.events.len());
    let settle = |doubt: &mut Doubt, pointer: &mut Pointer, events: &mut Vec<Event>| {
        if doubt.elsewhere && pointer.let_go(|_| true, events) {
            events.push(Event::PointerGone);
        }
        *doubt = Doubt::default();
        events.push(Event::ModifiersChanged(Modifiers::NONE));
    };

    let returns = raw.events.iter().any(|e| matches!(e, Event::WindowFocused(_)));
    if doubt.elsewhere && raw.focused && !returns {
        settle(&mut doubt, &mut pointer, &mut events);
    }
    for event in std::mem::take(&mut raw.events) {
        match event {
            Event::WindowFocused(true) => settle(&mut doubt, &mut pointer, &mut events),
            Event::WindowFocused(false) => doubt.elsewhere = true,
            Event::PointerGone => doubt.gone_holding = !pointer.held.is_empty(),
            Event::PointerMoved(to) => {
                if doubt.gone_holding && window.contains(to) {
                    pointer.let_go(|_| true, &mut events);
                }
                doubt.gone_holding = false;
                pointer.at = to;
            }
            Event::PointerButton { pos, button, pressed, .. } => {
                doubt.gone_holding = false;
                pointer.at = pos;
                if pressed {
                    if pointer.let_go(|b| b == button, &mut events) {
                        events.push(Event::PointerMoved(pos));
                    }
                    pointer.held.push(button);
                } else {
                    pointer.held.retain(|b| *b != button);
                }
            }
            _ => {}
        }
        events.push(event);
    }
    raw.events = events;
    doubt.store(ctx);
}

/// Has the window set its cursor again when the focus or the pointer returns. The app sends a
/// cursor only when it changes, but a Wayland compositor shows the last program's until the window
/// under the pointer sets one; making the cursor visible sends the current one.
pub fn reapply_cursor_on_return(ctx: &Context, raw: &RawInput) {
    let was_away = ctx.input(|i| i.pointer.latest_pos().is_none());
    let back = |event: &Event| match event {
        Event::WindowFocused(focused) => *focused,
        Event::PointerMoved(_) => was_away,
        _ => false,
    };
    if raw.events.iter().any(back) {
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerButton::{Primary, Secondary};
    use egui::{Rect, ViewportId, pos2};
    use std::cell::Cell;

    const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::NONE };

    /// A 400 × 300 window whose frames pass through the hook, with one button at its top left.
    struct Window {
        ctx: Context,
        time: f64,
        clicks: Cell<u32>,
    }

    impl Window {
        fn new() -> Self {
            Self { ctx: crate::fonts::test_context(), time: 0.0, clicks: Cell::new(0) }
        }

        /// One frame; what egui was given after the hook.
        fn frame(&mut self, focused: bool, events: Vec<Event>) -> Vec<Event> {
            self.time += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
            let mut raw = RawInput { screen_rect: Some(screen), time: Some(self.time), events, focused, ..Default::default() };
            release_press_taken_by_os(&self.ctx, &mut raw);
            release_stale_input(&self.ctx, &mut raw);
            let given = raw.events.clone();
            let clicks = &self.clicks;
            let mut out = self.ctx.run_ui(raw, |ui| {
                let button = ui.put(Rect::from_min_size(pos2(20.0, 20.0), vec2(100.0, 40.0)), egui::Button::new("Go"));
                clicks.set(clicks.get() + u32::from(button.clicked()));
            });
            out.textures_delta.clear();
            given
        }

        fn down(&self, button: PointerButton) -> bool {
            self.ctx.input(|i| i.pointer.button_down(button))
        }
    }

    fn press(at: Pos2, button: PointerButton, modifiers: Modifiers) -> Vec<Event> {
        vec![Event::PointerMoved(at), Event::ModifiersChanged(modifiers), Event::PointerButton { pos: at, button, pressed: true, modifiers }]
    }

    #[test]
    fn what_was_held_when_the_focus_went_is_let_go_when_it_returns() {
        let mut w = Window::new();
        w.frame(true, press(pos2(50.0, 40.0), Primary, CTRL));
        w.frame(false, vec![Event::PointerGone, Event::WindowFocused(false)]);
        w.frame(false, vec![]);
        assert!(w.down(Primary), "nothing is assumed while the window is behind");
        w.frame(true, vec![Event::WindowFocused(true)]);
        assert!(!w.down(Primary) && w.ctx.input(|i| i.modifiers.is_none()));
        assert_eq!(w.clicks.get(), 0, "ending the press is not a click on the button under it");
        assert_eq!(w.frame(true, vec![]), [], "and it happens once");
    }

    #[test]
    fn a_native_dialog_that_closed_leaves_nothing_held() {
        let mut w = Window::new();
        w.frame(true, press(pos2(200.0, 200.0), Primary, CTRL));
        w.frame(true, vec![]);
        assert!(w.down(Primary), "a long press is still a press");
        mark_input_stale(&w.ctx);
        w.frame(true, vec![]);
        assert!(!w.down(Primary) && w.ctx.input(|i| i.modifiers.is_none()));
    }

    #[test]
    fn a_new_press_survives_the_focus_coming_back() {
        let mut w = Window::new();
        w.frame(true, press(pos2(200.0, 200.0), Primary, CTRL));
        let mut events = vec![Event::WindowFocused(false), Event::WindowFocused(true)];
        events.extend(press(pos2(300.0, 100.0), Primary, Modifiers::NONE));
        w.frame(true, events);
        assert!(w.down(Primary));
        assert_eq!(w.frame(true, vec![]), []);
        assert!(w.down(Primary));
        assert_eq!(w.ctx.input(|i| i.pointer.press_origin()), Some(pos2(300.0, 100.0)), "it is the new one");
    }

    #[test]
    fn a_pointer_that_vanished_mid_press_comes_back_free() {
        let mut w = Window::new();
        w.frame(true, press(pos2(50.0, 40.0), Primary, Modifiers::NONE));
        w.frame(true, vec![Event::PointerGone]);
        assert!(w.down(Primary));
        w.frame(true, vec![Event::PointerMoved(pos2(70.0, 40.0))]);
        assert!(!w.down(Primary));
        assert_eq!(w.ctx.input(|i| i.pointer.latest_pos()), Some(pos2(70.0, 40.0)));
        assert_eq!(w.clicks.get(), 0);
    }

    #[test]
    fn a_drag_followed_outside_the_window_goes_on() {
        let mut w = Window::new();
        w.frame(true, press(pos2(200.0, 200.0), Primary, Modifiers::NONE));
        w.frame(true, vec![Event::PointerGone, Event::PointerMoved(pos2(480.0, 200.0))]);
        w.frame(true, vec![Event::PointerMoved(pos2(300.0, 200.0))]);
        assert!(w.down(Primary));
    }

    #[test]
    fn pressing_a_button_that_is_down_starts_a_new_press() {
        let mut w = Window::new();
        w.frame(true, press(pos2(40.0, 40.0), Secondary, Modifiers::NONE));
        w.frame(true, press(pos2(200.0, 200.0), Secondary, Modifiers::NONE));
        assert!(w.down(Secondary));
        assert_eq!(w.ctx.input(|i| i.pointer.press_origin()), Some(pos2(200.0, 200.0)));
        w.frame(true, vec![release(Secondary, pos2(200.0, 200.0), Modifiers::NONE)]);
        assert!(!w.down(Secondary));
    }

    #[test]
    fn a_press_given_to_the_system_ends_in_the_next_frame() {
        let mut w = Window::new();
        w.frame(true, press(pos2(200.0, 200.0), Primary, Modifiers::NONE));
        hand_press_to_os(&w.ctx, ViewportCommand::StartDrag);
        w.frame(true, vec![]);
        assert!(!w.down(Primary));
        assert_eq!(w.frame(true, vec![]), []);
    }

    #[test]
    fn the_cursor_is_sent_again_when_the_focus_or_the_pointer_returns() {
        let ctx = crate::fonts::test_context();
        let sent = |event: Event| {
            let raw = RawInput { time: Some(0.1), events: vec![event], ..Default::default() };
            reapply_cursor_on_return(&ctx, &raw);
            let mut out = ctx.run_ui(raw, |_| {});
            out.textures_delta.clear();
            let commands = out.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default();
            commands.contains(&ViewportCommand::CursorVisible(true))
        };
        assert!(sent(Event::PointerMoved(pos2(5.0, 5.0))), "the pointer enters");
        assert!(!sent(Event::PointerMoved(pos2(6.0, 6.0))), "and moves about");
        assert!(!sent(Event::WindowFocused(false)));
        assert!(sent(Event::WindowFocused(true)));
    }
}
