// SPDX-License-Identifier: MIT OR Apache-2.0
//! Borderless window resize border metrics, hit-testing, client-side resize grips, and DPI sizing.

use egui::{CursorIcon, Id, LayerId, Order, PointerButton, Pos2, Rect, ResizeDirection, Sense, Ui, UiBuilder, ViewportCommand, pos2};

const BASE_BORDER_PX: f32 = 8.0;

/// Physical resize border thickness in pixels for display `scale` (96 DPI = `1.0`).
pub fn resize_border_px(scale: f32) -> f32 {
    let effective = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (BASE_BORDER_PX * effective).round().max(1.0)
}

fn axis_side(coord: f32, start: f32, end: f32, margin: f32) -> i8 {
    if coord < start + margin {
        -1
    } else if coord >= end - margin {
        1
    } else {
        0
    }
}

fn direction_for(x: i8, y: i8) -> Option<ResizeDirection> {
    match (x, y) {
        (-1, -1) => Some(ResizeDirection::NorthWest),
        (0, -1) => Some(ResizeDirection::North),
        (1, -1) => Some(ResizeDirection::NorthEast),
        (-1, 0) => Some(ResizeDirection::West),
        (1, 0) => Some(ResizeDirection::East),
        (-1, 1) => Some(ResizeDirection::SouthWest),
        (0, 1) => Some(ResizeDirection::South),
        (1, 1) => Some(ResizeDirection::SouthEast),
        _ => None,
    }
}

