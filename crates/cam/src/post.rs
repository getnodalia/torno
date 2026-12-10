// SPDX-License-Identifier: MIT OR Apache-2.0
//! G-code output.

use std::fmt::Write as _;

use crate::{Move, Tool, Toolpath};

/// The flavour of G-code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// ISO 6983 as most controls read it: tool change by `T1 M6`, program end `M30`.
    Iso,
    /// GRBL hobby controllers: no tool change, program end `M2`.
    Grbl,
}

fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".to_string() } else { t.to_string() }
}

/// A comment safe for every control: no parentheses or line breaks.
fn comment(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '(' | ')' | '\n' | '\r' | ';')).take(60).collect()
}

/// The program for one operation. `name` goes in the first comment line.
pub fn post(name: &str, tool: &Tool, path: &Toolpath, safe_z: f64, dialect: Dialect) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "({})", comment(name));
    let _ = writeln!(out, "(Made by Torno; units millimetres, stock top at Z0)");
    let _ = writeln!(out, "G21 G90 G17 G94");
    let _ = writeln!(out, "G0 Z{}", num(safe_z));
    if dialect == Dialect::Iso {
        let _ = writeln!(out, "T1 M6 (diameter {})", num(tool.diameter));
    }
    let _ = writeln!(out, "S{} M3", num(tool.spindle_rpm));
    let mut at = [f64::NAN; 3];
    let mut mode = 0u8;
    let mut feed = f64::NAN;
    for m in &path.moves {
        let (code, p, f) = match m {
            Move::Rapid(p) => (0u8, *p, None),
            Move::Feed(p, f) => (1u8, *p, Some(*f)),
        };
        let mut line = String::new();
        if code != mode {
            let _ = write!(line, "G{code} ");
        }
        for (axis, (new, old)) in ["X", "Y", "Z"].iter().zip(p.iter().zip(at.iter())) {
            if num(*new) != num(*old) || old.is_nan() {
                let _ = write!(line, "{axis}{} ", num(*new));
            }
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
        at = p;
    }
    let _ = writeln!(out, "M5");
    let _ = writeln!(out, "G0 Z{}", num(safe_z));
    let _ = writeln!(out, "{}", if dialect == Dialect::Iso { "M30" } else { "M2" });
    out
}
