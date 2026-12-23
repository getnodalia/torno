// SPDX-License-Identifier: MIT OR Apache-2.0
//! Playing a toolpath back in the Manufacture window: the tool goes along the path at the speeds of
//! the program, drawn over the model with what it has gone through behind it. What each moment
//! leaves of the stock is not shown.

use egui::{Color32, Painter, Pos2, Stroke};
use serde_json::Value;
use solidcore_record::Vec3;

use crate::dialogs_motion::{Transport, transport};
use crate::ui_kit;
use crate::viewport::Proj;

/// The longest a path takes to play, in seconds. A shorter one plays at its own speed.
const LONGEST: f64 = 30.0;
/// How long the drawn tool is, in diameters.
const TOOL_LENGTH: f64 = 4.0;
/// Points around each circle of the drawn tool.
const AROUND: usize = 32;

/// Where the playback is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Play {
    /// Seconds from the path's start; none shows the whole path and no tool.
    pub at: Option<f64>,
    pub running: bool,
}

impl Play {
    /// The button was pressed: stops, or goes on from where it is and from the start at the end.
    fn toggled(self, total: f64) -> Self {
        if self.running {
            return Self { running: false, ..self };
        }
        Self { at: Some(self.at.filter(|at| *at < total).unwrap_or(0.0)), running: true }
    }

    /// After `passed` seconds of the window's time. It stops at the end, with the tool there.
    pub(crate) fn after(self, passed: f64, total: f64) -> Self {
        match self.at {
            Some(at) if self.running => {
                let at = (at + passed.max(0.0) * (total / LONGEST).max(1.0)).min(total);
                Self { at: Some(at), running: at < total }
            }
            _ => self,
        }
    }
}

/// The button and the time line of a path that takes `total` seconds.
pub(crate) fn row(ui: &mut egui::Ui, mut play: Play, total: f64, written: fn(f64) -> String) -> Play {
    ui_kit::row(ui, torno_ui_text::tr_label("Playback"), |ui| {
        let (what, tip) = if play.running { (Transport::Stop, "Stop") } else { (Transport::Play, "Play") };
        if transport(ui, what, tip).clicked() {
            play = play.toggled(total);
        }
        let mut at = play.at.unwrap_or(total);
        let slid = ui_kit::slider(ui, &mut at, 0.0..=total, ui_kit::Slider { format: written, ..Default::default() });
        if slid.changed() || slid.dragged() {
            play = Play { at: Some(at), running: false };
        }
    });
    play
}

/// One stretch of a path in the part, cutting or travel, and when the tool is at each point.
pub(crate) struct Stretch {
    pub cutting: bool,
    pub points: Vec<Vec3>,
    pub seconds: Vec<f64>,
}

impl Stretch {
    /// What the tool has gone through at `at` seconds and what is left of it, meeting where it is.
    /// One of them is empty while the tool is elsewhere.
    pub(crate) fn split(&self, at: f64) -> (Vec<Vec3>, Vec<Vec3>) {
        let gone = self.seconds.partition_point(|s| *s <= at).min(self.points.len());
        let Some(here) = self.here(gone, at) else {
            return if gone == 0 { (Vec::new(), self.points.clone()) } else { (self.points.clone(), Vec::new()) };
        };
        let (before, after) = self.points.split_at(gone);
        (before.iter().copied().chain([here]).collect(), std::iter::once(here).chain(after.iter().copied()).collect())
    }

    /// Between the point before `next` and that one, or none past either end.
    fn here(&self, next: usize, at: f64) -> Option<Vec3> {
        let last = next.checked_sub(1)?;
        let (a, b) = (*self.points.get(last)?, *self.points.get(next)?);
        let (from, to) = (*self.seconds.get(last)?, *self.seconds.get(next)?);
        Some(a + (b - a) * if to > from { ((at - from) / (to - from)).clamp(0.0, 1.0) } else { 1.0 })
    }
}

