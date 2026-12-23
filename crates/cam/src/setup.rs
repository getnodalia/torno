// SPDX-License-Identifier: MIT OR Apache-2.0
//! The job around the operations: where the work sits on the machine, how far the machine
//! reaches, starting feeds and speeds, and the sheet an operator reads at the machine.

use std::fmt::Write as _;

use crate::{CamError, Stock, Tool, invalid};

/// Where the program's coordinates sit on the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// The work coordinate system the program selects: 54 to 59 (`G54` … `G59`).
    pub wcs: u8,
    /// How far the machine reaches, in the program's own coordinates. `None` checks nothing.
    pub travel: Option<Travel>,
    /// How the part is turned from the way it was modelled. Said to the operator, not applied: the
    /// program's coordinates are the turned part's already.
    pub turned: Option<Turned>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { wcs: 54, travel: None, turned: None }
    }
}

/// The directions of the part, as it was modelled, that are the program's Z+ and X+.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turned {
    pub up: [f64; 3],
    pub x: [f64; 3],
}

impl Turned {
    /// What the operator reads, or nothing when the part stands as it was modelled.
    pub(crate) fn said(&self) -> Option<String> {
        let (up, x) = (direction(self.up), direction(self.x));
        (up != "Z+" || x != "X+").then(|| format!("Part turned: Z+ is its {up}, X+ is its {x}"))
    }
}

/// A direction of the part by its axis, `Y-`, or by its components when it lies on none.
pub fn direction(d: [f64; 3]) -> String {
    for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
        if d.iter().enumerate().all(|(i, v)| if i == k { v.abs() > 1e-9 } else { v.abs() <= 1e-9 }) {
            return format!("{axis}{}", if d.get(k).is_some_and(|v| *v < 0.0) { "-" } else { "+" });
        }
    }
    d.map(crate::post::num).join(" ")
}

/// The box the tool may move in, in work coordinates, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Travel {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Setup {
    pub(crate) fn check(&self) -> Result<(), CamError> {
        if !(54..=59).contains(&self.wcs) {
            return Err(invalid("The work offset is G54 to G59: give a number from 54 to 59."));
        }
        if let Some(t) = &self.travel
            && (t.min.iter().chain(t.max.iter()).any(|v| !v.is_finite()) || t.min.iter().zip(&t.max).any(|(a, b)| a > b))
        {
            return Err(invalid("The machine travel must be finite, with each minimum at most its maximum."));
        }
        Ok(())
    }
}

/// The material being cut, for [`feeds_speeds`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Aluminium,
    Brass,
    MildSteel,
    StainlessSteel,
    Plastic,
    Hardwood,
}

impl Material {
    /// Carbide surface speed, m/min, and chip load per tooth as a fraction of the tool diameter.
    fn data(self) -> (f64, f64) {
        match self {
            Material::Aluminium => (250.0, 0.012),
            Material::Brass => (150.0, 0.010),
            Material::MildSteel => (100.0, 0.006),
            Material::StainlessSteel => (60.0, 0.004),
            Material::Plastic => (200.0, 0.015),
            Material::Hardwood => (300.0, 0.012),
        }
    }
}

/// Starting feed and spindle speed for a carbide end mill: the surface speed gives the spindle
/// speed (capped at `max_rpm`), the chip load times the teeth and the speed gives the feed, and
/// the plunge is a third of it. These are rule-of-thumb starting values for a rigid machine, not
/// a validated cutting model: check them against the tool maker's data.
pub fn feeds_speeds(material: Material, diameter: f64, flutes: u32, max_rpm: f64) -> Result<Tool, CamError> {
    if !(diameter.is_finite() && diameter > 0.0 && diameter <= 1000.0) {
        return Err(invalid("The tool's diameter must be a positive number."));
    }
    if flutes == 0 || flutes > 12 {
        return Err(invalid("Give the number of flutes, from 1 to 12."));
    }
    if !(max_rpm.is_finite() && max_rpm >= 1.0) {
        return Err(invalid("The spindle's top speed must be at least 1 rev/min."));
    }
    let (vc, chip) = material.data();
    let rpm = (vc * 1000.0 / (std::f64::consts::PI * diameter)).min(max_rpm);
    let feed = rpm * flutes as f64 * chip * diameter;
    Ok(Tool { diameter, feed, plunge_feed: feed / 3.0, spindle_rpm: rpm, corner: 0.0 })
}

