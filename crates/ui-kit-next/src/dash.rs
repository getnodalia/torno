// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dashed lines that stay bounded however long the line is.

use egui::{Pos2, Rect, Shape, Stroke, pos2};

/// The most dashes one call makes, whatever the input.
const MAX_DASHES: usize = 100_000;

/// The same shapes as `Shape::dashed_line` for a line near `clip`; for one that runs far off it,
/// only the dashes near the visible part, with the phase they would have had. Nothing for a
/// pattern that is not a positive finite length.
pub fn dashed_line(pts: &[Pos2], clip: Rect, stroke: Stroke, dash: f32, gap: f32) -> Vec<Shape> {
    let period = dash + gap;
    if !(period.is_finite() && period > 0.0 && dash.is_finite() && dash > 0.0 && gap >= 0.0) || !clip.is_finite() && clip != Rect::EVERYTHING {
        return Vec::new();
    }
    let view = clip.expand(2.0 * period);
    if pts.iter().all(|p| view.contains(*p)) {
        let length: f64 = pts.windows(2).map(|w| segment(w).map_or(0.0, |(a, b)| (b.0 - a.0).hypot(b.1 - a.1))).sum();
        if length / f64::from(period) <= MAX_DASHES as f64 {
            return Shape::dashed_line(pts, stroke, dash, gap);
        }
    }
    walk(pts, view, stroke, f64::from(dash), f64::from(period))
}

type Point = (f64, f64);

/// The ends of a segment, if both are numbers.
fn segment(window: &[Pos2]) -> Option<(Point, Point)> {
    let [a, b] = window else { return None };
    (a.is_finite() && b.is_finite()).then(|| ((f64::from(a.x), f64::from(a.y)), (f64::from(b.x), f64::from(b.y))))
}

/// The part of the segment inside `view`, as distances along it (Liang-Barsky).
fn visible(a: Point, b: Point, length: f64, view: Rect) -> Option<(f64, f64)> {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    let edges = [
        (a.0 - b.0, a.0 - f64::from(view.min.x)),
        (b.0 - a.0, f64::from(view.max.x) - a.0),
        (a.1 - b.1, a.1 - f64::from(view.min.y)),
        (b.1 - a.1, f64::from(view.max.y) - a.1),
    ];
    for (rate, room) in edges {
        if rate == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if rate < 0.0 {
            enter = enter.max(room / rate);
        } else {
            leave = leave.min(room / rate);
        }
    }
    (enter <= leave).then_some((enter * length, leave * length))
}

fn walk(pts: &[Pos2], view: Rect, stroke: Stroke, dash: f64, period: f64) -> Vec<Shape> {
    let mut shapes = Vec::new();
    // Distance along the whole line at the start of the segment.
    let mut start = 0.0_f64;
    // Counted apart from the shapes, so that dashes too small to be made end too.
    let mut steps = 0;
    for window in pts.windows(2) {
        let Some((a, b)) = segment(window) else { continue };
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        if !(length.is_finite() && length > 0.0) {
            continue;
        }
        if let Some((from, to)) = visible(a, b, length, view) {
            let at = |d: f64| {
                let f = d / length;
                pos2((a.0 + (b.0 - a.0) * f) as f32, (a.1 + (b.1 - a.1) * f) as f32)
            };
            // Counted from the first visible point: far along a huge line, a distance from its
            // start does not change when a period is added to it.
            let phase = (start + from).rem_euclid(period);
            let span = to - from;
            let mut index = 0.0;
            while index * period - phase <= span && shapes.len() < MAX_DASHES && steps < 4 * MAX_DASHES {
                let low = (index * period - phase).max(0.0);
                let high = (index * period - phase + dash).min(span);
                if high > low {
                    shapes.push(Shape::line_segment([at(from + low), at(from + high)], stroke));
                }
                index += 1.0;
                steps += 1;
            }
        }
        start += length;
        if shapes.len() >= MAX_DASHES || steps >= 4 * MAX_DASHES {
            break;
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, Vec2};

    #[test]
    fn a_bad_pattern_gives_nothing_even_when_the_line_is_in_view() {
        // With the line inside the clip this used to reach egui's dasher and exhaust memory.
        let clip = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
        let line = [pos2(10.0, 10.0), pos2(90.0, 90.0)];
        let stroke = Stroke::new(1.0, Color32::WHITE);
        for (dash, gap) in [(0.0, 0.0), (-4.0, 1.0), (4.0, -4.0), (f32::NAN, 1.0), (1.0, f32::INFINITY), (0.0, 3.0)] {
            assert!(dashed_line(&line, clip, stroke, dash, gap).is_empty(), "{dash} {gap}");
        }
    }

    #[test]
    fn memory_stays_bounded_for_endless_lines_and_tiny_patterns() {
        let clip = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
        let stroke = Stroke::new(1.0, Color32::WHITE);
        let long = [pos2(0.0, 50.0), pos2(100.0, 50.0)];
        assert!(dashed_line(&long, clip, stroke, 1.0e-9, 1.0e-9).len() <= MAX_DASHES);
        let endless = [pos2(-3.0e38, 50.0), pos2(3.0e38, 50.0)];
        assert!(dashed_line(&endless, clip, stroke, 6.0, 3.0).len() <= MAX_DASHES);
    }
}
