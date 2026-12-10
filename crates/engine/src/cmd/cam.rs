//! `cam.toolpath`: the toolpath and G-code of one 2.5D milling operation (facing, contour, pocket
//! or drill) from outlines, a tool and cut settings given in the call (`nodalia-cam`). It reads
//! no part of the design yet: taking outlines from sketches and faces is the Manufacturing
//! workspace's next step. Nothing is changed, so it has no undo step.

use nodalia_cam::{CamError, Cut, Dialect, Side, Tool};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::bad;
use crate::{Result, Session};

const CMD: &str = "cam.toolpath";

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Toolpath", run).at("MANUFACTURE", "TOOLPATH").icon("measure").noundo().read_only().any_part().params(
    "operation: \"facing\" | \"contour\" | \"pocket\" | \"drill\"; tool: {diameter, feed, plunge_feed, spindle_rpm} (mm, mm/min, rev/min); \
     cut: {depth, step_down, safe_z, stepover (0 to 0.5 of the diameter)} (mm; the stock top is z 0); facing: rect [min_x, min_y, max_x, max_y]; \
     contour/pocket: outline [[x, y], …] (flattened, mm), contour also side \"inside\" | \"outside\" | \"on\" (default outside), pocket also islands [[[x, y], …], …]; \
     drill: points [[x, y], …], peck? (mm, default the step down); dialect? \"iso\" (default) | \"grbl\"; name? (a comment line) \
     → gcode, moves, cutting_length_mm, estimated_seconds (travel at 5000 mm/min), min_z",
)];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolIn {
    diameter: f64,
    feed: f64,
    plunge_feed: f64,
    spindle_rpm: f64,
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
struct In {
    operation: String,
    tool: ToolIn,
    cut: CutIn,
    rect: Option<[f64; 4]>,
    outline: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    islands: Vec<Vec<[f64; 2]>>,
    side: Option<String>,
    points: Option<Vec<[f64; 2]>>,
    peck: Option<f64>,
    dialect: Option<String>,
    name: Option<String>,
}

fn run(_s: &mut Session, p: &Value) -> Result<Value> {
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let tool = Tool { diameter: i.tool.diameter, feed: i.tool.feed, plunge_feed: i.tool.plunge_feed, spindle_rpm: i.tool.spindle_rpm };
    let cut = Cut { depth: i.cut.depth, step_down: i.cut.step_down, safe_z: i.cut.safe_z, stepover: i.cut.stepover };
    let need = |what: &str| bad(CMD, format!("`{}` needs {what}", i.operation));
    let fail = |e: CamError| bad(CMD, e.to_string());
    let path = match i.operation.as_str() {
        "facing" => nodalia_cam::facing(&tool, &cut, i.rect.ok_or_else(|| need("`rect`"))?),
        "contour" => {
            let side = match i.side.as_deref().unwrap_or("outside") {
                "inside" => Side::Inside,
                "outside" => Side::Outside,
                "on" => Side::On,
                other => return Err(bad(CMD, format!("`side` is \"inside\", \"outside\" or \"on\", not \"{other}\""))),
            };
            nodalia_cam::contour(&tool, &cut, i.outline.as_deref().ok_or_else(|| need("`outline`"))?, side)
        }
        "pocket" => nodalia_cam::pocket(&tool, &cut, i.outline.as_deref().ok_or_else(|| need("`outline`"))?, &i.islands),
        "drill" => nodalia_cam::drill(&tool, &cut, i.points.as_deref().ok_or_else(|| need("`points`"))?, i.peck.unwrap_or(cut.step_down)),
        other => return Err(bad(CMD, format!("`operation` is \"facing\", \"contour\", \"pocket\" or \"drill\", not \"{other}\""))),
    }
    .map_err(fail)?;
    let dialect = match i.dialect.as_deref().unwrap_or("iso") {
        "iso" => Dialect::Iso,
        "grbl" => Dialect::Grbl,
        other => return Err(bad(CMD, format!("`dialect` is \"iso\" or \"grbl\", not \"{other}\""))),
    };
    let name = i.name.unwrap_or_else(|| i.operation.clone());
    Ok(json!({
        "gcode": nodalia_cam::post(&name, &tool, &path, cut.safe_z, dialect),
        "moves": path.moves.len(),
        "cutting_length_mm": path.cutting_length(),
        "estimated_seconds": path.estimated_seconds(5000.0),
        "min_z": path.min_z(),
    }))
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
}
