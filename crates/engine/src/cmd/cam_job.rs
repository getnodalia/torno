//! `cam.job`: several `cam.*` operations in one program, in the order given. Each keeps its own tool
//! and cut; the work offset, the machine's travel, the stock and the dialect are the job's. The tool
//! is changed only when the next operation has another number, and the simulation cuts every
//! operation from what the ones before it left. Nothing in the design changes.

use nodalia_cam::{Cutter, SheetLine, Step};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use super::cam::{Made, SetupIn, StockIn, dialect_of, make, place, simulate};
use crate::params::bad;
use crate::{EngineError, Result, Session};

const CMD: &str = "cam.job";

/// What belongs to the job and not to one of its operations.
const OF_THE_JOB: [&str; 6] = ["setup", "stock", "cell", "dialect", "path", "operations"];

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Job program", run).icon("sheet").noundo().read_only().any_part().params(
    "operations: [{operation, …}, …] (1 to 200, cut in this order; each is a `cam.toolpath` call without setup, stock, cell, dialect or path, and may say the tool's number; \
     without one, operations with the same library tool, or with the same kind and diameter of tool, share the next free number); \
     every operation that reads a sketch or a face must have its z 0 at the same height; \
     title?; setup? {wcs, travel?}; stock? {min: [x, y], max: [x, y], thickness} and cell?: simulates them one after another in the same block; dialect? \"iso\" (default) | \"grbl\" (one tool only) \
     → gcode, moves, cutting_length_mm, estimated_seconds (without the tool changes), min_z, tool_changes, tools [{number, diameter}], operations [{name, number, moves, cutting_length_mm, estimated_seconds, min_z}], sheet (the setup sheet's text), \
     simulation {removed_mm3, rapid_in_material, first_rapid_in_material, below_stock, cell_mm, operations?: [{removed_mm3, rapid_in_material, below_stock}]} or {error}",
)];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    operations: Vec<Value>,
    title: Option<String>,
    setup: Option<SetupIn>,
    stock: Option<StockIn>,
    cell: Option<f64>,
    dialect: Option<String>,
}

/// One operation worked out, before the tools without a number get theirs.
struct Op {
    name: String,
    number: Option<u32>,
    /// Two operations with the same one use the same tool.
    tool_key: String,
    made: Made,
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    if i.operations.is_empty() {
        return Err(bad(CMD, "`operations` needs at least one operation"));
    }
    if i.operations.len() > nodalia_cam::MAX_STEPS {
        return Err(bad(CMD, format!("at most {} operations", nodalia_cam::MAX_STEPS)));
    }
    let dialect = dialect_of(CMD, i.dialect.as_deref())?;
    let setup = i.setup.as_ref().map(SetupIn::setup).unwrap_or_default();
    let title = i.title.as_deref().unwrap_or("Job");

    let mut ops: Vec<Op> = Vec::with_capacity(i.operations.len());
    let (mut level, mut moves) = (None, 0usize);
    for (n, call) in i.operations.iter().enumerate() {
        let (op, z0) = read(s, call).map_err(|e| in_operation(n, call, e))?;
        // Two parts of the design at other heights would be cut as if both tops were z 0.
        match (level, z0) {
            (Some((first, z)), Some(here)) if f64::abs(z - here) > 1e-4 => {
                return Err(bad(
                    CMD,
                    format!("operation {} has its z 0 at {here} mm in the part and operation {first} at {z} mm; one program has one z 0", n + 1),
                ));
            }
            (None, Some(here)) => level = Some((n + 1, here)),
            _ => {}
        }
        moves += op.made.path.moves.len();
        if moves > nodalia_cam::MAX_MOVES {
            return Err(bad(CMD, format!("the program would take more than {} moves; split the job", nodalia_cam::MAX_MOVES)));
        }
        ops.push(op);
    }
    let numbers = number_tools(&ops)?;

    let steps: Vec<Step> = ops
        .iter()
        .zip(&numbers)
        .map(|(op, number)| Step { name: &op.name, tool: &op.made.tool, number: *number, path: &op.made.path, safe_z: op.made.safe_z })
        .collect();
    let gcode = nodalia_cam::program(title, &steps, dialect, &setup).map_err(|e| bad(CMD, e.to_string()))?;