/// How long the path takes.
pub(crate) fn total(path: &[Stretch]) -> f64 {
    path.last().and_then(|s| s.seconds.last()).copied().unwrap_or(0.0)
}

/// Where the tool's point is at `at` seconds.
pub(crate) fn tip(path: &[Stretch], at: f64) -> Option<Vec3> {
    let stretch = path.get(path.partition_point(|s| s.seconds.last().is_none_or(|end| *end < at))).or(path.last())?;
    let next = stretch.seconds.partition_point(|s| *s <= at);
    stretch.here(next, at).or_else(|| if next == 0 { stretch.points.first() } else { stretch.points.last() }.copied())
}

/// The turning tool of a path, standing the way the program is held.
pub(crate) struct Tool {
    /// The program's x, y and z in the part.
    axes: [Vec3; 3],
    /// Its outline from the point up: height above the point, and radius there.
    outline: Vec<(f64, f64)>,
}

impl Tool {
    /// From the `cutter` a `cam.*` command answers with.
    pub(crate) fn of(cutter: &Value, axes: [Vec3; 3]) -> Option<Self> {
        let radius = cutter["diameter"].as_f64().filter(|d| *d > 0.0)? / 2.0;
        let outline = match cutter["angle"].as_f64() {
            Some(angle) => {
                let tip = (cutter["tip"].as_f64().unwrap_or(0.0) / 2.0).clamp(0.0, radius);
                vec![(0.0, tip), ((radius - tip) / (angle.clamp(1.0, 179.0).to_radians() / 2.0).tan(), radius)]
            }
            None => {
                let corner = cutter["corner"].as_f64().unwrap_or(0.0).clamp(0.0, radius);
                (0..=6)
                    .map(|i| (f64::from(i) * 15.0).to_radians().sin_cos())
                    .map(|(s, c)| (corner * (1.0 - c), radius - corner + corner * s))
                    .collect()
            }
        };
        let end = outline.last().map_or(0.0, |o: &(f64, f64)| o.0);
        Some(Self { axes, outline: outline.into_iter().chain([(end.max(radius * 2.0 * TOOL_LENGTH), radius)]).collect() })
    }

    /// The circle of the tool at a height, on the screen; none when part of it is behind the camera.
    fn ring(&self, tip: Vec3, (height, radius): (f64, f64), proj: &Proj) -> Option<Vec<Pos2>> {
        let [x, y, z] = self.axes;
        (0..AROUND)
            .map(|i| {
                let (s, c) = (std::f64::consts::TAU * i as f64 / AROUND as f64).sin_cos();
                proj.to_screen(tip + x * (radius * c) + y * (radius * s) + z * height)
            })
            .collect()
    }

    /// Draws it with its point at `tip`: the silhouette of a convex body is the hull of its circles.
    pub(crate) fn paint(&self, painter: &Painter, proj: &Proj, tip: Vec3, colour: Color32) {
        let Some(rings) = self.outline.iter().map(|o| self.ring(tip, *o, proj)).collect::<Option<Vec<_>>>() else { return };
        let edge = Stroke::new(1.2, colour);
        let top = rings.last().cloned().unwrap_or_default();
        let shape = crate::space_mouse_model::hull(rings.into_iter().flatten().collect());
        painter.add(egui::Shape::convex_polygon(shape, colour.gamma_multiply(0.3), edge));
        painter.add(egui::Shape::closed_line(top, edge));
    }
}

