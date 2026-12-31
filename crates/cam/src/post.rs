// SPDX-License-Identifier: MIT OR Apache-2.0
//! G-code output.

use std::fmt::Write as _;

use crate::{CamError, CycleKind, Move, P, Setup, Tool, Toolpath, arc_sweep, invalid};

/// The flavour of G-code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// ISO 6983 as most controls read it: tool change by `T1 M6`, program end `M30`.
    Iso,
    /// GRBL hobby controllers: no tool change, program end `M2`.
    Grbl,
}

pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".to_string() } else { t.to_string() }
}

/// A comment safe for every control: printable ASCII with no parentheses or line breaks. The
/// accented letters of an operation's name lose their accent, anything else unreadable is left out.
pub(crate) fn comment(s: &str) -> String {
    let plain = |c: char| match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'Á' | 'À' | 'Â' | 'Ä' | 'Ã' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ñ' => 'n',
        'Ñ' => 'N',
        'ç' => 'c',
        'Ç' => 'C',
        c if c.is_whitespace() => ' ',
        other => other,
    };
    s.chars().map(plain).filter(|c| (c.is_ascii_graphic() || *c == ' ') && !matches!(c, '(' | ')' | ';' | '%')).take(60).collect()
}

/// The peck depth written as `Q`: rounded up to the three decimals of the program, since a peck
/// rounded down stops short of the bottom and the control adds one more to finish.
fn peck(depth: f64, pecks: u32) -> f64 {
    (depth / f64::from(pecks) * 1000.0 - 1e-6).ceil() / 1000.0
}

/// The smallest and largest value each axis reaches along the path, arcs' bulges included.
fn extents(path: &Toolpath) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut grow = |p: [f64; 3]| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    };
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let (Move::Arc { to, center, ccw, .. }, Some(a)) = (m, at) {
            let r = (a[0] - center[0]).hypot(a[1] - center[1]);
            let sweep = arc_sweep([a[0], a[1]], [to[0], to[1]], *center, *ccw);
            let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
            for q in 0..4 {
                // Where the circle's extreme points fall, measured along the direction of travel.
                let target = q as f64 * std::f64::consts::FRAC_PI_2;
                let mut d = if *ccw { target - a0 } else { a0 - target };
                while d < 0.0 {
                    d += std::f64::consts::TAU;
                }
                while d >= std::f64::consts::TAU {
                    d -= std::f64::consts::TAU;
                }
                if d <= sweep {
                    grow([center[0] + r * target.cos(), center[1] + r * target.sin(), to[2]]);
                }
            }
        }
        grow(m.end());
        at = Some(m.end());
    }
    lo[0].is_finite().then_some((lo, hi))
}

fn has_tap(path: &Toolpath) -> bool {
    path.moves.iter().any(|m| matches!(m, Move::Cycle { kind: CycleKind::Tap, .. }))
}

/// [`post`] with a work offset and a check against the machine's travel: a program that leaves
/// the box is an error naming the axis and the reach, never G-code.
pub fn post_with(name: &str, tool: &Tool, path: &Toolpath, safe_z: f64, dialect: Dialect, setup: &Setup) -> Result<String, CamError> {
    check(path, safe_z, dialect, setup)?;
    Ok(render(name, tool, path, safe_z, dialect, setup))
}

/// Whether the dialect can run the path and the machine can reach all of it.
fn check(path: &Toolpath, safe_z: f64, dialect: Dialect, setup: &Setup) -> Result<(), CamError> {
    setup.check()?;
    if dialect == Dialect::Grbl && has_tap(path) {
        return Err(CamError::Unsupported(
            "GRBL cannot tap: it cannot reverse the spindle in step with the feed. Use the iso dialect on a control with rigid tapping.".to_string(),
        ));
    }
    if let (Some(t), Some((lo, hi))) = (&setup.travel, extents(&path.expanded())) {
        let eps = 1e-6;
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            if lo[k] < t.min[k] - eps || hi[k] > t.max[k] + eps {
                return Err(CamError::Unsupported(format!(
                    "The program reaches {axis} {} to {}, outside the machine's travel of {} to {}.",
                    num(lo[k]),
                    num(hi[k]),
                    num(t.min[k]),
                    num(t.max[k])
                )));
            }
        }
        if safe_z > t.max[2] + eps {
            return Err(CamError::Unsupported(format!("The safe height Z {} is above the machine's travel of Z {}.", num(safe_z), num(t.max[2]))));
        }
    }
    Ok(())
}

/// One operation of a [`program`].
#[derive(Clone, Copy, Debug)]
pub struct Step<'a> {
    /// Written as a comment where the operation starts.
    pub name: &'a str,
    pub tool: &'a Tool,
    /// The tool's place in the machine's changer, `T1` to `T999`, and its length offset, `H1` to `H999`.
    pub number: u32,
    pub path: &'a Toolpath,
    pub safe_z: f64,
}

