//! `cam.*`: the toolpath and G-code of one 2.5D milling operation (facing, contour, pocket, slot,
//! chamfer, bore or drill) from outlines, a tool and cut settings given in the call
//! (`nodalia-cam`). `cam.toolpath` takes any of them by name; `cam.facing` … `cam.drill` are the
//! same call with the operation fixed, one per button of the Manufacture workspace. `cam.setup`
//! checks a work offset and machine travel, `cam.feeds_speeds` suggests a tool's speeds and
//! `cam.setup_sheet` writes the sheet an operator reads; `cam.job` (see `cam_job`) puts several
//! operations in one program and `cam.setups` (see `cam_setups`) makes one for each way of holding a part. An operation reads the design only through
//! `sketch` (and `profile`), see `cam_sketch`, or through `face`, see `cam_face`. Nothing is
//! changed, so none of them has an undo step.

use std::sync::Arc;

use nodalia_cam::{CamError, Cut, Cutter, Dialect, Material, Placement, Report, SheetLine, Side, Simulation, Step, Stock, Tool, Toolpath, Travel};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use super::cam_body::Shape;
use super::cam_frame::{Frame, FrameIn, UPRIGHT};
use crate::params::bad;
use crate::{Result, Session};

const CMD: &str = "cam.toolpath";

macro_rules! operation_doc {
    () => {
        "tool: {diameter, feed, plunge_feed, spindle_rpm, corner?} (mm, mm/min, rev/min; for a chamfer the V cutter's widest diameter; corner is the radius of its rounded edge: 0, the default, is flat and half the diameter is a ball) or the name of a tool saved with `cam.tool_save` (a V cutter then brings its angle, an end mill the radius of its edge); number? (1 to 999, its place in the changer: the iso program then calls it with its length offset, T M6 and G43 H; without one it is T1 with no offset); \
     cut: {depth, step_down, safe_z, stepover (0 to 0.5 of the diameter)} (mm; the stock top is z 0; a chamfer uses only safe_z); \
     facing: rect [min_x, min_y, max_x, max_y]; contour/pocket: outline [[x, y], …] (flattened, mm), ramp? (the angle in degrees, 0.5 to 45, at which they go down along their own path instead of plunging straight down), contour also side \"inside\" | \"outside\" | \"on\" (default outside), pocket also islands [[[x, y], …], …] and open? (true: the outline is only what to clear, and the tool goes past it by up to its radius wherever no island stands there, as on a step that comes out at the side of the part; the islands may then lie across the outline or outside it, and with a face they are whatever of its body stands just above the face); \
     slot: from [x, y], to [x, y], width (at least the tool's); chamfer: outline, side \"inside\" | \"outside\", width (across the top face), angle? (the cutter's included angle, default 90), tip? (its flat tip, default 0); \
     bore: center [x, y], hole_diameter (over the tool's, at most twice it; the step down is the depth of one turn); drill: points [[x, y], …], peck? (mm, default the step down), canned? (true writes one G81/G83 cycle per hole in the iso dialect; GRBL writes the moves out), cycle? \"drill\" (default) | \"tap\" (one G84 cycle per hole, needs pitch in mm; the feed is the pitch times the spindle speed, the tool's diameter is the thread's; iso only, GRBL refuses) | \"bore\" (one G85 cycle per hole, in and out at the plunge feed); a tap or a bore takes no peck; \
     parallel: passes side by side over a whole body of any shape, stepover apart, in steps down that each go only where the one before did not reach the part: body? (its name; the design's only one needs none), up? (\"Z+\", the default, \"Z-\", \"X+\", \"X-\", \"Y+\", \"Y-\" or [x, y, z]: which way it is held), direction? (which way the passes go, degrees round from x), leave? (material to leave all over it, mm), rect? (where the tool's axis may go, else over all the body); z 0 is then the body's highest point and cut.depth its height unless given; \
     rough: clears the block round and over a whole body before it is finished, level by level (one on each level face of the body, and between them at most the step down apart), at each going round the walls and then ring after ring a stepover further out: body?, up?, leave?, rect? and cut.depth as in a parallel, and ramp? as in a pocket; without rect it also goes past the body's edges, by almost the tool's radius; \
     waterline: finishes the walls of a whole body, once along them at each of the levels a rough has (so cut.step_down is how far apart its lines are) and down the same wall to the next without lifting, with the wall on the tool's right, or out and back along one that ends at the edge of rect: the same parameters as a rough, whose stepover it does not use; it leaves level and nearly level faces to a parallel; \
     sketch? (an id or name) with profile? (the index of one closed profile, default 0; a drill takes every profile's centre unless one is picked) instead of the outline, islands, rect, center or points: the tool comes down on the side the sketch faces, or on the other one with from_behind? true; \
     face? ([x, y, z] on a flat face of a body, or its name from model.faces) with face_body? instead of them too: the way it faces is up, its outer edge is the outline, the loops where the part stands up are a pocket's islands, and a drill or a bore goes down its round holes (hole_diameter chooses among several sizes, profile picks one from 0, sorted by x then y); z 0 is then the body's highest point, and cut.depth may be left out for a face below it, or for holes that end at one depth; \
     setup? {wcs: 54 to 59, travel?: {min: [x, y, z], max: [x, y, z]}}; \
     stock? {min: [x, y], max: [x, y], thickness} or {size: [x, y], thickness} (the block's top is z 0; one given by its size is centred on the face's body or on the sketch's profiles, or has its corner at x 0 y 0 when neither is read) and cell? (mm; default about 1/300 of its longer side, at most 1, and coarser for a job too big for that): also simulates the cut → simulation {removed_mm3, rapid_in_material, first_rapid_in_material, below_stock, cell_mm} or {error}; dialect? \"iso\" (default) | \"grbl\"; name? (a comment line); path? (true also returns the moves to draw: path [{cutting, points: [[x, y, z], …], seconds: [when the tool is at each], …}, …] in program coordinates, cut short at 100000 points when path_truncated is true, and the cutter {diameter, corner} or {diameter, angle, tip}) \
     → frame {origin, x, y, z}: the program's zero and axes in the part's coordinates (z is the way that is up; a side has its x level and its y up the part, the underside is the part rolled over its X; the origin is the part's, raised to the top of the face's body or to the sketch); face {body, z, top} or body {name, top, height} when one was read (heights along the way that is up), scallop_mm (parallel: how high the ridges between its passes are on a level floor), gcode, moves, cutting_length_mm, estimated_seconds (travel at 5000 mm/min), min_z"
    };
}

macro_rules! op {
    ($id:literal, $label:literal, $fn:ident, $name:literal, $panel:literal, $icon:literal) => {
        CommandSpec::new($id, $label, $fn).at("MANUFACTURE", $panel).icon($icon).noundo().read_only().any_part().params(concat!(
            "Fixes `operation` to \"",
            $name,
            "\"; ",
            operation_doc!()
        ))
    };
}

