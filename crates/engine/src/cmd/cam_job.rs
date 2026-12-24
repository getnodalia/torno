//! `cam.job`: several `cam.*` operations in one program, in the order given. Each keeps its own tool
//! and cut; the work offset, the machine's travel, the stock and the dialect are the job's. The tool
//! is changed only when the next operation has another number, and the simulation cuts every
//! operation from what the ones before it left. Nothing in the design changes.

use nodalia_cam::{Block, Cutter, Dialect, SheetLine, Step};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use super::cam::{Held, Made, Read, SetupIn, StockIn, dialect_of, make, place, simulate_setups, still_wanted};
use super::cam_finished as finished;
use super::cam_frame::{Frame, UPRIGHT};
use super::cam_sketch::reach_of;
use crate::params::bad;
use crate::{EngineError, Result, Session};

const CMD: &str = "cam.job";

/// What belongs to the job and not to one of its operations.
const OF_THE_JOB: [&str; 6] = ["setup", "stock", "cell", "dialect", "path", "operations"];

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Job program", run).icon("sheet").noundo().read_only().any_part().params(
    "operations: [{operation, …}, …] (1 to 200, cut in this order; each is a `cam.toolpath` call without setup, stock, cell, dialect or path, and may say the tool's number; \
     without one, operations with the same library tool, or with the same kind and diameter of tool, share the next free number); \
     every operation that reads a sketch or a face must have the same way up and its z 0 at the same height; \
     title?; setup? {wcs, travel?}; stock? {min: [x, y], max: [x, y], thickness} or {size: [x, y], thickness} (centred on the first face's body, or else on the profiles of the sketches) and cell?: simulates them one after another in the same block; part? (a body's name, with a stock): compares what is left at the end with it; dialect? \"iso\" (default) | \"grbl\" (one tool only) \
     → frame (as in `cam.toolpath`), gcode, moves, cutting_length_mm, estimated_seconds (without the tool changes), min_z, tool_changes, tools [{number, diameter, corner (of a rounded one)}], operations [{name, number, moves, cutting_length_mm, estimated_seconds, min_z}], sheet (the setup sheet's text), \
     simulation {removed_mm3, rapid_in_material, first_rapid_in_material, below_stock, cell_mm, operations?: [{removed_mm3, rapid_in_material, below_stock}]} or {error}, \
     finished (with `part`) {left_mm3, left_at, gouged_mm3, gouged_at, gouged_setup, outside_block, tolerance_mm} or {error}: material still to take off and material taken off the part itself, only what is over tolerance_mm (one cell) from its surface, each with a point of the design where the most of it is; outside_block: some of the part is outside the stock",
)];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    operations: Vec<Value>,
    title: Option<String>,
    setup: Option<SetupIn>,
    stock: Option<StockIn>,
    cell: Option<f64>,
    part: Option<String>,
    dialect: Option<String>,
}

/// One operation worked out, before the tools without a number get theirs.
pub(super) struct Op {
    name: String,
    number: Option<u32>,
    /// Two operations with the same one use the same tool.
    tool_key: String,
    made: Made,
}

impl Op {
    pub(super) fn diameter(&self) -> f64 {
        self.made.tool.diameter
    }
}

/// One program worked out, before its tools are numbered.
pub(super) struct Plan {
    title: String,
    setup: nodalia_cam::Setup,
    pub(super) ops: Vec<Op>,
    frame: Frame,
    /// The height of its z 0 over the part's origin, along the way that is up.
    z0: f64,
    /// What a block given by its size is centred on.
    pub(super) reach: Option<[[f64; 2]; 2]>,
}

impl Plan {
    pub(super) fn placement(&self) -> nodalia_cam::Placement {
        self.frame.placement(self.z0)
    }

