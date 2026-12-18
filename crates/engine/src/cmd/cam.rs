//! `cam.*`: the toolpath and G-code of one 2.5D milling operation (facing, contour, pocket, slot,
//! chamfer, bore or drill) from outlines, a tool and cut settings given in the call
//! (`nodalia-cam`). `cam.toolpath` takes any of them by name; `cam.facing` … `cam.drill` are the
//! same call with the operation fixed, one per button of the Manufacture workspace. `cam.setup`
//! checks a work offset and machine travel, `cam.feeds_speeds` suggests a tool's speeds and
//! `cam.setup_sheet` writes the sheet an operator reads. They read no part of the design yet:
//! taking outlines from sketches and faces is the Manufacture workspace's next step. Nothing is
//! changed, so none of them has an undo step.

use nodalia_cam::{CamError, Cut, Dialect, Material, SheetLine, Side, Tool, Travel};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::bad;
use crate::{Result, Session};

const CMD: &str = "cam.toolpath";

macro_rules! operation_doc {
    () => {
        "tool: {diameter, feed, plunge_feed, spindle_rpm} (mm, mm/min, rev/min; for a chamfer the V cutter's widest diameter) or the name of a tool saved with `cam.tool_save` (a V cutter then brings its angle); \
     cut: {depth, step_down, safe_z, stepover (0 to 0.5 of the diameter)} (mm; the stock top is z 0; a chamfer uses only safe_z); \
     facing: rect [min_x, min_y, max_x, max_y]; contour/pocket: outline [[x, y], …] (flattened, mm), contour also side \"inside\" | \"outside\" | \"on\" (default outside), pocket also islands [[[x, y], …], …]; \
     slot: from [x, y], to [x, y], width (at least the tool's); chamfer: outline, side \"inside\" | \"outside\", width (across the top face), angle? (the cutter's included angle, default 90), tip? (its flat tip, default 0); \
     bore: center [x, y], hole_diameter (over the tool's, at most twice it; the step down is the depth of one turn); drill: points [[x, y], …], peck? (mm, default the step down), canned? (true writes one G81/G83 cycle per hole in the iso dialect; GRBL writes the moves out); \
     setup? {wcs: 54 to 59, travel?: {min: [x, y, z], max: [x, y, z]}}; \
     stock? {min: [x, y], max: [x, y], thickness} (the block's top is z 0) and cell? (mm; default about 1/300 of its longer side): also simulates the cut → simulation {removed_mm3, rapid_in_material, first_rapid_in_material, below_stock, cell_mm} or {error}; dialect? \"iso\" (default) | \"grbl\"; name? (a comment line) \
     → gcode, moves, cutting_length_mm, estimated_seconds (travel at 5000 mm/min), min_z"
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

fn facing(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.facing", "facing", p)
}
fn contour(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.contour", "contour", p)
}
fn pocket(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.pocket", "pocket", p)
}
fn slot(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.slot", "slot", p)
}
fn chamfer(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.chamfer", "chamfer", p)
}
fn bore(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.bore", "bore", p)
}
fn drill(_s: &mut Session, p: &Value) -> Result<Value> {
    run_as("cam.drill", "drill", p)
}

/// The same call as `cam.toolpath` with `operation` set (a call that names another one is refused).
fn run_as(cmd: &str, operation: &str, p: &Value) -> Result<Value> {
    let mut q = p.clone();
    let Some(obj) = q.as_object_mut() else { return Err(bad(cmd, "the parameters must be an object")) };
    match obj.get("operation").and_then(Value::as_str) {
        Some(o) if o != operation => return Err(bad(cmd, format!("this command is the {operation} operation, not {o}"))),
        _ => {
            obj.insert("operation".into(), json!(operation));
        }
    }
    toolpath(cmd, &q)
}

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(CMD, "Toolpath", run).noundo().read_only().any_part().params(
        concat!("operation: \"facing\" | \"contour\" | \"pocket\" | \"slot\" | \"chamfer\" | \"bore\" | \"drill\"; ", operation_doc!()),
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
    op!("cam.bore", "Bore", bore, "bore", "DRILLING", "circle"),
    CommandSpec::new("cam.feeds_speeds", "Feeds and speeds", feeds_speeds).icon("graph").noundo().read_only().any_part().params(
        "material: \"aluminium\" | \"brass\" | \"mild_steel\" | \"stainless_steel\" | \"plastic\" | \"hardwood\"; diameter (mm); flutes? (default 2); max_rpm? (default 24000) \
         → tool {diameter, feed, plunge_feed, spindle_rpm}: starting values for a carbide end mill, not a validated cutting model",
    ),
    CommandSpec::new("cam.setup_sheet", "Setup sheet", setup_sheet).icon("sheet").noundo().read_only().any_part().params(
        "title?; setup? {wcs, travel?}; stock? [x, y, z] (mm); operations: [{name, tool: {diameter, feed, plunge_feed, spindle_rpm}, depth, length_mm, seconds}] → text",
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolIn {
    diameter: f64,
    feed: f64,
    plunge_feed: f64,
    spindle_rpm: f64,
}

impl ToolIn {
    fn tool(&self) -> Tool {
        Tool { diameter: self.diameter, feed: self.feed, plunge_feed: self.plunge_feed, spindle_rpm: self.spindle_rpm }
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
struct StockIn {
    min: [f64; 2],
    max: [f64; 2],
    thickness: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupIn {
    wcs: u8,
    travel: Option<TravelIn>,
}

impl SetupIn {
    fn setup(&self) -> nodalia_cam::Setup {
        nodalia_cam::Setup { wcs: self.wcs, travel: self.travel.as_ref().map(|t| Travel { min: t.min, max: t.max }) }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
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
    canned: Option<bool>,
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
    width: Option<f64>,
    angle: Option<f64>,
    tip: Option<f64>,
    center: Option<[f64; 2]>,
    hole_diameter: Option<f64>,
    setup: Option<SetupIn>,
    stock: Option<StockIn>,
    cell: Option<f64>,
    dialect: Option<String>,
    name: Option<String>,
}

pub(super) fn run(_s: &mut Session, p: &Value) -> Result<Value> {
    toolpath(CMD, p)
}

fn toolpath(cmd: &str, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let (tool, library_angle) = match &i.tool {
        ToolRef::Values(t) => (t.tool(), None),
        ToolRef::Name(name) => super::cam_tools::resolve(cmd, name)?,
    };
    let angle = i.angle.or(library_angle).unwrap_or(90.0);
    let cut = Cut { depth: i.cut.depth, step_down: i.cut.step_down, safe_z: i.cut.safe_z, stepover: i.cut.stepover };
    let need = |what: &str| bad(cmd, format!("`{}` needs {what}", i.operation));
    let fail = |e: CamError| bad(cmd, e.to_string());
    let side = |default: &str| match i.side.as_deref().unwrap_or(default) {
        "inside" => Ok(Side::Inside),
        "outside" => Ok(Side::Outside),
        "on" => Ok(Side::On),
        other => Err(bad(cmd, format!("`side` is \"inside\", \"outside\" or \"on\", not \"{other}\""))),
    };
    let path = match i.operation.as_str() {
        "facing" => nodalia_cam::facing(&tool, &cut, i.rect.ok_or_else(|| need("`rect`"))?),
        "contour" => nodalia_cam::contour(&tool, &cut, i.outline.as_deref().ok_or_else(|| need("`outline`"))?, side("outside")?),
        "pocket" => nodalia_cam::pocket(&tool, &cut, i.outline.as_deref().ok_or_else(|| need("`outline`"))?, &i.islands),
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
            if i.canned == Some(true) { nodalia_cam::drill_cycles(&tool, &cut, points, peck) } else { nodalia_cam::drill(&tool, &cut, points, peck) }
        }
        other => {
            return Err(bad(
                cmd,
                format!("`operation` is \"facing\", \"contour\", \"pocket\", \"slot\", \"chamfer\", \"bore\" or \"drill\", not \"{other}\""),
            ));
        }
    }
    .map_err(fail)?;
    let dialect = match i.dialect.as_deref().unwrap_or("iso") {
        "iso" => Dialect::Iso,
        "grbl" => Dialect::Grbl,
        other => return Err(bad(cmd, format!("`dialect` is \"iso\" or \"grbl\", not \"{other}\""))),
    };
    let setup = i.setup.as_ref().map(SetupIn::setup).unwrap_or_default();
    let name = i.name.unwrap_or_else(|| i.operation.clone());
    let gcode = nodalia_cam::post_with(&name, &tool, &path, cut.safe_z, dialect, &setup).map_err(fail)?;
    let mut out = json!({
        "gcode": gcode,
        "moves": path.moves.len(),
        "cutting_length_mm": path.cutting_length(),
        "estimated_seconds": path.estimated_seconds(5000.0),
        "min_z": path.min_z(),
    });
    if let Some(st) = &i.stock {
        let cutter = if i.operation == "chamfer" {
            nodalia_cam::Cutter::V { diameter: tool.diameter, angle, tip: i.tip.unwrap_or(0.0) }
        } else {
            nodalia_cam::Cutter::Flat { diameter: tool.diameter }
        };
        out["simulation"] = simulate(st, i.cell, &cutter, &path);
    }
    Ok(out)
}

/// Cuts the path in a block of stock; a stock that cannot be simulated is reported in the answer,
/// not as a failure of the toolpath itself.
fn simulate(st: &StockIn, cell: Option<f64>, cutter: &nodalia_cam::Cutter, path: &nodalia_cam::Toolpath) -> Value {
    let stock = nodalia_cam::Stock { min: st.min, max: st.max, thickness: st.thickness };
    let long = (st.max[0] - st.min[0]).max(st.max[1] - st.min[1]);
    let cell = cell.unwrap_or(if long.is_finite() { (long / 300.0).clamp(0.05, 1.0) } else { 1.0 });
    let run = nodalia_cam::Simulation::new(&stock, cell).and_then(|mut sim| sim.run(cutter, path).map(|r| (sim.cell_size(), r)));
    match run {
        Ok((cell, r)) => json!({
            "removed_mm3": r.removed_mm3,
            "rapid_in_material": r.rapid_in_material,
            "first_rapid_in_material": r.first_rapid_in_material,
            "below_stock": r.below_stock,
            "cell_mm": cell,
        }),
        Err(e) => json!({"error": e.to_string()}),
    }
}

/// `cam.setup`: the work offset and machine travel, checked and returned as they will be used.
fn setup(_s: &mut Session, p: &Value) -> Result<Value> {
    let i: SetupIn = serde_json::from_value(p.clone()).map_err(|e| bad("cam.setup", e.to_string()))?;
    let s = i.setup();
    // A program with no moves is the cheapest way to run the engine's own setup check.
    let probe = nodalia_cam::Toolpath::default();
    let tool = Tool { diameter: 1.0, feed: 1.0, plunge_feed: 1.0, spindle_rpm: 1.0 };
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
        operations: Vec<Line>,
    }
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad("cam.setup_sheet", e.to_string()))?;
    if i.operations.len() > 500 {
        return Err(bad("cam.setup_sheet", "at most 500 operations"));
    }
    let setup = i.setup.as_ref().map(SetupIn::setup).unwrap_or_default();
    let lines: Vec<SheetLine> = i
        .operations
        .iter()
        .map(|l| SheetLine { name: l.name.clone(), tool: l.tool.tool(), depth: l.depth, length_mm: l.length_mm, seconds: l.seconds })
        .collect();
    let text = nodalia_cam::setup_sheet(i.title.as_deref().unwrap_or("Job"), &setup, i.stock, &lines);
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
}
