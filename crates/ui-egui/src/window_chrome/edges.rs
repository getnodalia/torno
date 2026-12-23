// SPDX-License-Identifier: MIT OR Apache-2.0
//! The window's resize border, for a window without the system's frame. The same geometry answers
//! egui's zones ([`resize_zones`]) and the hit test Windows asks for ([`resize_hit`]).

use egui::{CursorIcon, Id, LayerId, Order, PointerButton, Pos2, Rect, ResizeDirection, Sense, Ui, UiBuilder, ViewportCommand, pos2};

/// What Windows gives the border at 96 DPI: 4 px of frame and 4 px of padding.
const BORDER_AT_96_DPI: f32 = 8.0;

/// The border's width in physical pixels at `scale` (1 is 96 DPI). Always at least a pixel, and
/// the width of an unscaled window when the scale makes no sense.
pub fn resize_border_px(scale: f32) -> f32 {
    let usable = scale.is_finite() && scale > 0.0;
    (BORDER_AT_96_DPI * if usable { scale } else { 1.0 }).round().max(1.0)
}

/// How far a corner reaches along each edge: further than the border is wide, or it would be a
/// hard target.
fn corner_reach(border: f32) -> f32 {
    border * 2.0
}

/// Which end of an axis a coordinate is near: -1 the start, 1 the end, 0 neither.
fn end(at: f32, from: f32, to: f32, within: f32) -> i8 {
    match at {
        _ if at < from + within => -1,
        _ if at >= to - within => 1,
        _ => 0,
    }
}

fn direction(x: i8, y: i8) -> Option<ResizeDirection> {
    Some(match (x, y) {
        (-1, -1) => ResizeDirection::NorthWest,
        (0, -1) => ResizeDirection::North,
        (1, -1) => ResizeDirection::NorthEast,
        (-1, 0) => ResizeDirection::West,
        (1, 0) => ResizeDirection::East,
        (-1, 1) => ResizeDirection::SouthWest,
        (0, 1) => ResizeDirection::South,
        (1, 1) => ResizeDirection::SouthEast,
        _ => return None,
    })
}

/// The way a press at `p` resizes the window `w`, whose border is `border` wide; `None` inside it
/// and outside the window. The last pixel of a side is at its maximum less one.
pub fn resize_hit(w: Rect, p: Pos2, border: f32) -> Option<ResizeDirection> {
    let inside = (w.left()..w.right()).contains(&p.x) && (w.top()..w.bottom()).contains(&p.y);
    if !inside || border.is_nan() || border <= 0.0 {
        return None;
    }
    let near = |within| (end(p.x, w.left(), w.right(), within), end(p.y, w.top(), w.bottom(), within));
    let corner = near(corner_reach(border));
    if corner.0 != 0 && corner.1 != 0 {
        return direction(corner.0, corner.1);
    }
    let (x, y) = near(border);
    direction(x, y)
}