    pub(super) fn cuts(&self) -> Vec<(Cutter, &nodalia_cam::Toolpath)> {
        self.ops.iter().map(|op| (op.made.cutter, &op.made.path)).collect()
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let dialect = dialect_of(CMD, i.dialect.as_deref())?;
    let plan = plan(s, CMD, &i.operations, i.setup.as_ref(), i.title.as_deref().unwrap_or("Job"))?;
    let numbers = number_tools(CMD, &plan.ops.iter().collect::<Vec<_>>(), &|n| (n + 1).to_string())?;
    let stock = i.stock.as_ref().map(|st| st.block(CMD, plan.reach)).transpose()?;
    let part = finished::part(s, CMD, i.part.as_deref(), stock.is_some())?;
    let block = stock.as_ref().map(Block::of);
    let mut out = answer(CMD, &plan, &numbers, dialect, block)?;
    if let Some(stock) = &stock {
        let mut simulated = simulate_setups(stock, i.cell, &[Held { place: plan.placement(), cuts: plan.cuts() }]);
        if let Some(part) = &part {
            out["finished"] = finished::compare(part, &simulated);
        }
        out["simulation"] = simulated.pop().map_or(Value::Null, |s| s.answer);
    }
    Ok(out)
}

/// Works out the operations of one program and how it holds the part.
pub(super) fn plan(s: &Session, cmd: &str, operations: &[Value], setup: Option<&SetupIn>, title: &str) -> Result<Plan> {
    if operations.is_empty() {
        return Err(bad(cmd, "`operations` needs at least one operation"));
    }
    if operations.len() > nodalia_cam::MAX_STEPS {
        return Err(bad(cmd, format!("at most {} operations", nodalia_cam::MAX_STEPS)));
    }
    let mut ops: Vec<Op> = Vec::with_capacity(operations.len());
    let (mut held, mut moves) = (None, 0usize);
    let (mut body, mut drawn) = (None, Vec::new());
    for (n, call) in operations.iter().enumerate() {
        still_wanted(cmd)?;
        let (op, read) = read(s, cmd, call).map_err(|e| in_operation(cmd, n, call, e))?;
        if let Some(read) = read {
            let (first, frame, z) = *held.get_or_insert((n + 1, read.frame, read.z0));
            hold(cmd, n + 1, &read, first, &frame, z)?;
            if read.said.is_some() {
                body.get_or_insert(read.reach);
            } else {
                drawn.extend(read.reach);
            }
        }
        moves += op.made.path.moves.len();
        if moves > nodalia_cam::MAX_MOVES {
            return Err(bad(cmd, format!("the program would take more than {} moves; split the job", nodalia_cam::MAX_MOVES)));
        }
        ops.push(op);
    }
    let (_, frame, z0) = held.unwrap_or((0, UPRIGHT, 0.0));
    let mut setup = setup.map(SetupIn::setup).unwrap_or_default();
    setup.turned = Some(frame.turned());
    let reach = body.or_else(|| (!drawn.is_empty()).then(|| reach_of(&drawn)));
    Ok(Plan { title: title.to_string(), setup, ops, frame, z0, reach })
}

/// The program, its sheet and its measures, with the tool number of each operation.
pub(super) fn answer(cmd: &str, plan: &Plan, numbers: &[u32], dialect: Dialect, block: Option<Block>) -> Result<Value> {
    let steps: Vec<Step> = plan
        .ops
        .iter()
        .zip(numbers)
        .map(|(op, number)| Step { name: &op.name, tool: &op.made.tool, number: *number, path: &op.made.path, safe_z: op.made.safe_z })
        .collect();
    let gcode = nodalia_cam::program(&plan.title, &steps, dialect, &plan.setup).map_err(|e| bad(cmd, e.to_string()))?;
    let lines: Vec<SheetLine> = steps
        .iter()
        .map(|st| SheetLine {
            name: st.name.to_string(),
            number: Some(st.number),
            tool: *st.tool,
            depth: st.path.min_z().map_or(0.0, |z| -z),
            length_mm: st.path.cutting_length(),
            seconds: st.path.estimated_seconds(super::cam::RAPID),
        })
        .collect();
    let mut tools: Vec<Value> = Vec::new();
    for st in &steps {
        if !tools.iter().any(|t| t["number"] == json!(st.number)) {
            tools.push(json!({"number": st.number, "diameter": st.tool.diameter}));
            if let Some(t) = tools.last_mut().filter(|_| st.tool.corner > 0.0) {
                t["corner"] = json!(st.tool.corner);
            }
        }
    }
    Ok(json!({
        "frame": plan.frame.describe(plan.z0),
        "gcode": gcode,
        "moves": steps.iter().map(|st| st.path.moves.len()).sum::<usize>(),
        "cutting_length_mm": lines.iter().map(|l| l.length_mm).sum::<f64>(),
        "estimated_seconds": lines.iter().map(|l| l.seconds).sum::<f64>(),
        "min_z": steps.iter().filter_map(|st| st.path.min_z()).reduce(f64::min),
        "tool_changes": numbers.windows(2).filter(|w| w[0] != w[1]).count(),
        "tools": tools,
        "operations": steps.iter().zip(&lines).map(|(st, l)| json!({
            "name": st.name, "number": st.number, "moves": st.path.moves.len(),
            "cutting_length_mm": l.length_mm, "estimated_seconds": l.seconds, "min_z": st.path.min_z(),
        })).collect::<Vec<_>>(),
        "sheet": nodalia_cam::setup_sheet(&plan.title, &plan.setup, block, &lines),
    }))
}

/// Operation `n` must hold the part as operation `first` does: the same way up, with z 0 at the same
/// height. The part would have to be turned over between them, or both tops be cut as if they were one.
fn hold(cmd: &str, n: usize, read: &Read, first: usize, frame: &Frame, z: f64) -> Result<()> {
    if !read.frame.is(frame) {
        let (here, there) = (read.frame.said(), frame.said());
        return Err(bad(
            cmd,
            format!("operation {n} has the part's {here} up and operation {first} its {there}; one program holds the part one way"),
        ));
    }
    if (z - read.z0).abs() > 1e-4 {
        let here = read.z0;
        return Err(bad(cmd, format!("operation {n} has its z 0 at {here} mm in the part and operation {first} at {z} mm; one program has one z 0")));
    }
    Ok(())
}

/// One operation of the job, and how it sits in the part when the design says.
fn read(s: &Session, cmd: &str, call: &Value) -> Result<(Op, Option<Read>)> {
    let Some(asked) = call.as_object() else { return Err(bad(cmd, "it must be an object")) };
    if let Some(key) = OF_THE_JOB.iter().find(|k| asked.contains_key(**k)) {
        return Err(bad(cmd, format!("`{key}` belongs to the job, not to one operation")));
    }
    let operation = call.get("operation").and_then(Value::as_str).unwrap_or_default().to_string();
    let placed = place(s, cmd, &operation, call)?;
    let made = make(cmd, &placed)?;
    let name = call.get("name").and_then(Value::as_str).unwrap_or(&operation).to_string();
    let tool_key = match call.get("tool").and_then(Value::as_str) {
        Some(saved) => format!("saved {}", saved.trim().to_lowercase()),
        None => {
            // A drill and an end mill of one diameter are two tools.
            let kind = match (operation.as_str(), call.get("cycle").and_then(Value::as_str)) {
                ("drill", cycle) => cycle.unwrap_or("drill"),
                _ => "mill",
            };
            format!("{kind} {:?}", made.cutter)
        }
    };
    Ok((Op { name, number: made.i.number, tool_key, made }, placed.read))
}

/// The tool number of each operation: its own, or the one of an operation with the same tool, or the
/// next that no operation has. `said` is how a message names one of them.
pub(super) fn number_tools(cmd: &str, ops: &[&Op], said: &dyn Fn(usize) -> String) -> Result<Vec<u32>> {
    let mut known: Vec<(&str, u32)> = Vec::new();
    for op in ops {
        if let Some(n) = op.number
            && !known.iter().any(|(key, _)| *key == op.tool_key)
        {
            known.push((&op.tool_key, n));
        }
    }
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        let number = match op.number.or_else(|| known.iter().find(|(key, _)| *key == op.tool_key).map(|(_, n)| *n)) {
            Some(n) => n,
            None => {
                let taken = |n: &u32| known.iter().any(|(_, k)| k == n) || ops.iter().any(|o| o.number == Some(*n));
                let n = (1..=999).find(|n| !taken(n)).ok_or_else(|| bad(cmd, "more than 999 tools"))?;
                known.push((&op.tool_key, n));
                n
            }
        };
        out.push(number);
    }
    // A number stands for one tool: a V cutter is not the end mill that has its diameter.
    for (i, op) in ops.iter().enumerate() {
        let clash = |j: &usize| out.get(*j) == out.get(i) && ops.get(*j).is_some_and(|o| shape(&o.made.cutter) != shape(&op.made.cutter));
        if let Some(j) = (0..i).find(clash) {
            let n = out.get(i).copied().unwrap_or_default();
            return Err(bad(
                cmd,
                format!(
                    "operations {} and {} both use T{n} with tools of another shape (flat, rounded or V); give each tool its own number",
                    said(j),
                    said(i)
                ),
            ));
        }
    }
    Ok(out)
}