/// Most operations in one program.
pub const MAX_STEPS: usize = 200;

/// One program for several operations in order, on one work offset. The tool is changed only when
/// the next operation has another number, with the spindle stopped, and comes back down under its
/// own length offset (`G43 H`). Between operations the tool travels at the highest of their safe
/// heights. The checks of [`post_with`] apply to every operation. GRBL changes no tools, so there
/// all the operations must share one.
pub fn program(name: &str, steps: &[Step], dialect: Dialect, setup: &Setup) -> Result<String, CamError> {
    if steps.is_empty() {
        return Err(invalid("The program has no operations."));
    }
    if steps.len() > MAX_STEPS {
        return Err(CamError::TooLarge(format!("A program takes at most {MAX_STEPS} operations.")));
    }
    let mut moves = 0.0;
    for (i, step) in steps.iter().enumerate() {
        let at = |e: CamError| {
            let named = |m: String| format!("Operation {} ({}): {m}", i + 1, comment(step.name));
            match e {
                CamError::Invalid(m) => CamError::Invalid(named(m)),
                CamError::TooLarge(m) => CamError::TooLarge(named(m)),
                CamError::Unsupported(m) => CamError::Unsupported(named(m)),
                CamError::Stopped => CamError::Stopped,
            }
        };
        step.tool.check().map_err(at)?;
        if !(1..=999).contains(&step.number) {
            return Err(at(invalid("the tool number must be from 1 to 999.")));
        }
        if !(step.safe_z.is_finite() && step.safe_z > 0.0 && step.safe_z <= crate::MAX_HEIGHT) {
            return Err(at(invalid("the safe height must be a positive number.")));
        }
        if let Some(other) = steps.iter().take(i).find(|s| s.number == step.number && size(s.tool) != size(step.tool)) {
            return Err(at(CamError::Invalid(format!(
                "T{} has {} here and {} before; give each tool its own number.",
                step.number,
                size(step.tool),
                size(other.tool)
            ))));
        }
        if dialect == Dialect::Grbl && steps.first().is_some_and(|s| s.number != step.number) {
            return Err(at(CamError::Unsupported("GRBL cannot change tools: write one program per tool.".to_string())));
        }
        check(step.path, step.safe_z, dialect, setup).map_err(at)?;
        moves += step.path.moves.len() as f64;
    }
    crate::check_moves(moves)?;
    let clear = steps.iter().map(|s| s.safe_z).fold(0.0, f64::max);
    let mut out = String::new();
    head(&mut out, name, setup);
    let mut before: Option<&Step> = None;
    for step in steps {
        let changed = before.is_none_or(|b| b.number != step.number);
        if changed && before.is_some() {
            let _ = writeln!(out, "M5");
        }
        let _ = writeln!(out, "({})", comment(step.name));
        if changed && dialect == Dialect::Iso {
            let _ = writeln!(out, "T{} M6 ({})", step.number, size(step.tool));
        }
        if changed || before.is_none_or(|b| num(b.tool.spindle_rpm) != num(step.tool.spindle_rpm)) {
            let _ = writeln!(out, "S{} M3", num(step.tool.spindle_rpm));
        }
        if changed && dialect == Dialect::Iso {
            let _ = writeln!(out, "G0 G43 H{} Z{}", step.number, num(clear));
        } else {
            let _ = writeln!(out, "G0 Z{}", num(clear));
        }
        // The tool is over the last operation's end: it crosses to the next one before going down.
        if let Some([x, y, _]) = step.path.moves.first().map(Move::end) {
            let _ = writeln!(out, "X{} Y{}", num(x), num(y));
        }
        body(&mut out, step.path, dialect);
        before = Some(step);
    }
    foot(&mut out, clear, dialect);
    Ok(out)
}

/// The program for one operation, on work offset G54 with no travel check. `name` goes in the
/// first comment line.
pub fn post(name: &str, tool: &Tool, path: &Toolpath, safe_z: f64, dialect: Dialect) -> String {
    render(name, tool, path, safe_z, dialect, &Setup::default())
}

/// What the operator has to load: a ball where a flat end mill is meant cuts something else.
fn size(tool: &Tool) -> String {
    let round = if tool.corner > 0.0 { format!(", corner radius {}", num(tool.corner)) } else { String::new() };
    format!("diameter {}{round}", num(tool.diameter))
}

fn head(out: &mut String, name: &str, setup: &Setup) {
    let _ = writeln!(out, "({})", comment(name));
    let _ = writeln!(out, "(Made by Torno; units millimetres, stock top at Z0)");
    if let Some(said) = setup.turned.and_then(|t| t.said()) {
        let _ = writeln!(out, "({said})");
    }
    let _ = writeln!(out, "G21 G90 G17 G94");
    let _ = writeln!(out, "G{}", setup.wcs);
}

