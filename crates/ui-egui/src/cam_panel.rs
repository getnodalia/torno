//! The Manufacturing window: one 2.5D milling operation (facing, contour, pocket or drill) set up
//! with numbers, and the toolpath and G-code `cam.toolpath` returns for it. The ribbon's
//! Manufacture tab opens it (`ui.start` of `cam.toolpath`); `engine.execute` still only returns the
//! JSON. The result follows every edit of the fields. Nothing in the design changes, so closing the
//! window leaves no undo step. Outlines come from the rectangle or the hole list typed here; taking
//! them from sketches and faces is the next step.

use serde_json::{Value, json};

use crate::SolveApp;
use crate::ui_kit;

/// Lines of G-code shown before the list scrolls.
const CODE_ROWS: f32 = 10.0;
const OPERATIONS: [&str; 4] = ["facing", "contour", "pocket", "drill"];
const SIDES: [&str; 3] = ["outside", "inside", "on"];
const DIALECTS: [&str; 2] = ["iso", "grbl"];

/// The open window: what was typed, and what the command answered to it.
pub struct CamPanel {
    operation: usize,
    side: usize,
    dialect: usize,
    /// The rectangle to face, cut round or pocket: lower-left corner and size, mm.
    x: String,
    y: String,
    width: String,
    height: String,
    /// Hole centres for a drill: `x,y; x,y`, mm.
    holes: String,
    diameter: String,
    feed: String,
    plunge_feed: String,
    spindle_rpm: String,
    depth: String,
    step_down: String,
    safe_z: String,
    stepover: String,
    /// The last answer, or why there is none, with the fields it was made from.
    result: Option<(String, Result<Value, String>)>,
}

impl Default for CamPanel {
    fn default() -> Self {
        let s = |v: &str| v.to_string();
        Self {
            operation: 2,
            side: 0,
            dialect: 0,
            x: s("0"),
            y: s("0"),
            width: s("40"),
            height: s("30"),
            holes: s("10,10; 30,10; 30,20"),
            diameter: s("6"),
            feed: s("800"),
            plunge_feed: s("300"),
            spindle_rpm: s("8000"),
            depth: s("4"),
            step_down: s("2"),
            safe_z: s("5"),
            stepover: s("0.4"),
            result: None,
        }
    }
}

/// A number typed in a field: finite, or why not.
fn number(label: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{}: {}", torno_ui_text::tr_label(label), torno_ui_text::tr("ui.cam.not_a_number")))
}

/// Hole centres from `x,y; x,y`, at most [`MAX_HOLES`].
fn holes(text: &str) -> Result<Vec<[f64; 2]>, String> {
    const MAX_HOLES: usize = 1000;
    let mut out = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let mut xy = part.split(',');
        let (Some(x), Some(y), None) = (xy.next(), xy.next(), xy.next()) else {
            return Err(format!("{}: {part}", torno_ui_text::tr("ui.cam.bad_hole")));
        };
        out.push([number("Holes", x)?, number("Holes", y)?]);
        if out.len() > MAX_HOLES {
            return Err(torno_ui_text::tr("ui.cam.too_many_holes").to_string());
        }
    }
    Ok(out)
}