/// One operation on the setup sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetLine {
    pub name: String,
    /// The tool's place in the machine's changer, when the program gives it one.
    pub number: Option<u32>,
    pub tool: Tool,
    /// Depth below the stock top, mm.
    pub depth: f64,
    pub length_mm: f64,
    pub seconds: f64,
}

fn num(v: f64) -> String {
    if !v.is_finite() {
        return "-".to_string();
    }
    let s = format!("{v:.2}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" { "0".to_string() } else { t.to_string() }
}

fn clock(secs: f64) -> String {
    if !(secs.is_finite() && secs >= 0.0) {
        return "-".to_string();
    }
    let total = secs.round() as u64;
    let (m, s) = (total / 60, total % 60);
    if m == 0 { format!("{s} s") } else { format!("{m} min {s} s") }
}

/// The material a setup starts with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    /// An uncut block of this size, its top at Z0.
    Whole([f64; 3]),
    /// What earlier setups left, between these heights.
    Left { bottom: f64, top: f64 },
}

impl Block {
    pub fn of(stock: &Stock) -> Self {
        Self::Whole([stock.max[0] - stock.min[0], stock.max[1] - stock.min[1], stock.thickness])
    }
}

/// The sheet an operator reads at the machine: the job, the work offset, the stock and each
/// operation's tool, speeds, depth and time.
pub fn setup_sheet(title: &str, setup: &Setup, block: Option<Block>, lines: &[SheetLine]) -> String {
    let mut out = String::new();
    let clean: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    let _ = writeln!(out, "Setup sheet: {clean}");
    let _ = writeln!(out, "Work offset: G{}", setup.wcs);
    if let Some(said) = setup.turned.and_then(|t| t.said()) {
        let _ = writeln!(out, "{said}");
    }
    match block {
        Some(Block::Whole([x, y, z])) => {
            let _ = writeln!(out, "Stock: {} x {} x {} mm (X x Y x Z), top face at Z0", num(x), num(y), num(z));
        }
        Some(Block::Left { bottom, top }) => {
            let _ = writeln!(out, "Stock: what the setups before this one left, from Z{} to Z{}", num(bottom), num(top));
        }
        None => {}
    }
    if let Some(t) = &setup.travel {
        let _ = writeln!(
            out,
            "Machine travel: X {} to {}, Y {} to {}, Z {} to {} mm",
            num(t.min[0]),
            num(t.max[0]),
            num(t.min[1]),
            num(t.max[1]),
            num(t.min[2]),
            num(t.max[2])
        );
    }
    if lines.is_empty() {
        let _ = writeln!(out, "No operations.");
        return out;
    }
    let mut total = 0.0;
    for (i, l) in lines.iter().enumerate() {
        let name: String = l.name.chars().filter(|c| !c.is_control()).take(60).collect();
        let _ = writeln!(out, "{}. {name}", i + 1);
        let _ = writeln!(
            out,
            "   Tool {}{} mm{}, spindle {} rev/min, feed {} mm/min, plunge {} mm/min",
            l.number.map(|n| format!("T{n}, ")).unwrap_or_default(),
            num(l.tool.diameter),
            if l.tool.corner > 0.0 { format!(", corner radius {} mm", num(l.tool.corner)) } else { String::new() },
            num(l.tool.spindle_rpm),
            num(l.tool.feed),
            num(l.tool.plunge_feed)
        );
        let _ = writeln!(out, "   Depth {} mm, cutting length {} mm, time {}", num(l.depth), num(l.length_mm), clock(l.seconds));
        if l.seconds.is_finite() {
            total += l.seconds;
        }
    }
    let _ = writeln!(out, "Total machining time: {}", clock(total));
    out
}