fn cursor_for(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

fn zone_rect(window: Rect, x: i8, y: i8, border: f32) -> Rect {
    let corner_reach = 2.0 * border;
    let is_corner = x != 0 && y != 0;
    let depth = if is_corner { corner_reach } else { border };

    let span = |side: i8, min: f32, max: f32| match side {
        -1 => (min, (min + depth).min(max)),
        1 => ((max - depth).max(min), max),
        _ => {
            let start = (min + corner_reach).min(max);
            let stop = (max - corner_reach).max(start);
            (start, stop)
        }
    };

    let (x0, x1) = span(x, window.left(), window.right());
    let (y0, y1) = span(y, window.top(), window.bottom());
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// Classifies `p` within half-open window rectangle `w` into a resize edge or corner.
pub fn resize_hit(w: Rect, p: Pos2, border: f32) -> Option<ResizeDirection> {
    if border.is_nan() || border <= 0.0 {
        return None;
    }
    if !(w.left() <= p.x && p.x < w.right() && w.top() <= p.y && p.y < w.bottom()) {
        return None;
    }
    let corner_x = axis_side(p.x, w.left(), w.right(), 2.0 * border);
    let corner_y = axis_side(p.y, w.top(), w.bottom(), 2.0 * border);
    if corner_x != 0 && corner_y != 0 {
        return direction_for(corner_x, corner_y);
    }
    let edge_x = axis_side(p.x, w.left(), w.right(), border);
    let edge_y = axis_side(p.y, w.top(), w.bottom(), border);
    direction_for(edge_x, edge_y)
}

/// Registers invisible foreground drag grips along all eight window edges and corners.
pub fn resize_zones(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let (inactive, native_ppp) = ctx.input(|input| {
        let vp = input.viewport();
        (vp.maximized == Some(true) || vp.fullscreen == Some(true), vp.native_pixels_per_point)
    });
    if inactive {
        return;
    }

    let points = ctx.pixels_per_point();
    let native = native_ppp.unwrap_or(points);
    let border = resize_border_px(native) / points;
    let window = ctx.content_rect();
    let layer = LayerId::new(Order::Foreground, Id::unique("window-border"));
    let child = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(window));

    for y in -1i8..=1 {
        for x in -1i8..=1 {
            let Some(dir) = direction_for(x, y) else {
                continue;
            };
            let rect = zone_rect(window, x, y, border);
            let grip = child.interact(rect, Id::unique(("window-border", x, y)), Sense::drag());
            if grip.hovered() || grip.dragged() {
                ctx.set_cursor_icon(cursor_for(dir));
            }
            if grip.drag_started_by(PointerButton::Primary) {
                super::input::hand_press_to_os(&ctx, ViewportCommand::BeginResize(dir));
            }
        }
    }
}

/// Scales a physical window size from `old_dpi` to `new_dpi`, preserving logical dimensions.
pub fn dpi_scaled_size((width, height): (i32, i32), old_dpi: u32, new_dpi: u32) -> Option<(i32, i32)> {
    if width <= 0 || height <= 0 || old_dpi == 0 || new_dpi == 0 {
        return None;
    }
    let ratio = f64::from(new_dpi) / f64::from(old_dpi);
    let scale = |px: i32| (f64::from(px) * ratio).round().clamp(1.0, f64::from(i32::MAX)) as i32;
    Some((scale(width), scale(height)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn the_border_grows_with_the_scale() {
        for (scale, expected) in [(1.0, 8.0), (1.25, 10.0), (1.5, 12.0), (1.75, 14.0), (2.0, 16.0), (3.0, 24.0)] {
            assert_eq!(resize_border_px(scale), expected, "scale={scale}");
        }
        assert_eq!(resize_border_px(0.01), 1.0);
        for hostile in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(resize_border_px(hostile), 8.0, "hostile={hostile}");
        }
    }

    #[test]
    fn a_side_is_a_corner_a_run_and_a_corner() {
        let w = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 700.0));
        let border = 12.0;
        for (x, top, bottom) in [
            (100.0, ResizeDirection::NorthWest, ResizeDirection::SouthWest),
            (123.0, ResizeDirection::NorthWest, ResizeDirection::SouthWest),
            (124.0, ResizeDirection::North, ResizeDirection::South),
            (1075.0, ResizeDirection::North, ResizeDirection::South),
            (1076.0, ResizeDirection::NorthEast, ResizeDirection::SouthEast),
            (1099.0, ResizeDirection::NorthEast, ResizeDirection::SouthEast),
        ] {
            assert_eq!(resize_hit(w, pos2(x, 50.0), border), Some(top));
            assert_eq!(resize_hit(w, pos2(x, 749.0), border), Some(bottom));
        }
        for (y, left, right) in [
            (50.0, ResizeDirection::NorthWest, ResizeDirection::NorthEast),
            (73.0, ResizeDirection::NorthWest, ResizeDirection::NorthEast),
            (74.0, ResizeDirection::West, ResizeDirection::East),
            (725.0, ResizeDirection::West, ResizeDirection::East),
            (726.0, ResizeDirection::SouthWest, ResizeDirection::SouthEast),
            (749.0, ResizeDirection::SouthWest, ResizeDirection::SouthEast),
        ] {
            assert_eq!(resize_hit(w, pos2(100.0, y), border), Some(left));
            assert_eq!(resize_hit(w, pos2(1099.0, y), border), Some(right));
        }
    }

    #[test]
    fn only_the_border_resizes() {
        let w = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 700.0));
        let border = 12.0;
        assert_eq!(resize_hit(w, pos2(111.0, 400.0), border), Some(ResizeDirection::West));
        assert_eq!(resize_hit(w, pos2(112.0, 400.0), border), None);
        assert_eq!(resize_hit(w, pos2(1088.0, 400.0), border), Some(ResizeDirection::East));
        assert_eq!(resize_hit(w, pos2(1087.0, 400.0), border), None);
        assert_eq!(resize_hit(w, pos2(600.0, 61.0), border), Some(ResizeDirection::North));
        assert_eq!(resize_hit(w, pos2(600.0, 62.0), border), None);
        assert_eq!(resize_hit(w, pos2(600.0, 738.0), border), Some(ResizeDirection::South));
        assert_eq!(resize_hit(w, pos2(600.0, 737.0), border), None);
        assert_eq!(resize_hit(w, pos2(600.0, 400.0), border), None);

        for outside in [pos2(99.0, 400.0), pos2(1100.0, 400.0), pos2(600.0, 49.0), pos2(600.0, 750.0)] {
            assert_eq!(resize_hit(w, outside, border), None);
        }
        for bad in [0.0, -4.0, f32::NAN] {
            assert_eq!(resize_hit(w, pos2(100.0, 50.0), bad), None);
        }
        assert_eq!(resize_hit(Rect::NOTHING, pos2(0.0, 0.0), border), None);
    }

    #[test]
    fn the_zones_agree_with_the_hit_test() {
        let w = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 120.0));
        let border = 8.0;
        let zones: Vec<_> =
            (-1i8..=1).flat_map(|y| (-1i8..=1).filter_map(move |x| direction_for(x, y).map(|dir| (dir, zone_rect(w, x, y, border))))).collect();
        for py in 0..120 {
            for px in 0..200 {
                let p = pos2(px as f32 + 0.5, py as f32 + 0.5);
                let hits: Vec<_> = zones.iter().filter(|(_, r)| r.contains(p)).map(|(d, _)| *d).collect();
                let expected: Vec<_> = resize_hit(w, p, border).into_iter().collect();
                assert_eq!(hits, expected, "mismatch at {p:?}");
            }
        }
    }

    #[test]
    fn another_dpi_keeps_the_logical_size() {
        assert_eq!(dpi_scaled_size((1600, 1000), 96, 144), Some((2400, 1500)));
        assert_eq!(dpi_scaled_size((2400, 1500), 144, 96), Some((1600, 1000)));
        assert_eq!(dpi_scaled_size((1001, 777), 120, 192), Some((1602, 1243)));
        assert_eq!(dpi_scaled_size((1001, 777), 96, 96), Some((1001, 777)));
        assert_eq!(dpi_scaled_size((1001, 777), 0, 96), None);
        assert_eq!(dpi_scaled_size((1001, 777), 96, 0), None);
        assert_eq!(dpi_scaled_size((0, 777), 96, 144), None);
    }
}