    let lines: Vec<SheetLine> = steps
        .iter()
        .map(|st| SheetLine {
            name: st.name.to_string(),
            number: Some(st.number),
            tool: *st.tool,
            depth: st.path.min_z().map_or(0.0, |z| -z),
            length_mm: st.path.cutting_length(),
            seconds: st.path.estimated_seconds(5000.0),
        })
        .collect();
    let block = i.stock.as_ref().map(|b| [b.max[0] - b.min[0], b.max[1] - b.min[1], b.thickness]);
    let mut tools: Vec<(u32, f64)> = Vec::new();
    for st in &steps {
        if !tools.iter().any(|(n, _)| *n == st.number) {
            tools.push((st.number, st.tool.diameter));
        }
    }
    let mut out = json!({
        "gcode": gcode,
        "moves": moves,
        "cutting_length_mm": lines.iter().map(|l| l.length_mm).sum::<f64>(),
        "estimated_seconds": lines.iter().map(|l| l.seconds).sum::<f64>(),
        "min_z": steps.iter().filter_map(|st| st.path.min_z()).reduce(f64::min),
        "tool_changes": numbers.windows(2).filter(|w| w[0] != w[1]).count(),
        "tools": tools.iter().map(|(number, diameter)| json!({"number": number, "diameter": diameter})).collect::<Vec<_>>(),
        "operations": steps.iter().zip(&lines).map(|(st, l)| json!({
            "name": st.name, "number": st.number, "moves": st.path.moves.len(),
            "cutting_length_mm": l.length_mm, "estimated_seconds": l.seconds, "min_z": st.path.min_z(),
        })).collect::<Vec<_>>(),
        "sheet": nodalia_cam::setup_sheet(title, &setup, block, &lines),
    });
    if let Some(stock) = &i.stock {
        let cuts: Vec<_> = ops.iter().map(|op| (op.made.cutter, &op.made.path)).collect();
        out["simulation"] = simulate(stock, i.cell, &cuts);
    }
    Ok(out)
}

/// One operation of the job, and the height of its z 0 in the part when the design says.
fn read(s: &Session, call: &Value) -> Result<(Op, Option<f64>)> {
    let Some(asked) = call.as_object() else { return Err(bad(CMD, "it must be an object")) };
    if let Some(key) = OF_THE_JOB.iter().find(|k| asked.contains_key(**k)) {
        return Err(bad(CMD, format!("`{key}` belongs to the job, not to one operation")));
    }
    let operation = call.get("operation").and_then(Value::as_str).unwrap_or_default().to_string();
    let placed = place(s, CMD, &operation, call)?;
    let made = make(CMD, &placed.params)?;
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
    Ok((Op { name, number: made.i.number, tool_key, made }, placed.z0))
}

/// The tool number of each operation: its own, or the one of an operation with the same tool, or the
/// next that no operation has.
fn number_tools(ops: &[Op]) -> Result<Vec<u32>> {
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
                let n = (1..=999).find(|n| !taken(n)).ok_or_else(|| bad(CMD, "more than 999 tools"))?;
                known.push((&op.tool_key, n));
                n
            }
        };
        out.push(number);
    }
    // A number stands for one tool: a V cutter is not the end mill that has its diameter.
    for (i, op) in ops.iter().enumerate() {
        let clash = |j: &usize| out.get(*j) == out.get(i) && ops.get(*j).is_some_and(|o| pointed(&o.made.cutter) != pointed(&op.made.cutter));
        if let Some(j) = (0..i).find(clash) {
            let n = out.get(i).copied().unwrap_or_default();
            return Err(bad(
                CMD,
                format!(
                    "operations {} and {} both use T{n}, one with a V cutter and the other with a flat tool; give each tool its own number",
                    j + 1,
                    i + 1
                ),
            ));
        }
    }
    Ok(out)
}

fn pointed(cutter: &Cutter) -> bool {
    matches!(cutter, Cutter::V { .. })
}

/// The error with the operation it is about.
fn in_operation(n: usize, call: &Value, e: EngineError) -> EngineError {
    let what = call.get("name").or_else(|| call.get("operation")).and_then(Value::as_str).unwrap_or("?");
    let what: String = what.chars().filter(|c| !c.is_control()).take(60).collect();
    match e {
        EngineError::BadParams { msg, .. } => bad(CMD, format!("operation {} ({what}): {msg}", n + 1)),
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
        refused(&p, "T1 is 4 mm across here and 6 mm before");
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