fn cursor(way: ResizeDirection) -> CursorIcon {
    match way {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

/// The part of the frame `w` that resizes towards `(x, y)`. The sides stop where the corners start.
fn zone(w: Rect, x: i8, y: i8, border: f32) -> Rect {
    let reach = corner_reach(border);
    let deep = if x != 0 && y != 0 { reach } else { border };
    let span = |towards: i8, from: f32, to: f32| match towards {
        -1 => (from, from + deep),
        1 => (to - deep, to),
        _ => (from + reach, (to - reach).max(from + reach)),
    };
    let ((left, right), (top, bottom)) = (span(x, w.left(), w.right()), span(y, w.top(), w.bottom()));
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

/// Lets the window be resized by its border, over everything it shows. A maximized or full-screen
/// window has no border.
pub fn resize_zones(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let (fixed, native) = ctx.input(|i| {
        let view = i.viewport();
        (view.maximized == Some(true) || view.fullscreen == Some(true), view.native_pixels_per_point)
    });
    if fixed {
        return;
    }
    // The border keeps its size on the screen when the interface is zoomed.
    let points = ctx.pixels_per_point();
    let border = resize_border_px(native.unwrap_or(points)) / points;
    let window = ctx.content_rect();
    let above = LayerId::new(Order::Foreground, Id::unique("window-border"));
    let frame = ui.new_child(UiBuilder::new().layer_id(above).max_rect(window));
    for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
        let Some(way) = direction(x, y) else { continue };
        let grip = frame.interact(zone(window, x, y, border), Id::unique(("window-border", x, y)), Sense::drag());
        if grip.on_hover_cursor(cursor(way)).drag_started_by(PointerButton::Primary) {
            super::input::hand_press_to_os(&ctx, ViewportCommand::BeginResize(way));
        }
    }
}

/// The physical size that keeps a window's logical size when its DPI changes, for Windows'
/// `WM_GETDPISCALEDSIZE`. Rounded to the nearest pixel, as winit rounds the size it sets afterwards;
/// `None` for a DPI or a size that is not positive.
pub fn dpi_scaled_size((width, height): (i32, i32), old_dpi: u32, new_dpi: u32) -> Option<(i32, i32)> {
    let positive = width > 0 && height > 0 && old_dpi > 0 && new_dpi > 0;
    let ratio = f64::from(new_dpi) / f64::from(old_dpi.max(1));
    let side = |px: i32| (f64::from(px) * ratio).round().clamp(1.0, f64::from(i32::MAX)) as i32;
    positive.then(|| (side(width), side(height)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ResizeDirection::*;
    use egui::vec2;

    #[test]
    fn the_border_grows_with_the_scale() {
        for (percent, px) in [(100.0, 8.0), (125.0, 10.0), (150.0, 12.0), (175.0, 14.0), (200.0, 16.0), (300.0, 24.0)] {
            assert_eq!(resize_border_px(percent / 100.0), px, "{percent} %");
        }
        assert_eq!(resize_border_px(0.01), 1.0, "never nothing to grab");
        for nonsense in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(resize_border_px(nonsense), 8.0, "{nonsense}");
        }
    }

    /// Walks the pixels of each side: the corner, then the side, then the corner at its other end.
    #[test]
    fn a_side_is_a_corner_a_run_and_a_corner() {
        let window = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 700.0));
        let (first_x, last_x, first_y, last_y) = (100.0, 1099.0, 50.0, 749.0);
        let hit = |x, y| resize_hit(window, pos2(x, y), 12.0);
        for (y, west, side, east) in [(first_y, NorthWest, North, NorthEast), (last_y, SouthWest, South, SouthEast)] {
            for (x, way) in
                [(first_x, west), (first_x + 23.0, west), (first_x + 24.0, side), (last_x - 24.0, side), (last_x - 23.0, east), (last_x, east)]
            {
                assert_eq!(hit(x, y), Some(way), "({x}, {y})");
            }
        }
        for (x, north, side, south) in [(first_x, NorthWest, West, SouthWest), (last_x, NorthEast, East, SouthEast)] {
            for (y, way) in
                [(first_y, north), (first_y + 23.0, north), (first_y + 24.0, side), (last_y - 24.0, side), (last_y - 23.0, south), (last_y, south)]
            {
                assert_eq!(hit(x, y), Some(way), "({x}, {y})");
            }
        }
    }

    #[test]
    fn only_the_border_resizes() {
        let window = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 700.0));
        for (x, y, way) in [
            (111.0, 400.0, Some(West)),
            (112.0, 400.0, None),
            (1088.0, 400.0, Some(East)),
            (1087.0, 400.0, None),
            (600.0, 61.0, Some(North)),
            (600.0, 62.0, None),
            (600.0, 738.0, Some(South)),
            (600.0, 737.0, None),
            (600.0, 400.0, None),
            (99.0, 400.0, None),
            (1100.0, 400.0, None),
            (600.0, 49.0, None),
            (600.0, 750.0, None),
        ] {
            assert_eq!(resize_hit(window, pos2(x, y), 12.0), way, "({x}, {y})");
        }
        for border in [0.0, -4.0, f32::NAN] {
            assert_eq!(resize_hit(window, pos2(100.0, 400.0), border), None, "a border of {border}");
        }
        assert_eq!(resize_hit(Rect::NOTHING, pos2(100.0, 400.0), 12.0), None);
    }

    /// The zones egui senses are the hit test Windows gets: every point of the frame agrees.
    #[test]
    fn the_zones_agree_with_the_hit_test() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 120.0));
        for (x, y) in (0..200).flat_map(|x| (0..120).map(move |y| (x as f32 + 0.5, y as f32 + 0.5))) {
            let zones = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j)));
            let over: Vec<_> = zones.filter(|(i, j)| zone(window, *i, *j, 8.0).contains(pos2(x, y))).filter_map(|(i, j)| direction(i, j)).collect();
            assert_eq!(over, Vec::from_iter(resize_hit(window, pos2(x, y), 8.0)), "({x}, {y})");
        }
    }

    #[test]
    fn another_dpi_keeps_the_logical_size() {
        for (size, dpi, scaled) in [
            ((1600, 1000), (96, 144), Some((2400, 1500))),
            ((2400, 1500), (144, 96), Some((1600, 1000))),
            ((1001, 777), (120, 192), Some((1602, 1243))),
            ((1001, 777), (96, 96), Some((1001, 777))),
            ((1001, 777), (0, 96), None),
            ((1001, 777), (96, 0), None),
            ((0, 777), (96, 144), None),
        ] {
            assert_eq!(dpi_scaled_size(size, dpi.0, dpi.1), scaled, "{size:?} from {dpi:?}");
        }
    }
}
