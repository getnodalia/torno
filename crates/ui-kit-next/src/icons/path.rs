// SPDX-License-Identifier: MIT OR Apache-2.0
//! Path data: absolute `M L C Q A Z`.

use std::f64::consts::{FRAC_PI_2, TAU};

use tiny_skia::{Path, PathBuilder};

use super::svg::MAX_NUMBER;

const MAX_COMMANDS: usize = 20_000;

/// A cursor over path data.
struct Scanner<'a> {
    rest: &'a [u8],
}

impl Scanner<'_> {
    fn skip_separators(&mut self) {
        while let [b' ' | b'\t' | b'\r' | b'\n' | b',', rest @ ..] = self.rest {
            self.rest = rest;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_separators();
        self.rest.first().copied()
    }

    fn take(&mut self) -> Option<u8> {
        let next = self.peek()?;
        self.rest = self.rest.get(1..).unwrap_or_default();
        Some(next)
    }

    fn number_follows(&mut self) -> bool {
        matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b'-' | b'+'))
    }

    fn number(&mut self) -> Result<f64, String> {
        self.skip_separators();
        let bytes = self.rest;
        let digits = |mut at: usize| {
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            at
        };
        let sign = |at: usize| at + usize::from(matches!(bytes.get(at), Some(b'-' | b'+')));
        let mut end = digits(sign(0));
        if bytes.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            end = digits(sign(end + 1));
        }
        let text = bytes.get(..end).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("");
        let value: f64 = text.parse().map_err(|_| "a number is missing or malformed in path data".to_owned())?;
        if !value.is_finite() || value.abs() > MAX_NUMBER {
            return Err("a number in path data is out of range".to_owned());
        }
        self.rest = bytes.get(end..).unwrap_or_default();
        Ok(value)
    }

    /// Arc flags may run into what follows.
    fn flag(&mut self) -> Result<bool, String> {
        match self.take() {
            Some(b'0') => Ok(false),
            Some(b'1') => Ok(true),
            _ => Err("an arc flag is 0 or 1".to_owned()),
        }
    }

    fn point(&mut self) -> Result<(f64, f64), String> {
        Ok((self.number()?, self.number()?))
    }
}

/// `None` for a path that draws nothing. `total` counts commands over the whole document.
pub(super) fn parse_path(data: &str, total: &mut usize) -> Result<Option<Path>, String> {
    let mut scanner = Scanner { rest: data.as_bytes() };
    let mut path = PathBuilder::new();
    let (mut current, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut command = None;
    while let Some(next) = scanner.peek() {
        if next.is_ascii_alphabetic() {
            scanner.take();
            if command.is_none() && next != b'M' {
                return Err("path data starts with M".to_owned());
            }
            command = Some(next);
        } else if command == Some(b'Z') || !scanner.number_follows() {
            return Err("unexpected text in path data".to_owned());
        }
        *total += 1;
        if *total > MAX_COMMANDS {
            return Err("path data is too long".to_owned());
        }
        match command.ok_or("path data starts with M")? {
            b'M' => {
                current = scanner.point()?;
                start = current;
                path.move_to(current.0 as f32, current.1 as f32);
                // Further pairs are lines.
                command = Some(b'L');
            }
            b'L' => {
                current = scanner.point()?;
                path.line_to(current.0 as f32, current.1 as f32);
            }
            b'Q' => {
                let (control, end) = (scanner.point()?, scanner.point()?);
                path.quad_to(control.0 as f32, control.1 as f32, end.0 as f32, end.1 as f32);
                current = end;
            }
            b'C' => {
                let (a, b, end) = (scanner.point()?, scanner.point()?, scanner.point()?);
                path.cubic_to(a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32, end.0 as f32, end.1 as f32);
                current = end;
            }
            b'A' => {
                let radii = scanner.point()?;
                let turn = scanner.number()?;
                let (large, sweep) = (scanner.flag()?, scanner.flag()?);
                let end = scanner.point()?;
                arc(&mut path, current, radii, turn.to_radians(), large, sweep, end);
                current = end;
            }
            b'Z' => {
                path.close();
                current = start;
            }
            other => return Err(format!("path command {:?} is not read", char::from(other))),
        }
    }
    Ok(path.finish())
}

/// An elliptical arc as cubic curves (SVG implementation notes, F.6).
fn arc(path: &mut PathBuilder, from: (f64, f64), radii: (f64, f64), turn: f64, large: bool, sweep: bool, to: (f64, f64)) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if from == to {
        return;
    }
    if rx < 1.0e-6 || ry < 1.0e-6 {
        path.line_to(to.0 as f32, to.1 as f32);
        return;
    }
    let (sin, cos) = turn.sin_cos();
    let half = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let p = (cos * half.0 + sin * half.1, -sin * half.0 + cos * half.1);
    // Radii too small to reach are scaled up.
    let reach = (p.0 / rx).powi(2) + (p.1 / ry).powi(2);
    if reach > 1.0 {
        rx *= reach.sqrt();
        ry *= reach.sqrt();
    }
    let denominator = (rx * p.1).powi(2) + (ry * p.0).powi(2);
    let factor = if denominator > 0.0 { (((rx * ry).powi(2) - denominator).max(0.0) / denominator).sqrt() } else { 0.0 };
    let factor = if large == sweep { -factor } else { factor };
    let c = (factor * rx * p.1 / ry, -factor * ry * p.0 / rx);
    let centre = (cos * c.0 - sin * c.1 + (from.0 + to.0) / 2.0, sin * c.0 + cos * c.1 + (from.1 + to.1) / 2.0);
    let angle = |x: f64, y: f64| y.atan2(x);
    let first = angle((p.0 - c.0) / rx, (p.1 - c.1) / ry);
    let mut span = angle((-p.0 - c.0) / rx, (-p.1 - c.1) / ry) - first;
    if sweep && span < 0.0 {
        span += TAU;
    } else if !sweep && span > 0.0 {
        span -= TAU;
    }
    if !span.is_finite() || !centre.0.is_finite() || !centre.1.is_finite() {
        path.line_to(to.0 as f32, to.1 as f32);
        return;
    }
    let pieces = (span.abs() / FRAC_PI_2).ceil().clamp(1.0, 4.0);
    let step = span / pieces;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    // A point of the ellipse and its tangent.
    let at = |a: f64| {
        let (s, co) = a.sin_cos();
        let point = (centre.0 + rx * co * cos - ry * s * sin, centre.1 + rx * co * sin + ry * s * cos);
        let tangent = (-rx * s * cos - ry * co * sin, -rx * s * sin + ry * co * cos);
        (point, tangent)
    };
    let pieces = pieces as u32;
    for i in 0..pieces {
        let a = first + step * f64::from(i);
        let ((p0, t0), (p1, t1)) = (at(a), at(a + step));
        let end = if i + 1 == pieces { to } else { p1 };
        path.cubic_to(
            (p0.0 + k * t0.0) as f32,
            (p0.1 + k * t0.1) as f32,
            (p1.0 - k * t1.0) as f32,
            (p1.1 - k * t1.1) as f32,
            end.0 as f32,
            end.1 as f32,
        );
    }
}