impl CamPanel {
    /// The `cam.toolpath` call the fields describe.
    fn params(&self) -> Result<Value, String> {
        let operation = OPERATIONS.get(self.operation).copied().unwrap_or("pocket");
        let mut p = json!({
            "operation": operation,
            "tool": {
                "diameter": number("Tool diameter", &self.diameter)?,
                "feed": number("Feed", &self.feed)?,
                "plunge_feed": number("Plunge feed", &self.plunge_feed)?,
                "spindle_rpm": number("Spindle speed", &self.spindle_rpm)?,
            },
            "cut": {
                "depth": number("Depth", &self.depth)?,
                "step_down": number("Step down", &self.step_down)?,
                "safe_z": number("Safe height", &self.safe_z)?,
                "stepover": number("Stepover", &self.stepover)?,
            },
            "dialect": DIALECTS.get(self.dialect).copied().unwrap_or("iso"),
            "name": operation,
        });
        if operation == "drill" {
            p["points"] = json!(holes(&self.holes)?);
        } else {
            let (x, y) = (number("X", &self.x)?, number("Y", &self.y)?);
            let (w, h) = (number("Width", &self.width)?, number("Height", &self.height)?);
            if w <= 0.0 || h <= 0.0 {
                return Err(torno_ui_text::tr("ui.cam.size_positive").to_string());
            }
            if operation == "facing" {
                p["rect"] = json!([x, y, x + w, y + h]);
            } else {
                p["outline"] = json!([[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
                if operation == "contour" {
                    p["side"] = json!(SIDES.get(self.side).copied().unwrap_or("outside"));
                }
            }
        }
        Ok(p)
    }

    /// A key that changes whenever any field does.
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.operation,
            self.side,
            self.dialect,
            self.x,
            self.y,
            self.width,
            self.height,
            self.holes,
            self.diameter,
            self.feed,
            self.plunge_feed,
            self.spindle_rpm,
            self.depth,
            self.step_down,
            self.safe_z,
            self.stepover
        )
    }
}

/// Open the window with its defaults.
pub fn open(app: &mut SolveApp) {
    let mut panel = CamPanel::default();
    recompute(app, &mut panel);
    app.cam_panel = Some(panel);
}

fn recompute(app: &mut SolveApp, panel: &mut CamPanel) {
    let key = panel.key();
    if panel.result.as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let result = panel.params().and_then(|p| app.session.execute("cam.toolpath", &p).map_err(|e| e.to_string()));
    panel.result = Some((key, result));
}

/// "1 234 moves" style numbers need no thousands logic: the report shows plain values.
fn stat(v: &Value, key: &str, unit: &str, digits: usize) -> String {
    match v[key].as_f64() {
        Some(n) => format!("{n:.digits$} {unit}"),
        None => "-".into(),
    }
}

fn duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn save(app: &mut SolveApp, gcode: String) {
    let ext = "nc";
    app.pick_save("toolpath.nc", &[ext], move |app, path| {
        let Some(path) = path else { return };
        if let Err(e) = std::fs::write(&path, gcode.as_bytes()) {
            let text = format!("{}: {e}", torno_ui_text::tr("ui.cam.save_failed"));
            app.set_status(text, true);
        }
    });
}

/// Draw the window when it is open. Called once per frame.
pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut panel) = app.cam_panel.take() else { return };
    let title = torno_ui_text::tr_label("Toolpath");
    let mut save_code: Option<String> = None;
    let (closed, action) = ui_kit::Window::new(egui::Id::unique("sc_cam_panel"), "measure", title)
        .fields()
        .actions("", torno_ui_text::tr("ui.close"), None)
        .show(ctx, true, |ui| {
            let ops: Vec<&str> = ["Facing", "Contour", "Pocket", "Drill"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
            ui_kit::choice_row(ui, torno_ui_text::tr_label("Operation"), "cam_operation", &mut panel.operation, &ops);
            let drill = panel.operation == 3;
            if drill {
                ui_kit::text_row(ui, torno_ui_text::tr_label("Holes"), &mut panel.holes, "x,y; x,y");
            } else {
                ui_kit::section_heading(ui, "Stock");
                for (label, value) in [("X", &mut panel.x), ("Y", &mut panel.y), ("Width", &mut panel.width), ("Height", &mut panel.height)] {
                    ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, "mm");
                }
            }
            if panel.operation == 1 {
                let sides: Vec<&str> = ["Outside", "Inside", "On the line"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
                ui_kit::choice_row(ui, torno_ui_text::tr_label("Side"), "cam_side", &mut panel.side, &sides);
            }
            ui_kit::section_heading(ui, "Tool");
            for (label, value, hint) in [
                ("Tool diameter", &mut panel.diameter, "mm"),
                ("Feed", &mut panel.feed, "mm/min"),
                ("Plunge feed", &mut panel.plunge_feed, "mm/min"),
                ("Spindle speed", &mut panel.spindle_rpm, "rpm"),
            ] {
                ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, hint);
            }
            ui_kit::section_heading(ui, "Cut");
            for (label, value, hint) in [
                ("Depth", &mut panel.depth, "mm"),
                ("Step down", &mut panel.step_down, "mm"),
                ("Safe height", &mut panel.safe_z, "mm"),
                ("Stepover", &mut panel.stepover, "0 - 0.5"),
            ] {
                ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, hint);
            }
            let dialects: Vec<&str> = ["ISO (Fanuc, LinuxCNC)", "GRBL"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
            ui_kit::choice_row(ui, torno_ui_text::tr_label("G-code"), "cam_dialect", &mut panel.dialect, &dialects);
            ui_kit::section_heading(ui, "Toolpath");
            match &panel.result {
                None => {}
                Some((_, Err(e))) => {
                    ui_kit::text(ui, e, ui_kit::Text::Error("cam_error"));
                }
                Some((_, Ok(v))) => {
                    let moves = v["moves"].as_u64().map_or_else(|| "-".to_string(), |m| m.to_string());
                    ui_kit::row(ui, torno_ui_text::tr_label("Moves"), |ui| ui_kit::text(ui, &moves, ui_kit::Text::Cell));
                    let cutting = stat(v, "cutting_length_mm", "mm", 0);
                    ui_kit::row(ui, torno_ui_text::tr_label("Cutting length"), |ui| ui_kit::text(ui, &cutting, ui_kit::Text::Cell));
                    let time = v["estimated_seconds"].as_f64().map_or_else(|| "-".to_string(), duration);
                    ui_kit::row(ui, torno_ui_text::tr_label("Estimated time"), |ui| ui_kit::text(ui, &time, ui_kit::Text::Cell));
                    let code = v["gcode"].as_str().unwrap_or_default();
                    egui::ScrollArea::vertical().max_height(ui_kit::row_height() * CODE_ROWS).show(ui, |ui| {
                        ui_kit::text(ui, code, ui_kit::Text::MonoNote("cam_gcode"));
                    });
                    if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Copy G-code"), "copy", true, false).clicked() {
                        ctx.copy_text(code.to_string());
                    }
                    if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Save G-code"), "save", true, false).clicked() {
                        save_code = Some(code.to_string());
                    }
                }
            }
        });
    if closed || action != ui_kit::Action::None {
        return;
    }
    recompute(app, &mut panel);
    app.cam_panel = Some(panel);
    if let Some(code) = save_code {
        save(app, code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_make_a_pocket() {
        let p = CamPanel::default().params().unwrap();
        assert_eq!(p["operation"], "pocket");
        assert_eq!(p["outline"].as_array().map(Vec::len), Some(4));
    }

    #[test]
    fn typed_numbers_are_checked_and_commas_are_decimal_points() {
        let mut p = CamPanel { diameter: "6,5".into(), ..CamPanel::default() };
        assert_eq!(p.params().unwrap()["tool"]["diameter"], json!(6.5));
        p.diameter = "abc".into();
        assert!(p.params().is_err());
        p.diameter = "nan".into();
        assert!(p.params().is_err(), "a non-finite number is refused");
        p.diameter = "6".into();
        p.width = "0".into();
        assert!(p.params().is_err(), "a rectangle needs a size");
    }

    #[test]
    fn holes_parse_and_refuse_junk() {
        assert_eq!(holes("1,2; 3,4").unwrap(), vec![[1.0, 2.0], [3.0, 4.0]]);
        assert!(holes("1,2,3").is_err());
        assert!(holes("1").is_err());
        assert!(holes(&"1,1;".repeat(1001)).is_err());
        assert!(holes("").unwrap().is_empty());
    }

    #[test]
    fn each_operation_is_described_and_runs() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        for operation in 0..OPERATIONS.len() {
            for side in 0..SIDES.len() {
                let panel = CamPanel { operation, side, ..CamPanel::default() };
                let call = panel.params().unwrap();
                let r = h.app.session.execute("cam.toolpath", &call).unwrap();
                assert!(r["gcode"].as_str().is_some_and(|g| g.contains("G0")), "{operation} {side}");
            }
        }
    }

    #[test]
    fn the_ribbon_button_opens_the_window_and_closing_changes_nothing() {
        use serde_json::json;
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let undo = h.app.session.undo.len();
        h.step(&json!({"start": "cam.toolpath"})).unwrap();
        h.frames(3);
        let panel = h.app.cam_panel.as_ref().expect("opened");
        assert!(matches!(panel.result, Some((_, Ok(_)))), "the first answer is already there");
        h.step(&json!({"click": {"handle": "dialog:cancel"}})).unwrap();
        h.frames(2);
        assert!(h.app.cam_panel.is_none());
        assert_eq!(h.app.session.undo.len(), undo);
    }
}