fn facing(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.facing", "facing", p)
}
fn contour(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.contour", "contour", p)
}
fn pocket(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.pocket", "pocket", p)
}
fn slot(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.slot", "slot", p)
}
fn chamfer(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.chamfer", "chamfer", p)
}
fn bore(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.bore", "bore", p)
}
fn drill(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.drill", "drill", p)
}

fn parallel(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.parallel", "parallel", p)
}
fn rough(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.rough", "rough", p)
}
fn waterline(s: &mut Session, p: &Value) -> Result<Value> {
    run_as(s, "cam.waterline", "waterline", p)
}

/// The same call as `cam.toolpath` with `operation` set (a call that names another one is refused).
fn run_as(s: &Session, cmd: &str, operation: &str, p: &Value) -> Result<Value> {
    let mut q = p.clone();
    let Some(obj) = q.as_object_mut() else { return Err(bad(cmd, "the parameters must be an object")) };
    match obj.get("operation").and_then(Value::as_str) {
        Some(o) if o != operation => return Err(bad(cmd, format!("this command is the {operation} operation, not {o}"))),
        _ => {
            obj.insert("operation".into(), json!(operation));
        }
    }
    answer(s, cmd, operation, &q)
}

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(CMD, "Toolpath", run).icon("sheet").noundo().read_only().any_part().params(
        concat!("operation: \"facing\" | \"contour\" | \"pocket\" | \"slot\" | \"chamfer\" | \"bore\" | \"drill\" | \"parallel\" | \"rough\" | \"waterline\"; ", operation_doc!()),
    ),
    CommandSpec::new("cam.setup", "Job setup", setup).at("MANUFACTURE", "SETUP").icon("origin").noundo().read_only().any_part().params(
        "wcs: 54 to 59 (the work offset the program selects); travel?: {min: [x, y, z], max: [x, y, z]} (the machine's reach in work coordinates, mm) → wcs, travel, checked",
    ),
    op!("cam.facing", "Facing", facing, "facing", "2D MILLING", "cam"),
    op!("cam.contour", "Contour", contour, "contour", "2D MILLING", "offset"),
    op!("cam.pocket", "Pocket", pocket, "pocket", "2D MILLING", "cut"),
    op!("cam.slot", "Slot", slot, "slot", "2D MILLING", "slot"),
    op!("cam.chamfer", "Chamfer", chamfer, "chamfer", "2D MILLING", "chamfer"),
    op!("cam.drill", "Drill", drill, "drill", "DRILLING", "hole"),
    op!("cam.bore", "Helical bore", bore, "bore", "DRILLING", "circle"),
    op!("cam.rough", "Roughing by levels", rough, "rough", "3D MILLING", "cam_rough"),
    op!("cam.parallel", "Parallel passes", parallel, "parallel", "3D MILLING", "cam_parallel"),
    op!("cam.waterline", "Walls by levels", waterline, "waterline", "3D MILLING", "cam_waterline"),
    CommandSpec::new("cam.feeds_speeds", "Feeds and speeds", feeds_speeds).icon("graph").noundo().read_only().any_part().params(
        "material: \"aluminium\" | \"brass\" | \"mild_steel\" | \"stainless_steel\" | \"plastic\" | \"hardwood\"; diameter (mm); flutes? (default 2); max_rpm? (default 24000) \
         → tool {diameter, feed, plunge_feed, spindle_rpm}: starting values for a carbide end mill, not a validated cutting model",
    ),
    CommandSpec::new("cam.setup_sheet", "Setup sheet", setup_sheet).icon("sheet").noundo().read_only().any_part().params(
        "title?; setup? {wcs, travel?}; stock? [x, y, z] (mm); frame? (as a cam operation answers it: how the part is turned); operations: [{name, tool: {diameter, feed, plunge_feed, spindle_rpm, corner?}, depth, length_mm, seconds}] → text",
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolIn {
    diameter: f64,
    feed: f64,
    plunge_feed: f64,
    spindle_rpm: f64,
    corner: Option<f64>,
}

impl ToolIn {
    fn tool(&self) -> Tool {
        Tool {
            diameter: self.diameter,
            feed: self.feed,
            plunge_feed: self.plunge_feed,
            spindle_rpm: self.spindle_rpm,
            corner: self.corner.unwrap_or(0.0),
        }
    }
}

/// The tool of a call: the four numbers, or the name of one in the tool library.
#[derive(Deserialize)]
#[serde(untagged)]
enum ToolRef {
    Name(String),
    Values(ToolIn),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CutIn {
    depth: f64,
    step_down: f64,
    safe_z: f64,
    stepover: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TravelIn {
    min: [f64; 3],
    max: [f64; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StockIn {
    min: Option<[f64; 2]>,
    max: Option<[f64; 2]>,
    size: Option<[f64; 2]>,
    thickness: f64,
}

impl StockIn {
    /// The block: between its corners, or of its size round the middle of `reach`.
    pub(super) fn block(&self, cmd: &str, reach: Option<[[f64; 2]; 2]>) -> Result<Stock> {
        let (min, max) = match (self.min, self.max, self.size) {
            (Some(min), Some(max), None) => (min, max),
            (None, None, Some(size)) => {
                let min = reach.map_or([0.0; 2], |[lo, hi]| [0, 1].map(|k| (lo[k] + hi[k] - size[k]) / 2.0));
                (min, [min[0] + size[0], min[1] + size[1]])
            }
            _ => return Err(bad(cmd, "a `stock` has its `min` and `max` corners, or its `size`")),
        };
        Ok(Stock { min, max, thickness: self.thickness })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetupIn {
    wcs: u8,
    travel: Option<TravelIn>,
}

impl SetupIn {
    pub(super) fn setup(&self) -> nodalia_cam::Setup {
        nodalia_cam::Setup { wcs: self.wcs, travel: self.travel.as_ref().map(|t| Travel { min: t.min, max: t.max }), turned: None }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct In {
    operation: String,
    tool: ToolRef,
    cut: CutIn,
    rect: Option<[f64; 4]>,
    outline: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    islands: Vec<Vec<[f64; 2]>>,
    side: Option<String>,
    points: Option<Vec<[f64; 2]>>,
    peck: Option<f64>,
    ramp: Option<f64>,
    open: Option<bool>,
    canned: Option<bool>,
    cycle: Option<String>,
    pitch: Option<f64>,
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
    width: Option<f64>,
    angle: Option<f64>,
    tip: Option<f64>,
    direction: Option<f64>,
    leave: Option<f64>,
    center: Option<[f64; 2]>,
    hole_diameter: Option<f64>,
    setup: Option<SetupIn>,
    stock: Option<StockIn>,
    cell: Option<f64>,
    dialect: Option<String>,
    name: Option<String>,
    path: Option<bool>,
    pub(super) number: Option<u32>,
}

/// Most points of a path returned to be drawn.
const MAX_DRAWN: usize = 100_000;

/// How fast the tool travels in the estimates, in mm a minute.
pub(super) const RAPID: f64 = 5000.0;

pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let operation = p.get("operation").and_then(Value::as_str).unwrap_or_default();
    answer(s, CMD, operation, p)
}

/// A call's parameters with its geometry taken from the design where the call says so.
pub(super) struct Placed {
    pub(super) params: Value,
    /// What the design said, when the geometry came from it.
    pub(super) read: Option<Read>,
    /// The body a parallel, a rough or a waterline mills.
    shape: Option<Shape>,
}

/// How an operation read from the design sits in the part.
pub(super) struct Read {
    pub(super) frame: Frame,
    /// The height that the program's z 0 stands for, from the part's origin along the way that is up.
    pub(super) z0: f64,
    /// What a block given by its size is centred on: the face's body or the sketch's profiles.
    pub(super) reach: [[f64; 2]; 2],
    /// What was read of the face or the body, when it was one, and what the answer calls it.
    pub(super) said: Option<(&'static str, Value)>,
}

/// The operations each parameter means something to.
const MEANT_FOR: &[(&str, &[&str])] = &[
    ("rect", &["facing", "parallel", "rough", "waterline"]),
    ("outline", &["contour", "pocket", "chamfer"]),
    ("islands", &["pocket"]),
    ("side", &["contour", "chamfer"]),
    ("ramp", &["contour", "pocket", "rough", "waterline"]),
    ("open", &["pocket"]),
    ("from", &["slot"]),
    ("to", &["slot"]),
    ("width", &["slot", "chamfer"]),
    ("angle", &["chamfer"]),
    ("tip", &["chamfer"]),
    ("center", &["bore"]),
    ("hole_diameter", &["bore", "drill"]),
    ("points", &["drill"]),
    ("peck", &["drill"]),
    ("canned", &["drill"]),
    ("cycle", &["drill"]),
    ("pitch", &["drill"]),
    ("body", &["parallel", "rough", "waterline"]),
    ("up", &["parallel", "rough", "waterline"]),
    ("direction", &["parallel"]),
    ("leave", &["parallel", "rough", "waterline"]),
];

/// Refuses a parameter that `operation` would pass over: an island a contour never looks at would be
/// cut through by a program that seems to have heard of it.
fn only_its_own(cmd: &str, operation: &str, p: &Value) -> Result<()> {
    if !MEANT_FOR.iter().any(|(_, of)| of.contains(&operation)) {
        return Ok(());
    }
    let said = |key: &str| match p.get(key) {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::Array(all)) => !all.is_empty(),
        Some(_) => true,
    };
    match MEANT_FOR.iter().find(|(key, of)| !of.contains(&operation) && said(key)) {
        Some((key, of)) => Err(bad(cmd, format!("`{key}` applies to a {}, not to a {operation}", of.join(" or a ")))),
        None => Ok(()),
    }
}

pub(super) fn place(s: &Session, cmd: &str, operation: &str, p: &Value) -> Result<Placed> {
    let named = |key: &str| p.get(key).is_some_and(|v| !v.is_null());
    only_its_own(cmd, operation, p)?;
    if matches!(operation, "parallel" | "rough" | "waterline") {
        let (shape, params) = super::cam_body::read(s, cmd, p)?;
        let read = Read { frame: shape.frame, z0: shape.top, reach: shape.reach, said: Some(("body", shape.describe())) };
        return Ok(Placed { params, read: Some(read), shape: Some(shape) });
    }
    if named("face") || named("face_body") {
        if named("sketch") {
            return Err(bad(cmd, "the geometry comes from a `sketch` or from a `face`, not both"));
        }
        if named("from_behind") {
            return Err(bad(cmd, "`from_behind` is for a `sketch`: a face is milled from the side it faces"));
        }
        let face = super::cam_face::read(s, cmd, p)?;
        let read = Read { frame: face.frame, z0: face.top, reach: face.reach, said: Some(("face", face.describe())) };
        return Ok(Placed { params: face.into_params(cmd, operation, p)?, read: Some(read), shape: None });
    }
    Ok(match super::cam_sketch::resolve(s, cmd, operation, p)? {
        Some(d) => Placed { params: d.params, read: Some(Read { frame: d.frame, z0: d.z0, reach: d.reach, said: None }), shape: None },
        None => Placed { params: p.clone(), read: None, shape: None },
    })
}

/// The operation's answer, with how the program sits in the part.
fn answer(s: &Session, cmd: &str, operation: &str, p: &Value) -> Result<Value> {
    let placed = place(s, cmd, operation, p)?;
    let mut out = toolpath(cmd, &placed)?;
    let (frame, z0) = placed.read.as_ref().map_or((UPRIGHT, 0.0), |r| (r.frame, r.z0));
    out["frame"] = frame.describe(z0);
    if let Some((what, said)) = placed.read.and_then(|r| r.said) {
        out[what] = said;
    }
    Ok(out)
}

/// An operation worked out: its tool, the shape that cuts and the path.
pub(super) struct Made {
    pub(super) i: In,
    pub(super) tool: Tool,
    pub(super) safe_z: f64,
    pub(super) cutter: Cutter,
    pub(super) path: Toolpath,
}

pub(super) fn make(cmd: &str, placed: &Placed) -> Result<Made> {
    let i: In = serde_json::from_value(placed.params.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let (tool, library_angle) = match &i.tool {
        ToolRef::Values(t) => (t.tool(), None),
        ToolRef::Name(name) => super::cam_tools::resolve(cmd, name)?,
    };
    if i.operation == "chamfer" && tool.corner > 0.0 {
        return Err(bad(cmd, "a chamfer takes a V cutter, which has no `corner`"));
    }
    let angle = i.angle.or(library_angle).unwrap_or(90.0);
    let cut = Cut { depth: i.cut.depth, step_down: i.cut.step_down, safe_z: i.cut.safe_z, stepover: i.cut.stepover };
    let need = |what: &str| bad(cmd, format!("`{}` needs {what}", i.operation));
    let side = |default: &str| match i.side.as_deref().unwrap_or(default) {
        "inside" => Ok(Side::Inside),
        "outside" => Ok(Side::Outside),
        "on" => Ok(Side::On),
        other => Err(bad(cmd, format!("`side` is \"inside\", \"outside\" or \"on\", not \"{other}\""))),
    };
    let open = i.open == Some(true);
    let cycle = i.cycle.as_deref().unwrap_or("drill");
    if i.operation == "drill" && !matches!(cycle, "drill" | "tap" | "bore") {
        return Err(bad(cmd, format!("`cycle` is \"drill\", \"tap\" or \"bore\", not \"{cycle}\"")));
    }
    if i.pitch.is_some() && cycle != "tap" {
        return Err(bad(cmd, "`pitch` applies to `cycle` \"tap\""));
    }
    if cycle != "drill" && i.peck.is_some() {
        return Err(bad(cmd, format!("a {cycle} cycle goes in once: `peck` applies to a drill")));
    }
    let entry = i.ramp.map_or(nodalia_cam::Entry::Plunge, nodalia_cam::Entry::Ramp);
    let path = match i.operation.as_str() {
        "facing" => nodalia_cam::facing(&tool, &cut, i.rect.ok_or_else(|| need("`rect`"))?),
        "contour" => nodalia_cam::contour_with(&tool, &cut, i.outline.as_deref().ok_or_else(|| need("`outline`"))?, side("outside")?, entry),
        "pocket" => {
            let outline = i.outline.as_deref().ok_or_else(|| need("`outline`"))?;
            let pocket = if open { nodalia_cam::open_pocket } else { nodalia_cam::pocket_with };
            pocket(&tool, &cut, outline, &i.islands, entry)
        }
        "slot" => nodalia_cam::slot(
            &tool,
            &cut,
            i.from.ok_or_else(|| need("`from`"))?,
            i.to.ok_or_else(|| need("`to`"))?,
            i.width.ok_or_else(|| need("`width`"))?,
        ),
        "chamfer" => nodalia_cam::chamfer(
            &tool,
            cut.safe_z,
            i.outline.as_deref().ok_or_else(|| need("`outline`"))?,
            side("outside")?,
            i.width.ok_or_else(|| need("`width`"))?,
            angle,
            i.tip.unwrap_or(0.0),
        ),
        "bore" => nodalia_cam::bore(&tool, &cut, i.center.ok_or_else(|| need("`center`"))?, i.hole_diameter.ok_or_else(|| need("`hole_diameter`"))?),
        "drill" => {
            let points = i.points.as_deref().ok_or_else(|| need("`points`"))?;
            let peck = i.peck.unwrap_or(cut.step_down);
            match cycle {
                "tap" => nodalia_cam::tap(&tool, &cut, points, i.pitch.ok_or_else(|| need("`pitch` for a tap"))?),
                "bore" => nodalia_cam::bore_cycles(&tool, &cut, points),
                _ if i.canned == Some(true) => nodalia_cam::drill_cycles(&tool, &cut, points, peck),
                _ => nodalia_cam::drill(&tool, &cut, points, peck),
            }
        }
        whole @ ("parallel" | "rough" | "waterline") => {
            if library_angle.is_some() {
                return Err(bad(cmd, format!("a V cutter can't follow a body: a {whole} takes a flat, a rounded or a ball end mill")));
            }
            let shape = placed.shape.as_ref().ok_or_else(|| need("a `body`"))?;
            let (leave, area) = (i.leave.unwrap_or(0.0), i.rect);
            let levels = nodalia_cam::Levels { leave, area, entry };
            match whole {
                "rough" => shape.milled(|part, wanted| nodalia_cam::rough(&tool, &cut, &levels, part, wanted)),
                "waterline" => shape.milled(|part, wanted| nodalia_cam::waterline(&tool, &cut, &levels, part, wanted)),
                _ => {
                    let how = nodalia_cam::Parallel { direction: i.direction.unwrap_or(0.0), leave, area };
                    shape.milled(|part, wanted| nodalia_cam::parallel(&tool, &cut, &how, part, wanted))
                }
            }
        }
        other => {
            return Err(bad(
                cmd,
                format!(
                    "`operation` is \"facing\", \"contour\", \"pocket\", \"slot\", \"chamfer\", \"bore\", \"drill\", \"parallel\", \"rough\" or \"waterline\", not \"{other}\""
                ),
            ));
        }
    }
    .map_err(|e| still_wanted(cmd).err().unwrap_or_else(|| bad(cmd, e.to_string())))?;
    // A V cutter from the library cuts a V whatever the operation, not the flat slot of an end mill.
    let cutter = if i.operation == "chamfer" || library_angle.is_some() {
        Cutter::V { diameter: tool.diameter, angle, tip: i.tip.unwrap_or(0.0) }
    } else if tool.corner > 0.0 {
        Cutter::Round { diameter: tool.diameter, corner: tool.corner }
    } else {
        Cutter::Flat { diameter: tool.diameter }
    };
    Ok(Made { i, tool, safe_z: cut.safe_z, cutter, path })
}

/// Gives up on a call whose watcher asked it to stop ([`torno_doc::progress`]): a window that works
/// its answer out beside it does when a number changes.
pub(super) fn still_wanted(cmd: &str) -> Result<()> {
    if torno_doc::progress::cancelled() { Err(crate::EngineError::Cancelled(cmd.to_string())) } else { Ok(()) }
}

pub(super) fn dialect_of(cmd: &str, name: Option<&str>) -> Result<Dialect> {
    match name.unwrap_or("iso") {
        "iso" => Ok(Dialect::Iso),
        "grbl" => Ok(Dialect::Grbl),
        other => Err(bad(cmd, format!("`dialect` is \"iso\" or \"grbl\", not \"{other}\""))),
    }
}

fn toolpath(cmd: &str, placed: &Placed) -> Result<Value> {
    let Made { i, tool, safe_z, cutter, path } = make(cmd, placed)?;
    still_wanted(cmd)?;
    let dialect = dialect_of(cmd, i.dialect.as_deref())?;
    let read = placed.read.as_ref();
    let mut setup = i.setup.as_ref().map(SetupIn::setup).unwrap_or_default();
    setup.turned = read.map(|r| r.frame.turned());
    let block = i.stock.as_ref().map(|st| st.block(cmd, read.map(|r| r.reach))).transpose()?;
    let parallel = i.operation == "parallel";
    let name = i.name.unwrap_or(i.operation);
    let gcode = match i.number {
        // A numbered tool is called by its number, with its own length offset.
        Some(number) => nodalia_cam::program(&name, &[Step { name: &name, tool: &tool, number, path: &path, safe_z }], dialect, &setup),
        None => nodalia_cam::post_with(&name, &tool, &path, safe_z, dialect, &setup),
    }
    .map_err(|e| bad(cmd, e.to_string()))?;
    let mut out = json!({
        "gcode": gcode,
        "moves": path.moves.len(),
        "cutting_length_mm": path.cutting_length(),
        "estimated_seconds": path.estimated_seconds(RAPID),
        "min_z": path.min_z(),
    });
    if parallel {
        out["scallop_mm"] = json!(nodalia_cam::scallop(&tool, tool.diameter * i.cut.stepover));
    }
    if i.path == Some(true) {
        let (runs, truncated) = path.runs(MAX_DRAWN, RAPID);
        out["path"] = runs.iter().map(|r| json!({"cutting": r.cutting, "points": r.points, "seconds": r.seconds})).collect();
        out["cutter"] = match cutter {
            Cutter::Flat { diameter } => json!({"diameter": diameter, "corner": 0.0}),
            Cutter::Round { diameter, corner } => json!({"diameter": diameter, "corner": corner}),
            Cutter::V { diameter, angle, tip } => json!({"diameter": diameter, "angle": angle, "tip": tip}),
        };
        out["path_truncated"] = json!(truncated);
    }
    if let Some(stock) = &block {
        out["simulation"] = simulate(stock, i.cell, &[(cutter, &path)]);
    }
    Ok(out)
}

/// Cuts the paths one after another in one block of stock; a stock that cannot be simulated is
/// reported in the answer, not as a failure of the toolpath itself. With several paths the answer
/// also says what each one did, in `operations`.
pub(super) fn simulate(stock: &Stock, cell: Option<f64>, cuts: &[(Cutter, &Toolpath)]) -> Value {
    let only = Held { place: UPRIGHT.placement(0.0), cuts: cuts.to_vec() };
    simulate_setups(stock, cell, &[only]).pop().map_or(Value::Null, |s| s.answer)
}

/// One way of holding the part, and what is cut in it.
pub(super) struct Held<'a> {
    pub(super) place: Placement,
    pub(super) cuts: Vec<(Cutter, &'a Toolpath)>,
}

/// What a setup's simulation says.
pub(super) struct Simulated {
    /// The lowest and the highest material there was before it.
    pub(super) extent: Option<(f64, f64)>,
    pub(super) answer: Value,
    /// The material after it.
    pub(super) left: Option<(Placement, Arc<Simulation>)>,
}

/// The same for a part held several ways, one after another: each setup cuts what the ones before it
/// left of the block, which is the first one's. One answer for each.
pub(super) fn simulate_setups(stock: &Stock, cell: Option<f64>, setups: &[Held]) -> Vec<Simulated> {
    let long = (stock.max[0] - stock.min[0]).max(stock.max[1] - stock.min[1]);
    let wanted = || !torno_doc::progress::cancelled();
    let one = |earlier: &[(Placement, Arc<Simulation>)], held: &Held, cell: f64| -> std::result::Result<_, CamError> {
        let mut sim = if earlier.is_empty() { Simulation::new(stock, cell)? } else { Simulation::after(earlier, &held.place, cell, &wanted)? };
        let extent = Some(sim.extent());
        let reports = held.cuts.iter().map(|(cutter, path)| sim.run_while(cutter, path, &wanted)).collect::<std::result::Result<Vec<_>, _>>()?;
        let answer = said(sim.cell_size(), &reports);
        Ok(Simulated { extent, answer, left: Some((held.place, Arc::new(sim))) })
    };
    let run = |cell: f64| {
        let (mut earlier, mut done) = (Vec::with_capacity(setups.len()), Vec::with_capacity(setups.len()));
        for held in setups {
            match one(&earlier, held, cell) {
                Ok(simulated) => {
                    earlier.extend(simulated.left.clone());
                    done.push(simulated);
                }
                Err(e) => return (done, Some(e)),
            }
        }
        (done, None)
    };
    let (mut done, failed) = match cell {
        Some(cell) => run(cell),
        None => {
            // A job too big for the usual cell is simulated on coarser ones; the answer says which.
            let mut cell = if long.is_finite() { (long / 300.0).clamp(0.05, 1.0) } else { 1.0 };
            loop {
                match run(cell) {
                    (_, Some(CamError::TooLarge(_))) if cell < 25.0 => cell *= 2.0,
                    done => break done,
                }
            }
        }
    };
    if let Some(e) = failed {
        // Nor can the setups after the one that failed be, without what it left.
        let error = e.to_string();
        done.resize_with(setups.len(), || Simulated { extent: None, answer: json!({"error": error}), left: None });
    }
    done
}

fn said(cell: f64, reports: &[Report]) -> Value {
    let mut out = json!({
        "removed_mm3": reports.iter().map(|r| r.removed_mm3).sum::<f64>(),
        "rapid_in_material": reports.iter().map(|r| r.rapid_in_material).sum::<u64>(),
        "first_rapid_in_material": reports.iter().find_map(|r| r.first_rapid_in_material),
        "below_stock": reports.iter().any(|r| r.below_stock),
        "cell_mm": cell,
    });
    if reports.len() > 1 {
        out["operations"] = reports
            .iter()
            .map(|r| json!({"removed_mm3": r.removed_mm3, "rapid_in_material": r.rapid_in_material, "below_stock": r.below_stock}))
            .collect();
    }
    out
}

/// `cam.setup`: the work offset and machine travel, checked and returned as they will be used.
fn setup(_s: &mut Session, p: &Value) -> Result<Value> {
    let i: SetupIn = serde_json::from_value(p.clone()).map_err(|e| bad("cam.setup", e.to_string()))?;
    let s = i.setup();
    // A program with no moves is the cheapest way to run the engine's own setup check.
    let probe = nodalia_cam::Toolpath::default();
    let tool = Tool { diameter: 1.0, feed: 1.0, plunge_feed: 1.0, spindle_rpm: 1.0, corner: 0.0 };
    nodalia_cam::post_with("setup", &tool, &probe, 1.0, Dialect::Iso, &s).map_err(|e| bad("cam.setup", e.to_string()))?;
    Ok(json!({"wcs": s.wcs, "travel": s.travel.map(|t| json!({"min": t.min, "max": t.max}))}))
}

fn feeds_speeds(_s: &mut Session, p: &Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct In {
        material: String,
        diameter: f64,
        flutes: Option<u32>,
        max_rpm: Option<f64>,
    }
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad("cam.feeds_speeds", e.to_string()))?;
    let material = match i.material.as_str() {
        "aluminium" | "aluminum" => Material::Aluminium,
        "brass" => Material::Brass,
        "mild_steel" => Material::MildSteel,
        "stainless_steel" => Material::StainlessSteel,
        "plastic" => Material::Plastic,
        "hardwood" => Material::Hardwood,
        other => {
            return Err(bad(
                "cam.feeds_speeds",
                format!("`material` is \"aluminium\", \"brass\", \"mild_steel\", \"stainless_steel\", \"plastic\" or \"hardwood\", not \"{other}\""),
            ));
        }
    };
    let t = nodalia_cam::feeds_speeds(material, i.diameter, i.flutes.unwrap_or(2), i.max_rpm.unwrap_or(24_000.0))
        .map_err(|e| bad("cam.feeds_speeds", e.to_string()))?;
    Ok(json!({"tool": {"diameter": t.diameter, "feed": t.feed, "plunge_feed": t.plunge_feed, "spindle_rpm": t.spindle_rpm}}))
}

fn setup_sheet(_s: &mut Session, p: &Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Line {
        name: String,
        tool: ToolIn,
        depth: f64,
        length_mm: f64,
        seconds: f64,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct In {
        title: Option<String>,
        setup: Option<SetupIn>,
        stock: Option<[f64; 3]>,
        frame: Option<FrameIn>,
        operations: Vec<Line>,
    }
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad("cam.setup_sheet", e.to_string()))?;
    if i.operations.len() > 500 {
        return Err(bad("cam.setup_sheet", "at most 500 operations"));
    }
    let mut setup = i.setup.as_ref().map(SetupIn::setup).unwrap_or_default();
    setup.turned = i.frame.as_ref().map(FrameIn::turned);
    let lines: Vec<SheetLine> = i
        .operations
        .iter()
        .map(|l| SheetLine { name: l.name.clone(), number: None, tool: l.tool.tool(), depth: l.depth, length_mm: l.length_mm, seconds: l.seconds })
        .collect();
    let text = nodalia_cam::setup_sheet(i.title.as_deref().unwrap_or("Job"), &setup, i.stock.map(nodalia_cam::Block::Whole), &lines);
    Ok(json!({"text": text}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(p: Value) -> Result<Value> {
        let mut s = Session::new(torno_doc::Document::new("Untitled"));
        run(&mut s, &p)
    }

    fn base(op: &str) -> Value {
        json!({"operation": op, "tool": {"diameter": 6, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"depth": 4, "step_down": 2, "safe_z": 5, "stepover": 0.4}})
    }

    #[test]
    fn a_ramp_replaces_the_plunge_for_a_pocket_or_contour_and_is_refused_elsewhere() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let plunged = call(p.clone()).unwrap();
        p["ramp"] = json!(3);
        let ramped = call(p.clone()).unwrap();
        assert_ne!(plunged["gcode"], ramped["gcode"]);
        assert_eq!(plunged["min_z"], ramped["min_z"]);
        assert!(ramped["cutting_length_mm"].as_f64().unwrap() > plunged["cutting_length_mm"].as_f64().unwrap());
        let mut c = base("contour");
        c["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        c["ramp"] = json!(5);
        assert!(call(c).is_ok());
        for bad_angle in [json!(0), json!(60), json!(-1)] {
            p["ramp"] = bad_angle;
            assert!(call(p.clone()).unwrap_err().to_string().contains("ramp angle"));
        }
        let mut d = base("drill");
        d["points"] = json!([[1, 1]]);
        d["ramp"] = json!(3);
        assert!(call(d).unwrap_err().to_string().contains("ramp"));
    }

    #[test]
    fn a_pocket_comes_back_as_gcode_with_its_numbers() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let r = call(p).unwrap();
        assert!(r["gcode"].as_str().unwrap().contains("M30"));
        assert_eq!(r["min_z"], json!(-4.0));
        assert!(r["cutting_length_mm"].as_f64().unwrap() > 200.0);
    }

    #[test]
    fn it_is_registered_read_only_and_never_changes_the_design() {
        let spec = COMMANDS.first().unwrap();
        assert_eq!(spec.id, "cam.toolpath");
        assert!(!spec.undoable);
    }

    #[test]
    fn a_stock_adds_the_simulated_removal_to_the_answer() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        assert!(call(p.clone()).unwrap().get("simulation").is_none(), "no stock, no simulation");
        p["stock"] = json!({"min": [-10, -10], "max": [60, 50], "thickness": 10});
        let sim = call(p.clone()).unwrap()["simulation"].clone();
        let removed = sim["removed_mm3"].as_f64().unwrap();
        // A 40 x 30 pocket 4 deep, less the corner fillets the round tool leaves.
        assert!(removed > 0.93 * 4800.0 && removed < 1.01 * 4800.0, "{sim}");
        assert_eq!(sim["rapid_in_material"], json!(0));
        assert_eq!(sim["below_stock"], json!(false));
        // A stock thinner than the cut is reported, and a stock that cannot be simulated is
        // an error in the simulation, not in the toolpath.
        p["stock"] = json!({"min": [-10, -10], "max": [60, 50], "thickness": 2});
        assert_eq!(call(p.clone()).unwrap()["simulation"]["below_stock"], json!(true));
        p["stock"] = json!({"min": [0, 0], "max": [1e9, 1e9], "thickness": 2});
        p["cell"] = json!(0.01);
        let r = call(p.clone()).unwrap();
        assert!(r["simulation"]["error"].is_string() && r["gcode"].is_string(), "{r}");
        p["stock"] = json!({"min": [0, 0], "max": [10, 10]});
        assert!(call(p).is_err(), "a stock without a thickness is a bad call");
    }

    #[test]
    fn an_answer_nobody_waits_for_is_given_up_before_it_is_simulated() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [60, 0], [60, 40], [0, 40]]);
        let made = make(CMD, &Placed { params: p.clone(), read: None, shape: None }).unwrap();
        let stock = Stock { min: [0.0, 0.0], max: [60.0, 40.0], thickness: 10.0 };
        let progress = std::sync::Arc::new(torno_doc::progress::Progress::default());
        progress.cancel();
        let (simulated, answered) = torno_doc::progress::watch(progress, || (simulate(&stock, None, &[(made.cutter, &made.path)]), call(p.clone())));
        assert_eq!(simulated, json!({"error": "Stopped."}));
        assert!(matches!(answered, Err(crate::EngineError::Cancelled(_))), "{answered:?}");
        assert!(call(p).is_ok(), "the next one is answered");
    }

    #[test]
    fn a_job_too_big_for_the_usual_cell_is_simulated_on_a_coarser_one() {
        let mut p = base("facing");
        p["rect"] = json!([0, 0, 3000, 3000]);
        p["tool"]["diameter"] = json!(80);
        p["stock"] = json!({"min": [0, 0], "max": [3000, 3000], "thickness": 10});
        let sim = call(p.clone()).unwrap()["simulation"].clone();
        assert!(sim["cell_mm"].as_f64().unwrap_or(0.0) > 1.0, "{sim}");
        assert!((sim["removed_mm3"].as_f64().unwrap() / 36e6 - 1.0).abs() < 0.01, "{sim}");
        // A cell the call names is used or refused, never swapped for another.
        p["cell"] = json!(0.5);
        assert!(call(p).unwrap()["simulation"]["error"].is_string());
    }

    #[test]
    fn a_canned_drill_is_one_cycle_per_hole_and_measures_like_the_plain_one() {
        let mut p = base("drill");
        p["points"] = json!([[10, 10], [30, 10], [30, 20]]);
        p["stock"] = json!({"min": [0, 0], "max": [50, 40], "thickness": 10});
        let plain = call(p.clone()).unwrap();
        p["canned"] = json!(true);
        let canned = call(p.clone()).unwrap();
        assert!(canned["gcode"].as_str().unwrap().contains("G83") && canned["gcode"].as_str().unwrap().contains("G80"));
        assert!(!plain["gcode"].as_str().unwrap().contains("G83"));
        assert_eq!(canned["moves"], json!(3), "one cycle per hole");
        for k in ["min_z", "cutting_length_mm", "estimated_seconds"] {
            assert_eq!(canned[k], plain[k], "{k}");
        }
        assert_eq!(canned["simulation"]["removed_mm3"], plain["simulation"]["removed_mm3"]);
        p["dialect"] = json!("grbl");
        assert!(!call(p).unwrap()["gcode"].as_str().unwrap().contains("G8"), "GRBL has no canned cycles");
    }

    #[test]
    fn a_tap_or_a_bore_is_one_cycle_per_hole_and_grbl_refuses_the_tap() {
        let mut p = base("drill");
        p["points"] = json!([[10, 10], [30, 10]]);
        p["tool"]["spindle_rpm"] = json!(400);
        p["cut"]["depth"] = json!(8);
        p["cycle"] = json!("tap");
        assert!(call(p.clone()).unwrap_err().to_string().contains("pitch"), "a tap needs its pitch");
        p["pitch"] = json!(1.0);
        p["stock"] = json!({"min": [0, 0], "max": [50, 40], "thickness": 10});
        let tap = call(p.clone()).unwrap();
        let g = tap["gcode"].as_str().unwrap();
        assert!(g.contains("G84") && g.contains("F400") && g.contains("G80"), "{g}");
        assert_eq!(tap["moves"], json!(2));
        assert!(tap["simulation"]["removed_mm3"].as_f64().unwrap() > 100.0, "{tap}");
        p["peck"] = json!(2.0);
        assert!(call(p.clone()).unwrap_err().to_string().contains("peck"));
        p.as_object_mut().unwrap().remove("peck");
        p["dialect"] = json!("grbl");
        assert!(call(p.clone()).unwrap_err().to_string().contains("GRBL cannot tap"));
        p["pitch"] = json!(7.0);
        p["dialect"] = json!("iso");
        assert!(call(p.clone()).is_err(), "a pitch as coarse as the tap is wide");
        let mut b = base("drill");
        b["points"] = json!([[10, 10]]);
        b["cycle"] = json!("bore");
        let g = call(b.clone()).unwrap()["gcode"].as_str().unwrap().to_string();
        assert!(g.contains("G85") && g.contains("G80"), "{g}");
        b["pitch"] = json!(1.0);
        assert!(call(b.clone()).unwrap_err().to_string().contains("pitch"), "only a tap has a pitch");
        b.as_object_mut().unwrap().remove("pitch");
        b["cycle"] = json!("ream");
        assert!(call(b).unwrap_err().to_string().contains("cycle"));
        let mut c = base("contour");
        c["outline"] = json!([[0, 0], [10, 0], [10, 10]]);
        c["cycle"] = json!("tap");
        assert!(call(c).unwrap_err().to_string().contains("drill"));
    }

    #[test]
    fn a_parameter_an_operation_would_pass_over_is_refused() {
        let square = json!([[0, 0], [60, 0], [60, 40], [0, 40]]);
        for (operation, key, value, of) in [
            ("contour", "islands", json!([[[20, 10], [30, 10], [30, 20]]]), "pocket"),
            ("pocket", "side", json!("outside"), "contour"),
            ("pocket", "rect", json!([0, 0, 10, 10]), "facing"),
            ("contour", "peck", json!(1), "drill"),
            ("contour", "width", json!(3), "slot"),
            ("pocket", "center", json!([5, 5]), "bore"),
            ("chamfer", "leave", json!(1), "parallel"),
            ("chamfer", "ramp", json!(3), "rough"),
        ] {
            let mut p = base(operation);
            p["outline"] = square.clone();
            if operation == "chamfer" {
                p["width"] = json!(1);
            }
            assert!(call(p.clone()).is_ok(), "{operation}");
            // Said to be nothing, it asks for nothing.
            for none in [Value::Null, json!(false), json!([])] {
                assert!(only_its_own(CMD, operation, &json!({ key: none })).is_ok());
            }
            p[key] = value;
            let why = call(p).unwrap_err().to_string();
            assert!(why.contains(&format!("`{key}`")) && why.contains(of) && why.contains(operation), "{why}");
        }
    }

    #[test]
    fn bad_calls_are_errors_naming_the_fix() {
        assert!(call(base("pocket")).unwrap_err().to_string().contains("outline"));
        assert!(call(base("engrave")).is_err());
        let mut p = base("contour");
        p["outline"] = json!([[0, 0], [10, 0], [10, 10]]);
        p["side"] = json!("left");
        assert!(call(p).unwrap_err().to_string().contains("side"));
        let mut p = base("drill");
        p["points"] = json!([[1, 1]]);
        p["tool"]["diameter"] = json!(0);
        assert!(call(p).is_err());
        assert!(call(json!({"operation": "facing", "bogus": 1})).is_err());
    }

    fn run_cmd(id: &str, mut p: Value) -> Result<Value> {
        // Fixed-operation commands name their own operation; `base` fills one in for `cam.toolpath`.
        if p["operation"] == json!("x")
            && let Some(o) = p.as_object_mut()
        {
            o.remove("operation");
        }
        let mut s = Session::new(torno_doc::Document::new("Untitled"));
        (super::COMMANDS.iter().find(|c| c.id == id).unwrap().run)(&mut s, &p)
    }

    #[test]
    fn every_operation_has_its_own_command_and_the_numbers_come_back() {
        let mut p = base("x");
        p["from"] = json!([0, 0]);
        p["to"] = json!([40, 10]);
        p["width"] = json!(10);
        let slot = run_cmd("cam.slot", p).unwrap();
        assert!(slot["gcode"].as_str().unwrap().contains("G0"));
        assert_eq!(slot["min_z"], json!(-4.0));

        let mut p = base("x");
        p["center"] = json!([20, 10]);
        p["hole_diameter"] = json!(10);
        let bore = run_cmd("cam.bore", p).unwrap();
        let g = bore["gcode"].as_str().unwrap();
        assert!(g.contains("G3 ") && g.contains(" I-2 J0"), "{g}");

        let mut p = base("x");
        p["tool"]["diameter"] = json!(12);
        p["outline"] = json!([[0, 0], [30, 0], [30, 20], [0, 20]]);
        p["width"] = json!(1);
        p["tip"] = json!(0.2);
        let chamfer = run_cmd("cam.chamfer", p).unwrap();
        assert!((chamfer["min_z"].as_f64().unwrap() + 1.0).abs() < 1e-9, "{chamfer}");
    }

    #[test]
    fn a_command_that_fixes_its_operation_refuses_another() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let e = run_cmd("cam.slot", p).unwrap_err();
        assert!(e.to_string().contains("slot"), "{e}");
        let mut p = base("x");
        p["points"] = json!([[1, 1]]);
        assert!(run_cmd("cam.drill", p.clone()).is_ok());
        p["operation"] = json!("drill");
        assert!(run_cmd("cam.drill", p).is_ok(), "naming the same operation is allowed");
    }

    #[test]
    fn the_setup_is_checked_and_a_program_outside_the_machine_is_refused() {
        let ok = run_cmd("cam.setup", json!({"wcs": 55, "travel": {"min": [0, 0, -50], "max": [300, 200, 50]}})).unwrap();
        assert_eq!(ok["wcs"], json!(55));
        assert!(run_cmd("cam.setup", json!({"wcs": 60})).is_err());
        assert!(run_cmd("cam.setup", json!({"wcs": 54, "travel": {"min": [5, 0, 0], "max": [1, 1, 1]}})).is_err());
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        p["setup"] = json!({"wcs": 54, "travel": {"min": [0, 0, -10], "max": [20, 100, 10]}});
        let e = call(p.clone()).unwrap_err();
        assert!(e.to_string().contains("machine"), "{e}");
        p["setup"] = json!({"wcs": 56});
        assert!(call(p).unwrap()["gcode"].as_str().unwrap().contains("\nG56\n"));
    }

    #[test]
    fn a_numbered_tool_is_called_by_its_number_with_its_length_offset() {
        let mut p = base("pocket");
        p["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let plain = call(p.clone()).unwrap()["gcode"].as_str().unwrap().to_string();
        assert!(plain.contains("T1 M6") && !plain.contains("G43"), "{plain}");
        p["number"] = json!(5);
        let numbered = call(p.clone()).unwrap()["gcode"].as_str().unwrap().to_string();
        assert!(numbered.contains("T5 M6") && numbered.contains("G43 H5 Z5"), "{numbered}");
        p["number"] = json!(1000);
        assert!(call(p).unwrap_err().to_string().contains("from 1 to 999"));
    }

    #[test]
    fn feeds_speeds_and_the_setup_sheet_answer_in_numbers_and_text() {
        let r = run_cmd("cam.feeds_speeds", json!({"material": "aluminium", "diameter": 6})).unwrap();
        assert!(r["tool"]["spindle_rpm"].as_f64().unwrap() > 10_000.0);
        assert!(run_cmd("cam.feeds_speeds", json!({"material": "cheese", "diameter": 6})).is_err());
        assert!(run_cmd("cam.feeds_speeds", json!({"material": "brass", "diameter": 0})).is_err());
        let sheet = run_cmd(
            "cam.setup_sheet",
            json!({"title": "Bracket", "stock": [80, 60, 12], "operations": [{"name": "Pocket", "tool": {"diameter": 6, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000}, "depth": 4, "length_mm": 321, "seconds": 75}]}),
        )
        .unwrap();
        let text = sheet["text"].as_str().unwrap();
        assert!(text.contains("Bracket") && text.contains("80 x 60 x 12") && text.contains("1 min 15 s"), "{text}");
        assert!(run_cmd("cam.setup_sheet", json!({"operations": 3})).is_err());
    }

    /// A plate sketch with a round hole in it, on the plane `plane`, in a session of its own.
    fn plate(plane: &str) -> Session {
        let mut s = Session::default();
        let run = |s: &mut Session, id: &str, p: Value| s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        run(&mut s, "sketch.create", json!({"plane": plane, "name": "Plate"}));
        run(&mut s, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 30], [0, 30]], "closed": true}));
        run(&mut s, "sketch.circle.center", json!({"center": [20, 15], "radius": 5}));
        run(&mut s, "sketch.finish", json!({}));
        s
    }

    fn exec(s: &mut Session, id: &str, p: Value) -> Result<Value> {
        s.execute(id, &p)
    }

    #[test]
    fn a_pocket_takes_its_outline_and_its_island_from_a_sketch() {
        let mut s = plate("XY");
        let mut typed = base("pocket");
        typed["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let circle: Vec<[f64; 2]> = (0..64)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 64.0;
                [20.0 + 5.0 * a.cos(), 15.0 + 5.0 * a.sin()]
            })
            .collect();
        typed["islands"] = json!([circle]);
        let by_hand = exec(&mut s, "cam.pocket", typed).unwrap();
        let mut p = base("pocket");
        p["sketch"] = json!("Plate");
        let drawn = exec(&mut s, "cam.pocket", p).unwrap();
        let (a, b) = (by_hand["cutting_length_mm"].as_f64().unwrap(), drawn["cutting_length_mm"].as_f64().unwrap());
        assert!(b > 150.0 && (a - b).abs() / a < 0.1, "typed {a} mm against sketched {b} mm");
        assert_eq!(drawn["min_z"], json!(-4.0));
        // The hole is an island: the same pocket without it cuts through the middle and is longer.
        let mut plain = base("pocket");
        plain["outline"] = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
        let without = exec(&mut s, "cam.pocket", plain).unwrap();
        assert_ne!(without["cutting_length_mm"], drawn["cutting_length_mm"]);
    }

    #[test]
    fn a_drill_and_a_bore_take_the_centre_of_a_profile_from_a_sketch() {
        let mut s = plate("XY");
        let mut typed = base("drill");
        typed["points"] = json!([[20, 15]]);
        let by_hand = exec(&mut s, "cam.drill", typed).unwrap();
        // Both profiles of the plate are centred on (20, 15): the outline and the round hole.
        for pick in [json!(0), json!(1)] {
            let mut p = base("drill");
            p["sketch"] = json!("Plate");
            p["profile"] = pick.clone();
            assert_eq!(exec(&mut s, "cam.drill", p).unwrap()["gcode"], by_hand["gcode"], "profile {pick}");
        }
        let mut all = base("drill");
        all["sketch"] = json!("Plate");
        assert!(
            exec(&mut s, "cam.drill", all).unwrap()["moves"].as_u64() > by_hand["moves"].as_u64(),
            "no `profile` drills every profile: two holes take more moves than one"
        );
        let mut typed = base("bore");
        typed["center"] = json!([20, 15]);
        typed["hole_diameter"] = json!(10);
        let by_hand = exec(&mut s, "cam.bore", typed).unwrap();
        let mut p = base("bore");
        p["sketch"] = json!("Plate");
        p["profile"] = json!(1);
        p["hole_diameter"] = json!(10);
        assert_eq!(exec(&mut s, "cam.bore", p).unwrap()["gcode"], by_hand["gcode"]);
    }

    #[test]
    fn a_sketch_that_is_misused_is_refused_with_the_reason() {
        let mut s = plate("XY");
        let mut p = base("contour");
        p["sketch"] = json!("Nothing");
        assert!(exec(&mut s, "cam.contour", p.clone()).unwrap_err().to_string().contains("no sketch"));
        p["sketch"] = json!("Plate");
        p["outline"] = json!([[0, 0], [1, 0], [1, 1]]);
        assert!(exec(&mut s, "cam.contour", p.clone()).unwrap_err().to_string().contains("outline"));
        p.as_object_mut().unwrap().remove("outline");
        for bad_profile in [json!(7), json!(-1), json!(1.5), json!("a"), json!([0])] {
            p["profile"] = bad_profile;
            assert!(exec(&mut s, "cam.contour", p.clone()).is_err());
        }
        let mut orphan = base("contour");
        orphan["profile"] = json!(0);
        assert!(exec(&mut s, "cam.contour", orphan).unwrap_err().to_string().contains("sketch"));
        let mut slot = base("slot");
        slot["sketch"] = json!("Plate");
        assert!(exec(&mut s, "cam.slot", slot).unwrap_err().to_string().contains("slot"));
    }

    #[test]
    fn facing_covers_the_bounds_of_the_sketched_profile() {
        let mut s = plate("XY");
        let mut typed = base("facing");
        typed["rect"] = json!([0, 0, 40, 30]);
        let by_hand = exec(&mut s, "cam.facing", typed).unwrap();
        let mut p = base("facing");
        p["sketch"] = json!("Plate");
        assert_eq!(exec(&mut s, "cam.facing", p).unwrap()["gcode"], by_hand["gcode"]);
    }
}