/// The screen's lines through `points`, broken where one is behind the camera, without the points
/// that would not show: a long path has many to a pixel.
pub(crate) fn lines(points: &[Vec3], proj: &Proj) -> Vec<Vec<Pos2>> {
    let mut lines = vec![Vec::<Pos2>::new()];
    for (i, p) in points.iter().enumerate() {
        match proj.to_screen(*p) {
            None => lines.push(Vec::new()),
            Some(at) => {
                // The last point always stays, so a stretch ends where the next one starts.
                if let Some(line) = lines.last_mut()
                    && (i + 1 == points.len() || line.last().is_none_or(|last| last.distance(at) >= 1.0))
                {
                    line.push(at);
                }
            }
        }
    }
    lines.retain(|l| l.len() > 1);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn path() -> Vec<Stretch> {
        let v = |x: f64, z: f64| Vec3::new(x, 0.0, z);
        vec![
            Stretch { cutting: false, points: vec![v(0.0, 5.0), v(10.0, 5.0)], seconds: vec![0.0, 1.0] },
            Stretch { cutting: true, points: vec![v(10.0, 5.0), v(10.0, 0.0), v(30.0, 0.0)], seconds: vec![1.0, 2.0, 6.0] },
        ]
    }

    #[test]
    fn the_tool_is_where_the_program_has_it() {
        let path = path();
        assert_eq!(total(&path), 6.0);
        for (at, x, z) in [
            (-1.0, 0.0, 5.0),
            (0.0, 0.0, 5.0),
            (0.5, 5.0, 5.0),
            (1.0, 10.0, 5.0),
            (1.5, 10.0, 2.5),
            (4.0, 20.0, 0.0),
            (6.0, 30.0, 0.0),
            (9.0, 30.0, 0.0),
        ] {
            let p = tip(&path, at).unwrap();
            assert!((p.x - x).abs() < 1e-9 && (p.z - z).abs() < 1e-9, "at {at}: {p:?}");
        }
        assert!(tip(&[], 1.0).is_none());
    }

    #[test]
    fn a_stretch_is_split_where_the_tool_is() {
        let cut = &path()[1];
        let (gone, left) = cut.split(4.0);
        assert_eq!((gone.len(), left.len()), (3, 2));
        assert_eq!((gone[2].x, left[0].x), (20.0, 20.0));
        assert_eq!(cut.split(0.5).0.len(), 0);
        assert_eq!(cut.split(6.0).1.len(), 0);
        assert_eq!(cut.split(6.0).0.len(), 3);
    }

    #[test]
    fn playing_ends_at_the_end_and_starts_over_from_there() {
        let start = Play::default().toggled(10.0);
        assert_eq!(start, Play { at: Some(0.0), running: true });
        assert_eq!(start.after(2.0, 10.0).at, Some(2.0), "a short path plays at its own speed");
        assert_eq!(start.after(1.0, 300.0).at, Some(10.0), "a long one in half a minute");
        let end = start.after(60.0, 10.0);
        assert_eq!(end, Play { at: Some(10.0), running: false });
        assert_eq!(end.toggled(10.0).at, Some(0.0));
        let held = start.after(2.0, 10.0).toggled(10.0);
        assert_eq!(held.after(5.0, 10.0), Play { at: Some(2.0), running: false }, "stopped is stopped");
        assert_eq!(held.toggled(10.0).at, Some(2.0), "and goes on from there");
    }

    #[test]
    fn the_drawn_tool_has_the_cutters_shape() {
        let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
        let outline = |v: Value| Tool::of(&v, axes).unwrap().outline;
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        let ball = outline(json!({"diameter": 6.0, "corner": 3.0}));
        assert!(near(ball[0], (0.0, 0.0)) && near(ball[6], (3.0, 3.0)));
        assert!(ball.iter().take(7).all(|(h, r)| (r * r + (3.0 - h) * (3.0 - h) - 9.0).abs() < 1e-9), "on the ball");
        assert!(outline(json!({"diameter": 6.0, "corner": 0.0})).iter().all(|o| (o.1 - 3.0).abs() < 1e-9));
        let vee = outline(json!({"diameter": 10.0, "angle": 90.0, "tip": 2.0}));
        assert!(near(vee[0], (0.0, 1.0)) && near(vee[1], (4.0, 5.0)));
        assert!(Tool::of(&Value::Null, axes).is_none());
    }
}
