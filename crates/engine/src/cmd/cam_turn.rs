// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cam.turn`: facing, roughing, finishing, threading and parting off a part on a lathe
//! (`nodalia-cam`),
//! from a profile given in the call or drawn as a half section in a sketch. It changes nothing,
//! so it has no undo step.

use nodalia_cam::{Bar, CamError, Move, THREAD_DEPTH, Thread, TurnCut, TurnStep, TurnTool, Turning};
use serde::Deserialize;
use serde_json::{Value, json};
use torno_geom::prelude::*;

use super::CommandSpec;
use super::cam::RAPID;
use crate::params::bad;
use crate::{Result, Session};

const CMD: &str = "cam.turn";

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Turning", turn)
    .at("MANUFACTURE", "TURNING")
    .icon("revolve")
    .noundo()
    .read_only()
    .any_part()
    .params(
        "bar: {diameter, face? (mm standing in front of the finished front face, default 1)}; \
         profile: [[z, diameter], …] (mm, from the front face at z 0 toward the chuck, z never growing) or sketch (an id or name) with loop? (the index of one closed profile, default 0): a half section whose x is the part's axis, front at its greatest, and whose y is the radius; \
         tool: {feed (mm a turn), rpm, nose? (its radius, mm, default 0.8), number? (turret station, default 1)}; finish_tool? (as tool; default the same one); \
         cut?: {depth? (most per pass on the radius and the end, mm, default 1.5), allowance? (left for finishing, default 0.3), clearance? (default 2)}; \
         operations?: [\"face\", \"rough\", \"finish\", \"thread\", \"part\"] (default the first three, and \"thread\" when `thread` is given; run in that order); \
         thread: {diameter (mm, what the blank is turned to), pitch (mm), length (mm toward the chuck), start? (z, default 0), passes? (before the spring pass)} for \"thread\": an external single-start ISO metric thread; thread_tool?: {rpm (default half the tool's), number? (default 4)}; part_tool: {width, feed, rpm, number? (default 3)} for \"part\"; name?; path? (true also returns the moves: path [{operation, cutting, points: [[z, diameter], …]}]) \
         → gcode (a lathe program: diameters in X, G99 feed a turn, G97 spindle speed), profile [[z, diameter]], operations [{name, moves, cutting_length_mm, estimated_seconds}], moves, cutting_length_mm, estimated_seconds (travel at 5000 mm/min), left_mm3 (grooves and undercuts it cannot reach), simulation {removed_mm3, gouge_mm, residual_mm, rapid_in_material} (threads are not simulated), thread? {depth_mm, minor_diameter, passes}",
    )];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BarIn {
    diameter: f64,
    face: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolIn {
    feed: f64,
    rpm: f64,
    nose: Option<f64>,
    number: Option<u32>,
}

impl ToolIn {
    fn tool(&self) -> TurnTool {
        TurnTool { nose: self.nose.unwrap_or(0.8), feed: self.feed, rpm: self.rpm, number: self.number.unwrap_or(1) }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartIn {
    width: f64,
    feed: f64,
    rpm: f64,
    number: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadIn {
    diameter: f64,
    pitch: f64,
    length: f64,
    start: Option<f64>,
    passes: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadToolIn {
    rpm: f64,
    number: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CutIn {
    depth: Option<f64>,
    allowance: Option<f64>,
    clearance: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    bar: BarIn,
    profile: Option<Vec<[f64; 2]>>,
    sketch: Option<Value>,
    #[serde(rename = "loop")]
    loop_index: Option<usize>,
    tool: ToolIn,
    finish_tool: Option<ToolIn>,
    part_tool: Option<PartIn>,
    thread: Option<ThreadIn>,
    thread_tool: Option<ThreadToolIn>,
    #[serde(default)]
    cut: CutIn,
    operations: Option<Vec<String>>,
    name: Option<String>,
    path: Option<bool>,
}

/// The profile as `[z, radius]`: typed as diameters, or the upper side of a sketch's loop.
fn profile_of(s: &Session, i: &In) -> Result<Vec<[f64; 2]>> {
    match (&i.profile, &i.sketch) {
        (Some(p), None) => {
            if i.loop_index.is_some() {
                return Err(bad(CMD, "`loop` needs a `sketch`"));
            }
            Ok(p.iter().map(|q| [q[0], q[1] / 2.0]).collect())
        }
        (None, Some(key)) => {
            let id = super::features::sketch_id(s, Some(key), CMD, "sketch")?;
            let state = s.model.state();
            let ss = state.sketch(id).ok_or_else(|| bad(CMD, "that sketch is not part of the model yet (it is rolled back)"))?;
            let drawn = torno_sketch::find_drawn_profiles(&ss.sketch);
            let profiles = if drawn.is_empty() { &ss.profiles } else { &drawn };
            let n = i.loop_index.unwrap_or(0);
            let one = profiles
                .get(n)
                .ok_or_else(|| bad(CMD, format!("sketch `{}` has {} closed profile(s); `loop` {n} does not exist", ss.name, profiles.len())))?;
            let ring: Vec<[f64; 2]> = one.region.outer.polyline(super::cam_sketch::TOLERANCE).iter().map(|q| [q.x, q.y]).collect();
            nodalia_cam::turn_outline(&ring).map_err(|e| bad(CMD, e.to_string()))
        }
        _ => Err(bad(CMD, "give the outline as `profile` or as a `sketch`, one of the two")),
    }
}

/// The operations asked for, in the order a lathe runs them.
fn wanted(i: &In) -> Result<Vec<&'static str>> {
    const ALL: [&str; 5] = ["face", "rough", "finish", "thread", "part"];
    let Some(asked) = &i.operations else {
        let thread = i.thread.is_some().then_some("thread");
        return Ok(["face", "rough", "finish"].into_iter().chain(thread).collect());
    };
    if let Some(other) = asked.iter().find(|o| !ALL.contains(&o.as_str())) {
        return Err(bad(CMD, format!("`operations` are \"face\", \"rough\", \"finish\", \"thread\" and \"part\", not \"{other}\"")));
    }
    let out: Vec<_> = ALL.into_iter().filter(|o| asked.iter().any(|a| a == o)).collect();
    if out.is_empty() {
        return Err(bad(CMD, "`operations` names none"));
    }
    Ok(out)
}

fn turn(s: &mut Session, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let bar = Bar { diameter: i.bar.diameter, face: i.bar.face.unwrap_or(1.0) };
    let cut = TurnCut { depth: i.cut.depth.unwrap_or(1.5), allowance: i.cut.allowance.unwrap_or(0.3), clearance: i.cut.clearance.unwrap_or(2.0) };
    let profile = profile_of(s, &i)?;
    let roughing = i.tool.tool();
    let finishing = i.finish_tool.as_ref().map_or(roughing, ToolIn::tool);
    let operations = wanted(&i)?;
    let refused = |e: CamError| bad(CMD, e.to_string());
    let mut made: Vec<(&str, TurnTool, Turning)> = Vec::new();
    for op in operations {
        super::cam::still_wanted(CMD)?;
        let (tool, turning) = match op {
            "face" => (roughing, nodalia_cam::turn_face(&roughing, &cut, &bar)),
            "rough" => (roughing, nodalia_cam::turn_rough(&roughing, &cut, &bar, &profile)),
            "finish" => (finishing, nodalia_cam::turn_finish(&finishing, &cut, &bar, &profile)),
            "thread" => {
                let t = i.thread.as_ref().ok_or_else(|| bad(CMD, "\"thread\" needs a `thread`"))?;
                let station = i.thread_tool.as_ref().and_then(|x| x.number).unwrap_or(4);
                let rpm = i.thread_tool.as_ref().map_or(roughing.rpm / 2.0, |x| x.rpm);
                // The pitch is its feed; a threading insert's nose is not modelled.
                let tool = TurnTool { nose: 0.0, feed: t.pitch, rpm, number: station };
                if [roughing.number, finishing.number].contains(&tool.number) {
                    return Err(bad(CMD, "the threading tool needs its own turret station"));
                }
                let from = t.start.unwrap_or(0.0);
                let thread = Thread { diameter: t.diameter, pitch: t.pitch, from, to: from - t.length, passes: t.passes };
                (tool, nodalia_cam::turn_thread(&tool, &cut, &bar, &profile, &thread))
            }
            _ => {
                let blade = i.part_tool.as_ref().ok_or_else(|| bad(CMD, "\"part\" needs a `part_tool`"))?;
                let tool = TurnTool { nose: 0.0, feed: blade.feed, rpm: blade.rpm, number: blade.number.unwrap_or(3) };
                let taken = [roughing.number, finishing.number].into_iter().chain(made.iter().map(|m| m.1.number)).any(|n| n == tool.number);
                if taken {
                    return Err(bad(CMD, "the parting blade needs its own turret station"));
                }
                (tool, nodalia_cam::turn_part(&tool, &cut, &bar, &profile, blade.width))
            }
        };
        made.push((op, tool, turning.map_err(refused)?));
    }
    if i.part_tool.is_some() && !made.iter().any(|m| m.0 == "part") {
        return Err(bad(CMD, "`part_tool` applies to the \"part\" operation"));
    }
    if i.thread.is_some() && !made.iter().any(|m| m.0 == "thread") {
        return Err(bad(CMD, "`thread` applies to the \"thread\" operation"));
    }
    if i.thread_tool.is_some() && i.thread.is_none() {
        return Err(bad(CMD, "`thread_tool` needs a `thread`"));
    }
    let steps: Vec<_> = made.iter().map(|(name, tool, t)| TurnStep { tool, path: &t.path, threading: *name == "thread" }).collect();
    let gcode = nodalia_cam::post_turn(i.name.as_deref().unwrap_or("turning"), &steps).map_err(refused)?;
    let paths: Vec<_> = made.iter().filter(|m| m.0 != "thread").map(|(_, tool, t)| (&t.path, tool.nose)).collect();
    let report = nodalia_cam::turn_simulation(&bar, &profile, &paths).map_err(refused)?;
    let operations: Vec<Value> = made
        .iter()
        .map(|(name, _, t)| {
            json!({"name": name, "moves": t.path.moves.len(), "cutting_length_mm": t.path.cutting_length(), "estimated_seconds": t.path.estimated_seconds(RAPID)})
        })
        .collect();
    let mut out = json!({
        "gcode": gcode,
        "profile": profile.iter().map(|q| [q[0], 2.0 * q[1]]).collect::<Vec<_>>(),
        "operations": operations,
        "moves": made.iter().map(|m| m.2.path.moves.len()).sum::<usize>(),
        "cutting_length_mm": made.iter().map(|m| m.2.path.cutting_length()).sum::<f64>(),
        "estimated_seconds": made.iter().map(|m| m.2.path.estimated_seconds(RAPID)).sum::<f64>(),
        "left_mm3": made.iter().map(|m| m.2.left_mm3).fold(0.0, f64::max),
        "simulation": {
            "removed_mm3": report.removed_mm3,
            "gouge_mm": report.gouge,
            "residual_mm": report.residual,
            "rapid_in_material": report.rapids_in_material,
        },
    });
    if let (Some(t), Some(m)) = (&i.thread, made.iter().find(|m| m.0 == "thread")) {
        let depth = THREAD_DEPTH * t.pitch;
        let passes = m.2.path.moves.iter().filter(|m| !matches!(m, Move::Rapid(_))).count();
        out["thread"] = json!({"depth_mm": depth, "minor_diameter": t.diameter - 2.0 * depth, "passes": passes});
    }
    if i.path == Some(true) {
        out["path"] = drawn(&made);
    }
    Ok(out)
}

/// The moves as runs of `[z, diameter]`, cutting or not.
fn drawn(made: &[(&str, TurnTool, Turning)]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for (name, _, t) in made {
        let mut run: Vec<[f64; 2]> = Vec::new();
        let mut cutting = false;
        for m in &t.path.moves {
            let to = m.end();
            let point = [to[2], 2.0 * to[0]];
            let cuts = !matches!(m, Move::Rapid(_));
            if cuts != cutting && !run.is_empty() {
                let from = run.last().copied().unwrap_or(point);
                if run.len() > 1 {
                    out.push(json!({"operation": name, "cutting": cutting, "points": run}));
                }
                run = vec![from];
            }
            cutting = cuts;
            run.push(point);
        }
        if run.len() > 1 {
            out.push(json!({"operation": name, "cutting": cutting, "points": run}));
        }
    }
    Value::Array(out)
}

#[cfg(test)]
#[path = "cam_turn_tests.rs"]
mod tests;