/// What tells cutters of one diameter apart: whether it is a V, and the radius of its edge.
fn shape(cutter: &Cutter) -> (bool, f64) {
    match cutter {
        Cutter::V { .. } => (true, 0.0),
        Cutter::Flat { .. } => (false, 0.0),
        Cutter::Round { corner, .. } => (false, *corner),
    }
}

/// The error with the operation it is about.
fn in_operation(cmd: &str, n: usize, call: &Value, e: EngineError) -> EngineError {
    let what = call.get("name").or_else(|| call.get("operation")).and_then(Value::as_str).unwrap_or("?");
    let what: String = what.chars().filter(|c| !c.is_control()).take(60).collect();
    match e {
        EngineError::BadParams { msg, .. } => bad(cmd, format!("operation {} ({what}): {msg}", n + 1)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(torno_doc::Document::new("Untitled"))
    }

    fn op(operation: &str, diameter: f64, depth: f64, more: Value) -> Value {
        let mut p = json!({"operation": operation, "tool": {"diameter": diameter, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"depth": depth, "step_down": 2, "safe_z": 5, "stepover": 0.4}});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    }

    fn square() -> Value {
        json!([[10, 10], [50, 10], [50, 40], [10, 40]])
    }

    /// Facing 1 mm, a pocket with the same mill, two holes in the pocket's floor and a chamfer.
    fn plate() -> Value {
        json!({
            "title": "Plate",
            "stock": {"min": [0, 0], "max": [60, 50], "thickness": 12},
            "operations": [
                op("facing", 6.0, 1.0, json!({"rect": [0, 0, 60, 50]})),
                op("pocket", 6.0, 5.0, json!({"outline": square()})),
                op("drill", 4.0, 10.0, json!({"points": [[20, 20], [40, 30]], "canned": true, "name": "Holes"})),
                op("chamfer", 10.0, 1.0, json!({"outline": square(), "side": "inside", "width": 1})),
            ]
        })
    }

    fn call(p: &Value) -> Result<Value> {
        session().execute(CMD, p)
    }

    fn refused(p: &Value, why: &str) {
        let e = call(p).unwrap_err().to_string();
        assert!(e.contains(why), "`{why}` is not in: {e}");
    }

    #[test]
    fn a_job_numbers_its_tools_and_changes_them_only_when_they_differ() {
        let out = call(&plate()).unwrap();
        let numbers: Vec<u64> = out["operations"].as_array().unwrap().iter().map(|o| o["number"].as_u64().unwrap()).collect();
        assert_eq!(numbers, [1, 1, 2, 3]);
        assert_eq!(out["tool_changes"], json!(2));
        assert_eq!(out["tools"], json!([{"number": 1, "diameter": 6.0}, {"number": 2, "diameter": 4.0}, {"number": 3, "diameter": 10.0}]));
        let g = out["gcode"].as_str().unwrap();
        assert!(g.starts_with("(Plate)"), "{g}");
        let changes: Vec<&str> = g.lines().filter(|l| l.contains(" M6")).collect();
        assert_eq!(changes, ["T1 M6 (diameter 6)", "T2 M6 (diameter 4)", "T3 M6 (diameter 10)"]);
        assert_eq!(out["min_z"], json!(-10.0));
        let sheet = out["sheet"].as_str().unwrap();
        for want in ["Setup sheet: Plate", "60 x 50 x 12", "3. Holes", "Tool T2, 4 mm"] {
            assert!(sheet.contains(want), "missing `{want}` in\n{sheet}");
        }
    }

    #[test]
    fn a_job_is_simulated_in_one_block_so_an_operation_cuts_only_what_is_left() {
        let both = call(&plate()).unwrap()["simulation"].clone();
        assert_eq!((both["rapid_in_material"].as_u64(), both["below_stock"].as_bool()), (Some(0), Some(false)), "{both}");
        let removed: Vec<f64> = both["operations"].as_array().unwrap().iter().map(|o| o["removed_mm3"].as_f64().unwrap()).collect();
        // Facing takes the whole top millimetre; the pocket the 4 mm that are left, its corners round.
        assert!((removed[0] - 3000.0).abs() < 1.0, "{removed:?}");
        let pocket = (40.0 * 30.0 - (4.0 - std::f64::consts::PI) * 9.0) * 4.0;
        assert!((removed[1] - pocket).abs() < pocket * 0.02, "{removed:?} against {pocket}");
        // Two 4 mm holes from the pocket's floor at 5 mm to 10 mm.
        let holes = 2.0 * std::f64::consts::PI * 4.0 * 5.0;
        assert!((removed[2] - holes).abs() < holes * 0.06, "{removed:?} against {holes}");
        assert!((both["removed_mm3"].as_f64().unwrap() - removed.iter().sum::<f64>()).abs() < 1e-6);
        // Alone, the pocket would cut its whole depth.
        let mut alone = plate();
        alone["operations"] = json!([plate()["operations"][1]]);
        let alone = call(&alone).unwrap()["simulation"]["removed_mm3"].as_f64().unwrap();
        assert!((alone / removed[1] - 1.25).abs() < 0.01, "{alone} against {}", removed[1]);
    }

    #[test]
    fn a_job_keeps_the_numbers_it_is_given_and_shares_them_by_tool() {
        let mut p = plate();
        p["operations"][1]["number"] = json!(12);
        p["operations"][3]["number"] = json!(1);
        let out = call(&p).unwrap();
        let numbers: Vec<u64> = out["operations"].as_array().unwrap().iter().map(|o| o["number"].as_u64().unwrap()).collect();
        assert_eq!(numbers, [12, 12, 2, 1]);
        // A drill of the mill's diameter is another tool, and so gets another number.
        let mut p = plate();
        p["operations"][2]["tool"]["diameter"] = json!(6);
        assert_eq!(call(&p).unwrap()["tools"].as_array().unwrap().len(), 3);
        p["operations"][3]["tool"]["diameter"] = json!(6);
        p["operations"][3]["number"] = json!(1);
        p["operations"][0]["number"] = json!(1);
        refused(&p, "both use T1");
        let mut p = plate();
        p["operations"][2]["number"] = json!(1);
        p["operations"][0]["number"] = json!(1);
        refused(&p, "T1 has diameter 4 here and diameter 6 before");
    }

    #[test]
    fn a_job_that_cannot_be_written_says_which_operation_and_why() {
        let with = |key: &str, v: Value| {
            let mut p = plate();
            p[key] = v;
            p
        };
        refused(&with("operations", json!([])), "at least one");
        refused(&with("operations", json!(vec![json!({}); 201])), "at most 200");
        refused(&with("operations", json!([7])), "operation 1 (?): it must be an object");
        refused(&with("dialect", json!("grbl")), "GRBL cannot change tools");
        refused(&with("dialect", json!("fanuc")), "`dialect` is");
        refused(&with("setup", json!({"wcs": 54, "travel": {"min": [-5, -5, -8], "max": [100, 100, 50]}})), "Operation 3 (Holes)");
        let inside = |key: &str, v: Value| {
            let mut p = plate();
            p["operations"][2][key] = v;
            p
        };
        refused(&inside("stock", json!(null)), "operation 3 (Holes): `stock` belongs to the job");
        refused(&inside("number", json!(0)), "Operation 3 (Holes): the tool number must be from 1 to 999");
        refused(&inside("number", json!(1.5)), "operation 3 (Holes)");
        refused(&inside("peck", json!(-1)), "operation 3 (Holes)");
        refused(&inside("operation", json!("turning")), "operation 3 (Holes): `operation` is");
    }

    #[test]
    fn one_program_has_one_height_for_z_0() {
        let mut s = session();
        for (name, z) in [("A", 0.0), ("B", 7.0)] {
            s.execute("sketch.create", &json!({"plane": "XY", "offset": format!("{z} mm"), "name": name})).unwrap();
            s.execute("sketch.line", &json!({"points": [[0, 0], [30, 0], [30, 20], [0, 20]], "closed": true})).unwrap();
            s.execute("sketch.finish", &json!({})).unwrap();
        }
        let from = |sketch: &str| op("pocket", 6.0, 3.0, json!({"sketch": sketch}));
        let e = s.execute(CMD, &json!({"operations": [from("A"), from("B")]})).unwrap_err().to_string();
        assert!(e.contains("operation 2 has its z 0 at 7 mm in the part and operation 1 at 0 mm"), "{e}");
        assert!(s.execute(CMD, &json!({"operations": [from("B"), from("B")]})).is_ok());
    }
}