fn foot(out: &mut String, safe_z: f64, dialect: Dialect) {
    let _ = writeln!(out, "M5");
    let _ = writeln!(out, "G0 Z{}", num(safe_z));
    let _ = writeln!(out, "{}", if dialect == Dialect::Iso { "M30" } else { "M2" });
}

fn render(name: &str, tool: &Tool, path: &Toolpath, safe_z: f64, dialect: Dialect, setup: &Setup) -> String {
    let mut out = String::new();
    head(&mut out, name, setup);
    let _ = writeln!(out, "G0 Z{}", num(safe_z));
    if dialect == Dialect::Iso {
        let _ = writeln!(out, "T1 M6 ({})", size(tool));
    }
    let _ = writeln!(out, "S{} M3", num(tool.spindle_rpm));
    // Moving the axis without the spindle reversing would wreck a tap, so the program says that the
    // tapping is missing.
    if dialect == Dialect::Grbl && has_tap(path) {
        let _ = writeln!(out, "(NOT WRITTEN: GRBL cannot tap; use the iso dialect)");
        let _ = writeln!(out, "M5");
        let _ = writeln!(out, "M2");
        return out;
    }
    body(&mut out, path, dialect);
    foot(&mut out, safe_z, dialect);
    out
}

/// The path's moves, each written out in full where the control can't be assumed to hold the last
/// value: at the start, and after a canned cycle.
fn body(out: &mut String, path: &Toolpath, dialect: Dialect) {
    // Where the tool is, as the program says it (empty: not yet), so each number is written once.
    let mut said = [const { String::new() }; 3];
    let mut mode = 0u8;
    let mut feed = f64::NAN;
    // GRBL has no canned cycles: they are written out as moves there.
    let path = if dialect == Dialect::Grbl { path.expanded() } else { std::borrow::Cow::Borrowed(path) };
    // The canned cycle in force (its numbers), until G80 cancels it.
    let mut canned: Option<(CycleKind, f64, f64, u32, f64)> = None;
    for m in &path.moves {
        if let Move::Cycle { kind, at: xy, retract, bottom, pecks, feed: f } = *m {
            let pecks = if kind == CycleKind::Drill { pecks } else { 1 };
            let key = (kind, bottom, retract, pecks, f);
            let mut line = String::new();
            if canned != Some(key) {
                let code = match kind {
                    CycleKind::Drill if pecks > 1 => 83,
                    CycleKind::Drill => 81,
                    CycleKind::Tap => 84,
                    CycleKind::Bore => 85,
                };
                let _ = write!(line, "G98 G{code} ");
            }
            let _ = write!(line, "X{} Y{} ", num(xy[0]), num(xy[1]));
            if canned != Some(key) {
                let _ = write!(line, "Z{} R{} ", num(bottom), num(retract));
                if pecks > 1 {
                    let _ = write!(line, "Q{} ", num(peck(bottom.abs(), pecks)));
                }
                if f != feed {
                    let _ = write!(line, "F{}", num(f));
                    feed = f;
                }
            }
            let _ = writeln!(out, "{}", line.trim_end());
            canned = Some(key);
            said = [xy[0], xy[1], retract].map(num);
            mode = u8::MAX;
            continue;
        }
        if canned.take().is_some() {
            let _ = writeln!(out, "G80");
        }
        let (code, p, f, arc) = match m {
            Move::Rapid(p) => (0u8, *p, None, None),
            Move::Feed(p, f) => (1u8, *p, Some(*f), None),
            Move::Arc { to, center, ccw, feed } => (if *ccw { 3u8 } else { 2u8 }, *to, Some(*feed), Some(*center)),
            Move::Cycle { .. } => continue,
        };
        let mut line = String::new();
        if code != mode {
            let _ = write!(line, "G{code} ");
        }
        let new = p.map(num);
        for (k, (axis, (new, old))) in ["X", "Y", "Z"].iter().zip(new.iter().zip(&said)).enumerate() {
            // An arc always names X and Y: an arc that ends where it began is a full circle.
            if new != old || (arc.is_some() && k < 2) {
                let _ = write!(line, "{axis}{new} ");
            }
        }
        if let Some(c) = arc {
            // The centre is given from the start as the control reads it, the rounded one.
            let from: P = [said[0].parse().unwrap_or(0.0), said[1].parse().unwrap_or(0.0)];
            let _ = write!(line, "I{} J{} ", num(c[0] - from[0]), num(c[1] - from[1]));
        }
        if let Some(f) = f
            && f != feed
        {
            let _ = write!(line, "F{}", num(f));
            feed = f;
        }
        let line = line.trim_end();
        if !line.is_empty() {
            let _ = writeln!(out, "{line}");
        }
        mode = code;
        said = new;
    }
    if canned.is_some() {
        let _ = writeln!(out, "G80");
    }
}
