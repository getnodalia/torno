// SPDX-License-Identifier: MIT OR Apache-2.0
//! 3D viewport axis compass widget with snap-to-axis tips, home button, and edge-wrapping orbit drag.

use egui::{CursorIcon, Pos2, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_target};

use crate::{BackingTooltipExt as _, icons};

/// The six signed principal axes in canonical compass order.
pub const AXES: [(&str, [f64; 3]); 6] = [
    ("x", [1.0, 0.0, 0.0]),
    ("-x", [-1.0, 0.0, 0.0]),
    ("y", [0.0, 1.0, 0.0]),
    ("-y", [0.0, -1.0, 0.0]),
    ("z", [0.0, 0.0, 1.0]),
    ("-z", [0.0, 0.0, -1.0]),
];

/// Projected tip radius in points (`38.0 * 0.84`).
const REACH: f64 = 38.0 * 0.84;
/// Outer compass disc radius in points.
const RADIUS: f32 = 49.5;
/// Offset of the home chip from the compass center.
const HOME: Vec2 = vec2(-37.0, -37.0);
/// Radius of the home chip disc.
const HOME_RADIUS: f32 = 12.0;
/// Viewport edge margin that triggers cursor re-centering during orbit drags.
const EDGE: f32 = 6.0;

/// Orthonormal camera basis vectors in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAxes {
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub back: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl ViewAxes {
    /// Projects a world-space direction into screen-plane `(right, down)` and depth along `back`.
    pub fn pose(&self, direction: [f64; 3]) -> ([f64; 2], f64) {
        ([dot(direction, self.right), -dot(direction, self.up)], dot(direction, self.back))
    }
}

/// Projected compass tip: `(name, world_direction, screen_position, depth)`.
pub type Tip = (&'static str, [f64; 3], Pos2, f64);

/// Action emitted when the user clicks an axis tip or the home chip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewAction {
    Snap { axis: &'static str, direction: [f64; 3] },
    Home,
}

/// Incremental pointer displacement reported during a compass orbit drag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbitStep {
    pub dx: f64,
    pub dy: f64,
    pub snap: bool,
}

/// Render descriptor for the viewport axis compass.
#[derive(Clone, Debug)]
pub struct Compass {
    pub clip: Rect,
    pub centre: Pos2,
    pub axes: ViewAxes,
    pub hover: Option<Pos2>,
    pub orbiting: bool,
    pub snap_hint: bool,
    pub home_label: String,
}

/// Persistent drag and edge-warp state for [`orbit`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag {
    pub at: Option<Pos2>,
    pub warp: Option<Pos2>,
}

impl Drag {
    fn origin(&mut self, last: Pos2, at: Pos2) -> Pos2 {
        if let Some(sent) = self.warp
            && at.distance(sent) <= at.distance(last)
        {
            self.warp = None;
            sent
        } else {
            last
        }
    }
}

/// Per-frame output of [`orbit`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orbit {
    pub grabbed: bool,
    pub released: bool,
    pub orbiting: bool,
    pub step: Option<OrbitStep>,
}

/// Converts a normalized screen-plane `(right, down)` direction to a point offset from center.
pub fn tip_offset([right, down]: [f64; 2]) -> Vec2 {
    vec2((right * REACH) as f32, (down * REACH) as f32)
}

/// Projects all six principal axes and sorts them farthest-to-closest by depth.
pub fn tips(axes: &ViewAxes, centre: Pos2) -> Vec<Tip> {
    let mut projected: Vec<Tip> = AXES
        .into_iter()
        .map(|(name, direction)| {
            let (place, depth) = axes.pose(direction);
            (name, direction, centre + tip_offset(place), depth)
        })
        .collect();
    projected.sort_by(|a, b| a.3.total_cmp(&b.3));
    projected
}

/// Returns the index of the front-most tip hit by `at`, if any.
pub fn hit(tips: &[Tip], at: Pos2) -> Option<usize> {
    let radius = icons::glyphs::axis_radius();
    tips.iter().rposition(|tip| tip.2.distance(at) <= radius)
}

