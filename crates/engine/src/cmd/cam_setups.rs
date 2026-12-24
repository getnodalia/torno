// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cam.setups`: a part milled held in several ways, one program each. The block is the first
//! setup's; every later one is simulated from what the ones before it left, seen the way it holds
//! the part. The tools are numbered once for all of them, so that the magazine is loaded once.
//! Nothing in the design changes.

use nodalia_cam::Block;
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use super::cam::{Held, SetupIn, StockIn, dialect_of, simulate_setups};
use super::cam_finished as finished;
use super::cam_job::{Op, Plan, answer, number_tools, plan};
use crate::params::bad;
use crate::{EngineError, Result, Session};

const CMD: &str = "cam.setups";

/// The simulation of each goes through all the ones before it.
pub const MAX_SETUPS: usize = 12;

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Programs of every setup", run).icon("sheet").noundo().read_only().any_part().params(
    "setups: [{operations, title?, setup?}, …] (1 to 12, in the order they are cut; each is one way of holding the part, with the operations, title and setup of a `cam.job` call and a program of its own; \
     operations without a tool number share one with the same tool in any setup); \
     title? (a setup without its own is titled \"<title>, setup 2 of 3\"); stock? and cell? as in `cam.job`, the stock in the first setup's coordinates: simulates the setups one after another, each from what the ones before it left; part? (a body's name, with a stock): compares what is left at the end with it; dialect? \
     → setups [the answer of `cam.job` for each; its simulation also has material {bottom, top}, the heights between which there was material before it], tools [{number, diameter, corner (of a rounded one)}] of all of them, cutting_length_mm, estimated_seconds (without the tool changes nor turning the part), sheet (every setup's, one after another), finished (with `part`) as in `cam.job`, gouged_setup being the setup, from 1, that cut there",
)];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    setups: Vec<One>,
    title: Option<String>,
    stock: Option<StockIn>,
    cell: Option<f64>,
    part: Option<String>,
    dialect: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    operations: Vec<Value>,
    title: Option<String>,
    setup: Option<SetupIn>,
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let count = i.setups.len();
    if count == 0 {
        return Err(bad(CMD, "`setups` needs at least one setup"));
    }
    if count > MAX_SETUPS {
        return Err(bad(CMD, format!("at most {MAX_SETUPS} setups")));
    }
    let dialect = dialect_of(CMD, i.dialect.as_deref())?;
    let title = i.title.as_deref().unwrap_or("Job");
    let mut plans: Vec<Plan> = Vec::with_capacity(count);
    let mut moves = 0;
    for (n, one) in i.setups.iter().enumerate() {
        let named = match one.title.as_deref() {
            Some(own) => own.to_string(),
            None if count == 1 => title.to_string(),
            None => format!("{title}, setup {} of {count}", n + 1),
        };
        let plan = plan(s, CMD, &one.operations, one.setup.as_ref(), &named).map_err(|e| in_setup(n, e))?;
        moves += plan.cuts().iter().map(|(_, path)| path.moves.len()).sum::<usize>();
        if moves > nodalia_cam::MAX_MOVES {
            return Err(bad(CMD, format!("the programs would take more than {} moves; split the job", nodalia_cam::MAX_MOVES)));
        }
        plans.push(plan);
    }
    let numbers = number(&plans)?;

    let stock = i.stock.as_ref().map(|st| st.block(CMD, plans.first().and_then(|p| p.reach))).transpose()?;
    let part = finished::part(s, CMD, i.part.as_deref(), stock.is_some())?;
    let held: Vec<Held> = plans.iter().map(|p| Held { place: p.placement(), cuts: p.cuts() }).collect();
    let simulated = stock.as_ref().map(|stock| simulate_setups(stock, i.cell, &held)).unwrap_or_default();

    let mut setups = Vec::with_capacity(count);
    for (n, (plan, numbers)) in plans.iter().zip(&numbers).enumerate() {
        let sim = simulated.get(n);
        let block = if n == 0 { stock.as_ref().map(Block::of) } else { sim.and_then(|s| s.extent).map(|(bottom, top)| Block::Left { bottom, top }) };
        let mut out = answer(CMD, plan, numbers, dialect, block).map_err(|e| in_setup(n, e))?;
        if let Some(sim) = sim {
            out["simulation"] = sim.answer.clone();
            if let Some((bottom, top)) = sim.extent {
                out["simulation"]["material"] = json!({"bottom": bottom, "top": top});
            }
        }
        setups.push(out);
    }
    let mut tools: Vec<Value> = setups.iter().flat_map(|s| s["tools"].as_array().into_iter().flatten().cloned()).collect();
    let mut seen = std::collections::HashSet::new();
    tools.retain(|t| seen.insert(t["number"].as_u64()));
    let sum = |key: &str| setups.iter().filter_map(|s| s[key].as_f64()).sum::<f64>();
    let mut out = json!({
        "tools": tools,
        "cutting_length_mm": sum("cutting_length_mm"),
        "estimated_seconds": sum("estimated_seconds"),
        "sheet": setups.iter().filter_map(|s| s["sheet"].as_str()).collect::<Vec<_>>().join("\n"),
        "setups": setups,
    });
    if let Some(part) = &part {
        out["finished"] = finished::compare(part, &simulated);
    }
    Ok(out)
}

