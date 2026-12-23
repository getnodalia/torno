//! The axes of the world as the camera sees them. A click on one looks along it, one on Home goes
//! back to the usual view, and a drag turns the view. The compass only tells what was asked for:
//! the app moves the camera.
use crate::BackingTooltipExt as _;
use crate::icons::{self, glyphs};
use egui::{CursorIcon, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, ViewportCommand, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_target};

/// How far from the center an axis across the view ends.
const REACH: f64 = 31.92;
/// How far from the center the compass takes the pointer.
const RADIUS: f32 = 49.5;
/// Where Home is from the center, and how large.
const HOME: Vec2 = vec2(-37.0, -37.0);
const HOME_RADIUS: f32 = 12.0;

type Direction = [f64; 3];

/// Both ends of the axes of the world.
pub const AXES: [(&str, Direction); 6] = [
    ("x", [1.0, 0.0, 0.0]),
    ("-x", [-1.0, 0.0, 0.0]),
    ("y", [0.0, 1.0, 0.0]),
    ("-y", [0.0, -1.0, 0.0]),
    ("z", [0.0, 0.0, 1.0]),
    ("-z", [0.0, 0.0, -1.0]),
];

/// Where the sides of the view point to in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAxes {
    pub right: Direction,
    pub up: Direction,
    /// Out of the view, at who looks.
    pub back: Direction,
}

impl ViewAxes {
    /// How `direction` looks: how much of it goes right and down, and how much comes out.
    pub fn pose(&self, direction: Direction) -> ([f64; 2], f64) {
        let along = |axis: Direction| direction.iter().zip(axis).map(|(a, b)| a * b).sum::<f64>();
        ([along(self.right), -along(self.up)], along(self.back))
    }
}

/// The end of an axis: its name, its direction, where it is drawn and how much it comes out.
pub type Tip = (&'static str, Direction, Pos2, f64);

/// The view that was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewAction {
    /// From the end of an axis.
    Snap {
        axis: &'static str,
        direction: Direction,
    },
    Home,
}

/// How far a drag went in a frame, in points. With `snap` (Shift) it should stop at round angles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbitStep {
    pub dx: f64,
    pub dy: f64,
    pub snap: bool,
}

/// The compass of a frame.
#[derive(Clone, Debug)]
pub struct Compass {
    /// Nothing is painted outside.
    pub clip: Rect,
    pub centre: Pos2,
    pub axes: ViewAxes,
    /// The pointer, if the compass can take it.
    pub hover: Option<Pos2>,
    /// Whether a drag turns the view, when no axis can be picked.
    pub orbiting: bool,
    /// Whether to tell that Shift stops at round angles.
    pub snap_hint: bool,
    pub home_label: String,
}

/// Where the end of an axis is from the center, for the first part of [`ViewAxes::pose`].
pub fn tip_offset([right, down]: [f64; 2]) -> Vec2 {
    vec2((right * REACH) as f32, (down * REACH) as f32)
}

/// The ends of the axes around `centre`, the farthest first: the order to paint them in.
pub fn tips(axes: &ViewAxes, centre: Pos2) -> Vec<Tip> {
    let mut tips = AXES.map(|(name, direction)| {
        let (place, out) = axes.pose(direction);
        (name, direction, centre + tip_offset(place), out)
    });
    tips.sort_by(|a, b| a.3.total_cmp(&b.3));
    tips.into()
}

/// The end at `at`, the closest to who looks if there are several.
pub fn hit(tips: &[Tip], at: Pos2) -> Option<usize> {
    tips.iter().rposition(|tip| tip.2.distance(at) <= glyphs::axis_radius())
}

/// Draws the compass. Gives what a click asks for; the drags are for [`orbit`].
pub fn show(ui: &mut Ui, compass: &Compass) -> Option<ViewAction> {
    let t = Tokens::get();
    let tips = tips(&compass.axes, compass.centre);
    let inside = compass.hover.filter(|at| at.distance(compass.centre) <= RADIUS);
    let pointed = compass.hover.filter(|_| !compass.orbiting).and_then(|at| Some((at, hit(&tips, at)?)));

    // Out of the way of the design until it is used.
    let ground = if inside.is_some() || compass.orbiting { 1.0 } else { 0.4 };
    let painter = ui.painter_at(compass.clip);
    painter.circle_filled(compass.centre, RADIUS, t.overlay.gamma_multiply(ground));
    let (behind, before) = tips.split_at(tips.len() / 2);
    let lit = pointed.and_then(|(_, index)| tips.get(index)).map(|tip| tip.0);
    let paint = |tips: &[Tip]| {
        for (name, direction, at, out) in tips {
            glyphs::axis_tip(&painter, compass.centre, name, *direction, *at, *out, lit == Some(*name), t);
            publish_handle(&format!("axis_view:{name}"), *at);
        }
    };
    paint(behind);
    painter.circle_filled(compass.centre, t.space_4, t.text);
    paint(before);
    publish_count("axis_view_highlights", if lit.is_some() { 1.0 } else { 0.0 });

    let home = home_button(ui, compass);
    let cursor = if home.hovered() || lit.is_some() {
        Some(CursorIcon::PointingHand)
    } else if compass.orbiting {
        Some(CursorIcon::Grabbing)
    } else {
        inside.map(|_| CursorIcon::Grab)
    };
    if let Some(cursor) = cursor {
        ui.ctx().set_cursor_icon(cursor);
    }
    if home.clicked() {
        return Some(ViewAction::Home);
    }
    let (at, index) = pointed?;
    let (axis, direction, ..) = *tips.get(index)?;
    publish_handle(&format!("axis_view_hover:{axis}"), at);
    let tip = if compass.snap_hint { "ui.view_compass_tip_snap" } else { "ui.view_compass_tip" };
    let spot = ui.interact(Rect::from_center_size(at, Vec2::splat(2.0)), ui.scope_id().with("axis_view_tip"), Sense::hover());
    spot.backing_on_hover_text(torno_ui_text::format(tip, &[("axis", &axis.to_uppercase())]));
    let clicked = ui.input(|input| input.pointer.primary_clicked());
    clicked.then_some(ViewAction::Snap { axis, direction })
}

