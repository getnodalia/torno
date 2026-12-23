//! Dashed lines whose points can be anywhere, even a very long way out of the view.
use egui::{Pos2, Rangef, Rect, Shape, Stroke, pos2};

/// Dashes along `pts`, only where they can be seen in `clip`. egui draws a shape for each dash,
/// and a line that leaves the view for kilometres would take all the memory. The dashes are the
/// ones the whole line would have, so they stay still while the view moves.
pub fn dashed_line(pts: &[Pos2], clip: Rect, stroke: Stroke, dash: f32, gap: f32) -> Vec<Shape> {
    // Room for what a cut changes: it all happens out of sight.
    let seen = clip.expand(2.0 * (dash + gap));
    if pts.iter().all(|point| seen.contains(*point)) {
        return Shape::dashed_line(pts, stroke, dash, gap);
    }
    let period = f64::from(dash) + f64::from(gap);
    if period <= 0.0 {
        return Vec::new();
    }
    let mut shapes = Vec::new();
    let mut draw = |piece: &Piece| {
        if piece.points.len() > 1 {
            shapes.extend(Shape::dashed_line_with_offset(&piece.points, stroke, &[dash], &[gap], piece.wait));
        }
    };
    let mut piece = Piece::default();
    let mut travelled = 0.0;
    for (from, to) in pts.iter().zip(pts.iter().skip(1)) {
        let length = f64::from(from.distance(*to));
        let part = if length.is_finite() { visible(*from, *to, seen) } else { None };
        if part.is_none_or(|(start, _)| start > 0.0) {
            draw(&std::mem::take(&mut piece));
        }
        if let Some((start, end)) = part {
            if piece.points.is_empty() {
                // Up to the next dash of the whole line.
                let into = (travelled + length * start).rem_euclid(period);
                piece.wait = if start > 0.0 { (period - into).rem_euclid(period) as f32 } else { 0.0 };
                piece.points.push(along(*from, *to, start));
            }
            piece.points.push(along(*from, *to, end));
            if end < 1.0 {
                draw(&std::mem::take(&mut piece));
            }
        }
        if length.is_finite() {
            travelled += length;
        }
    }
    draw(&piece);
    shapes
}

/// A part of the line in view, and how far along it the first dash starts.
#[derive(Default)]
struct Piece {
    points: Vec<Pos2>,
    wait: f32,
}

/// The point this share of the way. In `f64`, since `f32` has no pixels left so far out.
fn along(from: Pos2, to: Pos2, share: f64) -> Pos2 {
    let mix = |from: f32, to: f32| (f64::from(from) + (f64::from(to) - f64::from(from)) * share) as f32;
    pos2(mix(from.x, to.x), mix(from.y, to.y))
}

/// The part of a segment inside `area`, as shares of its length. Each axis allows a range of
/// shares, and the segment is inside for the ones both allow.
fn visible(from: Pos2, to: Pos2, area: Rect) -> Option<(f64, f64)> {
    let across = allowed(from.x, to.x, area.x_range())?;
    let down = allowed(from.y, to.y, area.y_range())?;
    let (start, end) = (across.0.max(down.0), across.1.min(down.1));
    (start <= end).then_some((start, end))
}

fn allowed(from: f32, to: f32, range: Rangef) -> Option<(f64, f64)> {
    if !from.is_finite() || !to.is_finite() {
        return None;
    }
    if from == to {
        return range.contains(from).then_some((0.0, 1.0));
    }
    let share = |edge: f32| (f64::from(edge) - f64::from(from)) / (f64::from(to) - f64::from(from));
    let (near, far) = (share(range.min), share(range.max));
    let (start, end) = (near.min(far).max(0.0), near.max(far).min(1.0));
    (start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, vec2};

    /// A dashed line reaching far off screen is cut to the view before it is dashed: epaint makes a
    /// shape per dash and steps along in f32, so one a trillion points long made billions of them,
    /// or never finished. A line in view is dashed exactly as before, and a cut one keeps its
    /// dashes in phase with its start.
    #[test]
    fn a_dashed_line_far_off_screen_is_cut_to_the_view() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0));
        let stroke = Stroke::new(1.0, Color32::WHITE);
        let near = [pos2(100.0, 100.0), pos2(700.0, 400.0), pos2(900.0, 100.0)];
        assert_eq!(dashed_line(&near, view, stroke, 5.0, 3.0), Shape::dashed_line(&near, stroke, 5.0, 3.0));
        let far = dashed_line(&[pos2(100.0, 500.0), pos2(1e12, 500.0)], view, stroke, 5.0, 3.0);
        assert!(!far.is_empty() && far.len() < 250, "{} dashes", far.len());
        for s in &far {
            let Shape::LineSegment { points, .. } = s else { panic!("{s:?}") };
            let periods = (points[0].x - 100.0) / 8.0;
            assert!((periods - periods.round()).abs() < 1e-3, "a dash starts at {points:?}, off the line's pattern");
        }
        let across = dashed_line(&[pos2(-1e12, 500.0), pos2(1e12, 500.0)], view, stroke, 5.0, 3.0);
        assert!(across.len() < 250, "{} dashes", across.len());
        assert!(
            across.iter().any(|s| matches!(s, Shape::LineSegment { points, .. } if (700.0..900.0).contains(&points[0].x))),
            "the line shows in view"
        );
        for missing in [[pos2(f32::NAN, 0.0), pos2(10.0, 10.0)], [pos2(f32::INFINITY, 0.0), pos2(10.0, 10.0)], [pos2(-1e9, -1e9), pos2(-1e9, 1e9)]] {
            assert!(dashed_line(&missing, view, stroke, 5.0, 3.0).is_empty(), "{missing:?}");
        }
    }
}
