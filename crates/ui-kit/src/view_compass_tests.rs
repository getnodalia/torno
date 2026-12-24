use super::*;
use crate::test_support::{context, pointer, raw_frame};
use egui::{Event, RawInput, pos2};

/// From the front: X goes right and Z up.
const FRONT: ViewAxes = ViewAxes { right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], back: [0.0, -1.0, 0.0] };
const CENTRE: Pos2 = pos2(200.0, 200.0);

/// A window of 400 points with the compass in the middle.
struct Rig {
    ctx: egui::Context,
    drag: Drag,
}

impl Rig {
    fn new() -> Self {
        Self { ctx: context(), drag: Drag::default() }
    }

    fn frame(&mut self, at: Pos2, events: Vec<Event>) -> (Option<ViewAction>, Orbit) {
        let mut seen = None;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0));
        raw_frame(&self.ctx, RawInput { screen_rect: Some(screen), events, focused: true, ..Default::default() }, |ui| {
            let orbit = orbit(ui, &mut self.drag, true, |at| at.distance(CENTRE) <= RADIUS);
            let compass = Compass {
                clip: screen,
                centre: CENTRE,
                axes: FRONT,
                hover: Some(at),
                orbiting: orbit.orbiting,
                snap_hint: true,
                home_label: "Home".into(),
            };
            seen = Some((show(ui, &compass), orbit));
        });
        seen.unwrap()
    }

    fn go(&mut self, at: Pos2) -> (Option<ViewAction>, Orbit) {
        self.frame(at, vec![Event::PointerMoved(at)])
    }

    fn click(&mut self, at: Pos2) -> Option<ViewAction> {
        self.go(at);
        let pressed = self.frame(at, pointer(at, true)).0;
        pressed.or(self.frame(at, pointer(at, false)).0)
    }
}

#[test]
fn a_click_asks_for_the_view_of_an_axis_or_home() {
    let mut rig = Rig::new();
    let tips = tips(&FRONT, CENTRE);
    let end = |name| tips.iter().find(|tip| tip.0 == name).unwrap().2;
    assert!(end("x").x > CENTRE.x && end("x").y == CENTRE.y, "X goes right");
    assert!(end("z").y < CENTRE.y && end("z").x == CENTRE.x, "Z goes up");
    assert_eq!(tips.last().unwrap().0, "-y", "the closest one is painted last");
    for name in ["x", "z", "-x"] {
        let direction = AXES.iter().find(|axis| axis.0 == name).unwrap().1;
        assert_eq!(rig.click(end(name)), Some(ViewAction::Snap { axis: name, direction }));
    }
    assert_eq!(rig.click(CENTRE + HOME), Some(ViewAction::Home));
    assert_eq!(rig.click(pos2(20.0, 20.0)), None, "nothing is there");
}

#[test]
fn a_drag_turns_the_view_as_far_as_the_pointer_goes_and_picks_no_axis() {
    let mut rig = Rig::new();
    let start = pos2(180.0, 215.0);
    rig.go(start);
    let (_, pressed) = rig.frame(start, pointer(start, true));
    assert!(pressed.grabbed && pressed.step.is_none());
    let mut travel = (0.0, 0.0);
    for x in [190.0, 200.0, 230.0] {
        let (action, orbit) = rig.go(pos2(x, 205.0));
        assert_eq!(action, None);
        let step = orbit.step.unwrap_or_default();
        travel = (travel.0 + step.dx, travel.1 + step.dy);
        assert!(!step.snap);
    }
    assert_eq!(travel, (50.0, -10.0));
    let end = pos2(230.0, 205.0);
    let (action, released) = rig.frame(end, pointer(end, false));
    assert!(released.released && !released.orbiting && action.is_none());
    assert_eq!(rig.drag, Drag::default());
}

#[test]
fn a_pointer_sent_back_from_the_edge_does_not_make_the_view_jump() {
    for obeyed in [true, false] {
        let mut rig = Rig::new();
        rig.go(CENTRE);
        rig.frame(CENTRE, pointer(CENTRE, true));
        rig.go(pos2(398.0, 200.0));
        assert_eq!(rig.drag.warp, Some(CENTRE), "the edge sends it to the middle");
        // Either the system moves the pointer or it stays where it was.
        let next = if obeyed { CENTRE + vec2(3.0, 0.0) } else { pos2(395.0, 200.0) };
        let step = rig.go(next).1.step.unwrap();
        assert_eq!(step.dx, if obeyed { 3.0 } else { -3.0 });
        assert_eq!(rig.drag.warp.is_none(), obeyed);
    }
}
