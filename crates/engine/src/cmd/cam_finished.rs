//! What the simulated setups of `cam.job` and `cam.setups` left, against the body the part should be:
//! material still to take off and cuts into the part, with where they are in the design.

use serde_json::{Value, json};
use torno_kernel::{Body, MeshTolerance};

use super::cam::Simulated;
use crate::params::bad;
use crate::{Result, Session};

/// The body named by `part`.
pub(super) fn part(s: &Session, cmd: &str, name: Option<&str>, stock: bool) -> Result<Option<Body>> {
    let Some(name) = name else { return Ok(None) };
    if !stock {
        return Err(bad(cmd, "`part` needs a `stock`: what is left of it is what is compared"));
    }
    let state = s.world_state()?;
    let body = state.body(name).ok_or_else(|| bad(cmd, format!("there is no body called \"{name}\"")))?;
    Ok(Some(body.body.clone()))
}

/// How what the setups left differs from `part`; a simulation or a part that can't be compared says so
/// in the answer, as a simulation that fails does.
pub(super) fn compare(part: &Body, simulated: &[Simulated]) -> Value {
    against(part, simulated).unwrap_or_else(|error| json!({"error": error}))
}

fn against(part: &Body, simulated: &[Simulated]) -> std::result::Result<Value, String> {
    let left: Vec<_> = simulated.iter().filter_map(|s| s.left.clone()).collect();
    if left.len() != simulated.len() {
        return Err("The simulation did not finish, so there is nothing to compare with the part.".to_string());
    }
    let cell = left.first().map_or(1.0, |(_, sim)| sim.cell_size());
    // Round walls are given by flat facets: they must be much finer than a cell.
    let mesh = part.mesh(&MeshTolerance::chord(cell / 8.0)).map_err(|e| e.to_string())?;
    let points: Vec<[f64; 3]> = mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
    let surface = nodalia_cam::Surface { points: &points, triangles: &mesh.triangles };
    let f = nodalia_cam::finished(&left, &surface, &|| !torno_doc::progress::cancelled()).map_err(|e| e.to_string())?;
    Ok(json!({
        "left_mm3": f.left_mm3,
        "left_at": f.left_at,
        "gouged_mm3": f.gouged_mm3,
        "gouged_at": f.gouged_at,
        "gouged_setup": f.gouged_in.map(|n| n + 1),
        "outside_block": f.outside_block,
        "tolerance_mm": f.tolerance_mm,
    }))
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

    /// A block 60 x 40 x 20 with its corner at the origin, a pocket 40 x 20 and 8 deep in its top, one
    /// of 40 x 20 and 6 deep in its underside, and a hole 11 mm across between them.
    fn tray() -> Session {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run(&mut s, "solid.box", json!({"length": 40, "width": 20, "height": 8, "corner": [10, 10, 12], "operation": "cut", "targets": ["Part"]}));
        run(&mut s, "solid.box", json!({"length": 40, "width": 20, "height": 6, "corner": [10, 10, 0], "operation": "cut", "targets": ["Part"]}));
        run(&mut s, "solid.cylinder", json!({"base": [30, 20, 0], "diameter": 11, "height": 20, "operation": "cut", "targets": ["Part"]}));
        s
    }

    fn op(operation: &str, more: Value) -> Value {
        let mut p = json!({"operation": operation, "tool": {"diameter": 6, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"step_down": 2, "safe_z": 5, "stepover": 0.4}, "face_body": "Part"});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    }

    /// The top pocket and the hole, then the part turned over for the pocket underneath.
    fn both_sides() -> Value {
        json!({
            "stock": {"size": [60, 40], "thickness": 20},
            "part": "Part",
            "setups": [
                {"operations": [op("pocket", json!({"face": [15, 20, 12]})), op("bore", json!({"face": [15, 20, 12]}))]},
                {"operations": [op("pocket", json!({"face": [15, 20, 6]}))]},
            ]
        })
    }

    /// What a 6 mm tool can't reach in the four corners of the two pockets.
    const CORNERS: f64 = (4.0 - std::f64::consts::PI) * 9.0 * 14.0;

    #[test]
    fn a_part_milled_from_both_sides_lacks_only_what_the_tool_cannot_reach() {
        let out = run(&mut tray(), "cam.setups", both_sides());
        let f = &out["finished"];
        let left = num(&f["left_mm3"]);
        assert!(left > 0.2 * CORNERS && left < CORNERS, "{left} of {CORNERS}");
        let at: Vec<f64> = f["left_at"].as_array().unwrap().iter().map(num).collect();
        assert!((at[0] - 30.0).abs() > 17.0 && (at[1] - 20.0).abs() > 7.0, "in a corner: {at:?}");
        assert_eq!((&f["gouged_mm3"], &f["gouged_at"], &f["gouged_setup"]), (&json!(0.0), &Value::Null, &Value::Null), "{f}");
        assert_eq!((&f["outside_block"], &f["tolerance_mm"]), (&json!(false), &out["setups"][0]["simulation"]["cell_mm"]));
        // Without the part nothing is compared.
        let mut p = both_sides();
        p.as_object_mut().unwrap().remove("part");
        assert!(run(&mut tray(), "cam.setups", p).get("finished").is_none());
    }

    #[test]
    fn a_cut_into_the_part_names_its_setup_and_its_place() {
        let mut p = both_sides();
        p["setups"][1]["operations"][0]["cut"]["depth"] = json!(8);
        let f = run(&mut tray(), "cam.setups", p)["finished"].clone();
        // 2 mm too deep, over the pocket's floor round the hole.
        let floor = 40.0 * 20.0 - (4.0 - std::f64::consts::PI) * 9.0 - std::f64::consts::PI * 5.5 * 5.5;
        assert!((num(&f["gouged_mm3"]) / (floor * 1.8) - 1.0).abs() < 0.06, "{f}");
        assert_eq!(f["gouged_setup"], json!(2));
        let z = num(&f["gouged_at"][2]);
        assert!(z > 6.0 && z < 8.0, "{f}");
    }

    #[test]
    fn one_job_is_compared_too() {
        let job = json!({"stock": {"size": [60, 40], "thickness": 20}, "part": "Part", "operations": both_sides()["setups"][0]["operations"]});
        let f = run(&mut tray(), "cam.job", job)["finished"].clone();
        // The whole pocket underneath is still to be cut, less the hole through it.
        let under = 800.0 * 6.0 - std::f64::consts::PI * 5.5 * 5.5 * 6.0;
        assert!((num(&f["left_mm3"]) / under - 1.0).abs() < 0.08, "{f} against {under}");
        assert_eq!(f["gouged_mm3"], json!(0.0));
        // A block lower than the part.
        let low = json!({"stock": {"size": [60, 40], "thickness": 15}, "part": "Part", "operations": both_sides()["setups"][0]["operations"]});
        assert_eq!(run(&mut tray(), "cam.job", low)["finished"]["outside_block"], json!(true));
    }

    #[test]
    fn a_part_that_cannot_be_compared_says_why() {
        let refused = |p: &Value, why: &str| {
            let e = tray().execute("cam.setups", p).unwrap_err().to_string();
            assert!(e.contains(why), "`{why}` is not in: {e}");
        };
        let mut p = both_sides();
        p["part"] = json!("Lid");
        refused(&p, "no body called \"Lid\"");
        let mut p = both_sides();
        p.as_object_mut().unwrap().remove("stock");
        refused(&p, "needs a `stock`");
        // A cell too fine to simulate with leaves the programs, and nothing to compare.
        let mut p = both_sides();
        p["cell"] = json!(0.01);
        let out = run(&mut tray(), "cam.setups", p);
        assert!(out["finished"]["error"].as_str().unwrap().contains("did not finish"), "{}", out["finished"]);
        assert!(out["setups"][0]["gcode"].is_string());
    }
}