fn home_button(ui: &Ui, compass: &Compass) -> Response {
    let t = Tokens::get();
    let icon = Rect::from_center_size(compass.centre + HOME, Vec2::splat(t.space_16 + t.space_2));
    publish_target("axis_view:home", icon);
    let response = ui.interact(icon, ui.scope_id().with("axis_view_home"), Sense::click());
    let painter = ui.painter_at(compass.clip);
    painter.circle_filled(icon.center(), HOME_RADIUS, t.overlay.gamma_multiply(if response.hovered() { 1.0 } else { 0.6 }));
    if response.hovered() {
        painter.circle(icon.center(), HOME_RADIUS, t.hover, Stroke::NONE);
    }
    icons::paint_icon(&painter, icon, "home", f32::from(t.icon.a()) / 255.0);
    response.backing_on_hover_text(&compass.home_label)
}

/// What a drag keeps from a frame to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag {
    /// Where the pointer was. None without a drag.
    pub at: Option<Pos2>,
    /// Where the pointer was sent, until it is seen there.
    pub warp: Option<Pos2>,
}

/// What a drag did in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orbit {
    /// A press got hold of the view.
    pub grabbed: bool,
    /// The press that had hold of it is over.
    pub released: bool,
    /// The press is a drag, not a click.
    pub orbiting: bool,
    pub step: Option<OrbitStep>,
}

/// Follows a drag that turns the view. `may_start` tells whether a press can start one now, and
/// `starts_at` where.
pub fn orbit(ui: &Ui, drag: &mut Drag, may_start: bool, starts_at: impl Fn(Pos2) -> bool) -> Orbit {
    let (pointer, snap) = ui.input(|input| (input.pointer.clone(), input.modifiers.shift));
    let mut orbit = Orbit::default();
    if may_start && pointer.primary_pressed() {
        *drag = Drag { at: pointer.press_origin().filter(|at| starts_at(*at)), warp: None };
        orbit.grabbed = drag.at.is_some();
    }
    if !pointer.primary_down() && drag.at.is_some() {
        *drag = Drag::default();
        orbit.released = true;
    }
    let Some(last) = drag.at.filter(|_| pointer.is_decidedly_dragging()) else { return orbit };
    orbit.orbiting = true;
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    if let Some(at) = pointer.interact_pos() {
        let moved = at - drag.origin(last, at);
        orbit.step = Some(OrbitStep { dx: moved.x.into(), dy: moved.y.into(), snap });
        drag.at = Some(at);
        drag.keep_off_edges(ui, at);
        ui.ctx().request_repaint();
    }
    orbit
}

impl Drag {
    /// Where the pointer came from to be `at`. It was `last` seen in one place, but it may have
    /// been sent to another since. That takes some frames, and there are systems that never do it:
    /// it has happened when the pointer is closer to where it was sent.
    fn origin(&mut self, last: Pos2, at: Pos2) -> Pos2 {
        match self.warp.filter(|sent| at.distance(*sent) <= at.distance(last)) {
            Some(sent) => {
                self.warp = None;
                sent
            }
            None => last,
        }
    }

    /// A pointer at the edge of the screen can't go on, and the view would stop: it is sent back
    /// to the middle.
    fn keep_off_edges(&mut self, ui: &Ui, at: Pos2) {
        const EDGE: f32 = 6.0;
        let screen = ui.ctx().viewport_rect();
        let free = screen.shrink(EDGE);
        let within = free.min.x < at.x && at.x < free.max.x && free.min.y < at.y && at.y < free.max.y;
        if self.warp.is_none() && !within {
            self.warp = Some(screen.center());
            ui.ctx().send_viewport_cmd(ViewportCommand::CursorPosition(screen.center()));
        }
    }
}

#[cfg(test)]
#[path = "view_compass_tests.rs"]
mod tests;