/// The tool numbers of each setup's operations: a number is one tool in all of them.
fn number(plans: &[Plan]) -> Result<Vec<Vec<u32>>> {
    let all: Vec<(usize, usize, &Op)> =
        plans.iter().enumerate().flat_map(|(n, p)| p.ops.iter().enumerate().map(move |(i, op)| (n + 1, i + 1, op))).collect();
    let said = |at: usize| all.get(at).map_or_else(String::new, |(setup, op, _)| format!("{op} of setup {setup}"));
    let numbers = number_tools(CMD, &all.iter().map(|(_, _, op)| *op).collect::<Vec<_>>(), &said)?;
    // Within one setup its own program checks this.
    let mut known: Vec<(u32, usize, f64)> = Vec::new();
    for ((setup, _, op), n) in all.iter().zip(&numbers) {
        match known.iter().find(|(k, _, _)| k == n) {
            Some((_, first, d)) if first != setup && (d - op.diameter()).abs() > 1e-9 => {
                return Err(bad(
                    CMD,
                    format!("T{n} is {d} mm across in setup {first} and {} mm in setup {setup}; give each tool its own number", op.diameter()),
                ));
            }
            Some(_) => {}
            None => known.push((*n, *setup, op.diameter())),
        }
    }
    let mut numbers = numbers.into_iter();
    Ok(plans.iter().map(|p| numbers.by_ref().take(p.ops.len()).collect()).collect())
}