/// Paints the compass and home chip, returning any clicked [`ViewAction`].
pub fn show(ui: &mut Ui, compass: &Compass) -> Option<ViewAction> {
    let t = Tokens::get();
    let projected = tips(&compass.axes, compass.centre);
    let inside = compass.hover.filter(|at| at.distance(compass.centre) <= RADIUS);
    let pointed = compass.hover.filter(|_| !compass.orbiting).and_then(|at| Some((at, hit(&projected, at)?)));
    let lit = pointed.and_then(|(_, index)| projected.get(index).map(|tip| tip.0));

    let ground = if inside.is_some() || compass.orbiting { 1.0 } else { 0.4 };
    let painter = ui.painter_at(compass.clip);
    painter.circle_filled(compass.centre, RADIUS, t.overlay.gamma_multiply(ground));

    let mid = projected.len() / 2;
    let (behind, before) = projected.split_at(mid);
    for &(name, direction, at, depth) in behind {
        icons::glyphs::axis_tip(&painter, compass.centre, name, direction, at, depth, lit == Some(name), t);
        publish_handle(&format!("axis_view:{name}"), at);
    }
    painter.circle_filled(compass.centre, t.space_4, t.text);
    for &(name, direction, at, depth) in before {
        icons::glyphs::axis_tip(&painter, compass.centre, name, direction, at, depth, lit == Some(name), t);
        publish_handle(&format!("axis_view:{name}"), at);
    }
    publish_count("axis_view_highlights", if lit.is_some() { 1.0 } else { 0.0 });

    let home_rect = Rect::from_center_size(compass.centre + HOME, Vec2::splat(t.space_16 + t.space_2));
    publish_target("axis_view:home", home_rect);
    let home = ui.interact(home_rect, ui.scope_id().with("axis_view_home"), Sense::click());
    let home_hovered = home.hovered();
    painter.circle_filled(home_rect.center(), HOME_RADIUS, t.overlay.gamma_multiply(if home_hovered { 1.0 } else { 0.6 }));
    if home_hovered {
        painter.circle(home_rect.center(), HOME_RADIUS, t.hover, Stroke::NONE);
    }
    icons::paint_icon(&painter, home_rect, "home", f32::from(t.icon.a()) / 255.0);
    let home = home.backing_on_hover_text(&compass.home_label);

    if home_hovered || lit.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    } else if compass.orbiting {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if inside.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }

    if home.clicked() {
        return Some(ViewAction::Home);
    }

    if let Some((at, index)) = pointed
        && let Some(&(axis, direction, _, _)) = projected.get(index)
    {
        publish_handle(&format!("axis_view_hover:{axis}"), at);
        let tip_id = if compass.snap_hint { "ui.view_compass_tip_snap" } else { "ui.view_compass_tip" };
        let upper = axis.to_uppercase();
        let tooltip = torno_ui_text::format(tip_id, &[("axis", upper.as_str())]);
        let tip_rect = Rect::from_center_size(at, Vec2::splat(2.0));
        ui.interact(tip_rect, ui.scope_id().with("axis_view_tip"), Sense::hover()).backing_on_hover_text(tooltip);
        if ui.input(|i| i.pointer.primary_clicked()) {
            return Some(ViewAction::Snap { axis, direction });
        }
    }

    None
}

/// Tracks primary-button orbit drags initiated inside the compass, with viewport-edge cursor wrapping.
pub fn orbit(ui: &Ui, drag: &mut Drag, may_start: bool, starts_at: impl Fn(Pos2) -> bool) -> Orbit {
    let (pointer, snap) = ui.input(|i| (i.pointer.clone(), i.modifiers.shift));
    let mut out = Orbit::default();

    if may_start && pointer.primary_pressed() {
        *drag = Drag { at: pointer.press_origin().filter(|at| starts_at(*at)), warp: None };
        out.grabbed = drag.at.is_some();
    }

    if !pointer.primary_down() && drag.at.is_some() {
        *drag = Drag::default();
        out.released = true;
    }

    if let Some(last) = drag.at
        && pointer.is_decidedly_dragging()
    {
        out.orbiting = true;
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(at) = pointer.interact_pos() {
            let origin = drag.origin(last, at);
            let moved = at - origin;
            out.step = Some(OrbitStep { dx: f64::from(moved.x), dy: f64::from(moved.y), snap });
            drag.at = Some(at);

            let screen = ui.ctx().viewport_rect();
            let free = screen.shrink(EDGE);
            let within = free.min.x < at.x && at.x < free.max.x && free.min.y < at.y && at.y < free.max.y;
            if drag.warp.is_none() && !within {
                let target = screen.center();
                drag.warp = Some(target);
                ui.ctx().send_viewport_cmd(ViewportCommand::CursorPosition(target));
            }
            ui.ctx().request_repaint();
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{context, pointer, raw_frame};
    use egui::{Event, RawInput, pos2};

    const FRONT: ViewAxes = ViewAxes { right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], back: [0.0, -1.0, 0.0] };
    const CENTRE: Pos2 = pos2(200.0, 200.0);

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
                let orbit = orbit(ui, &mut self.drag, true, |pos| pos.distance(CENTRE) <= RADIUS);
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
            seen.expect("compass frame")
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
        let projected = tips(&FRONT, CENTRE);
        let end = |name| projected.iter().find(|tip| tip.0 == name).expect("tip").2;
        assert!(end("x").x > CENTRE.x && end("x").y == CENTRE.y);
        assert!(end("z").y < CENTRE.y && end("z").x == CENTRE.x);
        assert_eq!(projected.last().expect("last tip").0, "-y");
        for name in ["x", "z", "-x"] {
            let direction = AXES.iter().find(|axis| axis.0 == name).expect("axis").1;
            assert_eq!(rig.click(end(name)), Some(ViewAction::Snap { axis: name, direction }));
        }
        assert_eq!(rig.click(CENTRE + HOME), Some(ViewAction::Home));
        assert_eq!(rig.click(pos2(20.0, 20.0)), None);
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
            assert_eq!(rig.drag.warp, Some(CENTRE));
            let next = if obeyed { CENTRE + vec2(3.0, 0.0) } else { pos2(395.0, 200.0) };
            let step = rig.go(next).1.step.expect("orbit step");
            assert_eq!(step.dx, if obeyed { 3.0 } else { -3.0 });
            assert_eq!(rig.drag.warp.is_none(), obeyed);
        }
    }
}