/// The error with the setup it is about.
fn in_setup(n: usize, e: EngineError) -> EngineError {
    match e {
        EngineError::BadParams { msg, .. } => bad(CMD, format!("setup {}: {msg}", n + 1)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    fn num(v: &Value) -> f64 {
        v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
    }

    /// A block 60 x 40 x 20 with its corner at the origin, a pocket 40 x 20 and 8 deep in its top and
    /// one of 40 x 20 and 6 deep in its underside.
    fn part() -> Session {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run(&mut s, "solid.box", json!({"length": 40, "width": 20, "height": 8, "corner": [10, 10, 12], "operation": "cut", "targets": ["Part"]}));
        run(&mut s, "solid.box", json!({"length": 40, "width": 20, "height": 6, "corner": [10, 10, 0], "operation": "cut", "targets": ["Part"]}));
        s
    }

    fn op(operation: &str, diameter: f64, more: Value) -> Value {
        let mut p = json!({"operation": operation, "tool": {"diameter": diameter, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"step_down": 2, "safe_z": 5, "stepover": 0.4}, "face_body": "Part"});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    }

    /// The top pocket, then the part turned over for the one underneath.
    fn both_sides() -> Value {
        json!({
            "title": "Tray",
            "stock": {"size": [60, 40], "thickness": 20},
            "setups": [
                {"operations": [op("pocket", 6.0, json!({"face": [30, 20, 12]}))]},
                {"operations": [op("pocket", 6.0, json!({"face": [30, 20, 6]}))], "setup": {"wcs": 55}},
            ]
        })
    }

    fn refused(p: &Value, why: &str) {
        let e = part().execute(CMD, p).unwrap_err().to_string();
        assert!(e.contains(why), "`{why}` is not in: {e}");
    }

    #[test]
    fn a_part_turned_over_has_a_program_for_each_side() {
        let out = run(&mut part(), CMD, both_sides());
        let setups = out["setups"].as_array().unwrap();
        assert_eq!(setups.len(), 2);
        assert_eq!((&setups[0]["frame"]["z"], &setups[1]["frame"]["z"]), (&json!([0.0, 0.0, 1.0]), &json!([0.0, 0.0, -1.0])));
        let code = |n: usize| setups[n]["gcode"].as_str().unwrap();
        assert!(code(0).starts_with("(Tray, setup 1 of 2)") && code(0).contains("G54"), "{}", code(0));
        assert!(code(1).starts_with("(Tray, setup 2 of 2)") && code(1).contains("G55"), "{}", code(1));
        assert_eq!((num(&setups[0]["min_z"]), num(&setups[1]["min_z"])), (-8.0, -6.0));
        for (key, digits) in [("cutting_length_mm", 1e-6), ("estimated_seconds", 1e-6)] {
            assert!((num(&out[key]) - num(&setups[0][key]) - num(&setups[1][key])).abs() < digits, "{key}");
        }
        let sheet = out["sheet"].as_str().unwrap();
        for want in
            ["Setup sheet: Tray, setup 1 of 2", "60 x 40 x 20", "Setup sheet: Tray, setup 2 of 2", "the setups before this one left, from Z-20 to Z0"]
        {
            assert!(sheet.contains(want), "missing `{want}` in\n{sheet}");
        }
        // The same program as the job of that side alone.
        let alone = json!({"title": "Tray, setup 2 of 2", "operations": both_sides()["setups"][1]["operations"], "setup": {"wcs": 55}});
        assert_eq!(run(&mut part(), "cam.job", alone)["gcode"], setups[1]["gcode"]);
    }

    #[test]
    fn a_later_setup_is_simulated_from_what_the_earlier_ones_left() {
        let mut p = both_sides();
        // From underneath, 14 mm deep: 2 mm of it are the top pocket's already.
        p["setups"][1]["operations"][0]["cut"]["depth"] = json!(14);
        let out = run(&mut part(), CMD, p.clone());
        let sim = |n: usize| out["setups"][n]["simulation"].clone();
        let area = 40.0 * 20.0 - (4.0 - std::f64::consts::PI) * 9.0;
        for (n, deep) in [(0, 8.0), (1, 12.0)] {
            let removed = num(&sim(n)["removed_mm3"]);
            assert!((removed / (area * deep) - 1.0).abs() < 0.02, "setup {}: {removed} against {}", n + 1, area * deep);
            assert_eq!((&sim(n)["rapid_in_material"], &sim(n)["below_stock"]), (&json!(0), &json!(false)));
        }
        assert_eq!(sim(0)["material"], json!({"bottom": -20.0, "top": 0.0}));
        // The same side with nothing cut before it takes the whole 14 mm.
        p["setups"].as_array_mut().unwrap().remove(0);
        let alone = num(&run(&mut part(), CMD, p)["setups"][0]["simulation"]["removed_mm3"]);
        assert!((alone / (area * 14.0) - 1.0).abs() < 0.02, "{alone}");
    }

    #[test]
    fn one_setup_is_the_job() {
        let mut p = both_sides();
        p["setups"].as_array_mut().unwrap().remove(1);
        let mut one = run(&mut part(), CMD, p.clone())["setups"][0].clone();
        one["simulation"].as_object_mut().unwrap().remove("material");
        let job = json!({"title": "Tray", "stock": p["stock"], "operations": p["setups"][0]["operations"]});
        assert_eq!(one, run(&mut part(), "cam.job", job));
    }

    #[test]
    fn the_magazine_is_loaded_once_for_every_setup() {
        let mut p = both_sides();
        p["setups"][1]["operations"].as_array_mut().unwrap().insert(0, op("pocket", 4.0, json!({"face": [30, 20, 6]})));
        let out = run(&mut part(), CMD, p.clone());
        assert_eq!(out["tools"], json!([{"number": 1, "diameter": 6.0}, {"number": 2, "diameter": 4.0}]));
        assert_eq!(out["setups"][1]["tools"], json!([{"number": 2, "diameter": 4.0}, {"number": 1, "diameter": 6.0}]));
        // One number is one tool in all of them.
        p["setups"][0]["operations"][0]["number"] = json!(7);
        p["setups"][1]["operations"][0]["number"] = json!(7);
        refused(&p, "T7 is 6 mm across in setup 1 and 4 mm in setup 2");
        p["setups"][1]["operations"][0] = json!({"operation": "chamfer", "tool": p["setups"][0]["operations"][0]["tool"], "cut": {"depth": 1, "step_down": 1, "safe_z": 5, "stepover": 0.4},
                   "outline": [[10, -10], [50, -10], [50, -30], [10, -30]], "side": "inside", "width": 1, "number": 7});
        refused(&p, "operations 1 of setup 1 and 1 of setup 2 both use T7");
    }

    #[test]
    fn setups_that_cannot_be_written_say_which_and_why() {
        let with = |key: &str, v: Value| {
            let mut p = both_sides();
            p[key] = v;
            p
        };
        refused(&with("setups", json!([])), "at least one");
        refused(&with("setups", json!(vec![json!({"operations": []}); 13])), "at most 12");
        refused(&with("path", json!(true)), "path");
        refused(&with("dialect", json!("fanuc")), "`dialect` is");
        let second = |v: Value| {
            let mut p = both_sides();
            p["setups"][1] = v;
            p
        };
        refused(&second(json!({"operations": []})), "setup 2: `operations` needs at least one operation");
        refused(&second(json!({"operations": [{"operation": "turning"}]})), "setup 2: operation 1 (turning): missing field `tool`");
        refused(&second(json!({"operations": both_sides()["setups"][0]["operations"], "stock": {"size": [1, 1], "thickness": 1}})), "stock");
        // A side of its own is a setup of its own: one program still holds the part one way.
        let ops = [&both_sides()["setups"][0]["operations"][0], &both_sides()["setups"][1]["operations"][0]].map(Value::clone);
        refused(&second(json!({"operations": ops})), "setup 2: operation 2 has the part's Z- up");
        let mut p = both_sides();
        p["setups"][1]["setup"] = json!({"wcs": 60});
        refused(&p, "setup 2: ");
    }

    #[test]
    fn a_setup_that_cannot_be_simulated_leaves_the_earlier_ones_theirs() {
        let mut p = both_sides();
        p["stock"] = json!({"min": [0, 0], "max": [60, 40], "thickness": 20});
        // Everything milled away: nothing is left to turn over.
        let mut face = op("facing", 12.0, json!({"rect": [-10, -10, 70, 50]}));
        face.as_object_mut().unwrap().remove("face_body");
        face["cut"]["depth"] = json!(20);
        p["setups"][0]["operations"] = json!([face]);
        let out = run(&mut part(), CMD, p);
        assert!((num(&out["setups"][0]["simulation"]["removed_mm3"]) - 48_000.0).abs() < 1.0);
        assert!(out["setups"][1]["simulation"]["error"].as_str().unwrap().contains("left nothing"));
        assert!(out["setups"][1]["gcode"].is_string());
    }
}
