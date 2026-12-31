// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Turning window of the Manufacture workspace: a bar, a profile typed or taken from a half
//! section drawn in a sketch, a tool and how it cuts; `cam.turn` answers with the program, its
//! simulation and the side view drawn here. Nothing in the design changes.

use egui::{Color32, Pos2, Rect, Sense, Stroke};
use serde_json::{Value, json};
use torno_engine::cmd::cam_sketch;
use torno_theme::Tokens;

use crate::SolveApp;
use crate::cam_work::{Later, line_starts, lines};
use crate::ui_kit;

/// Lines of the program shown before the list scrolls.
const CODE_ROWS: f32 = 8.0;
/// Height of the side view.
const VIEW_HEIGHT: f32 = 220.0;
/// Most points typed into a profile.
const MAX_TYPED: usize = 200;

/// Everything typed or chosen. The answer is a function of these and the design.
#[derive(Clone, Debug, PartialEq)]
struct Fields {
    diameter: String,
    face: String,
    /// The sketch the half section is drawn in, or none for the typed profile.
    sketch: Option<u64>,
    /// `z,diameter; z,diameter`, mm, from the front face toward the chuck.
    profile: String,
    nose: String,
    feed: String,
    rpm: String,
    depth: String,
    allowance: String,
    clearance: String,
    part: bool,
    blade: String,
    thread: bool,
    thread_diameter: String,
    pitch: String,
    thread_length: String,
    bore: bool,
    drilled: String,
    bore_diameter: String,
    bore_depth: String,
    /// The smallest hole the boring bar enters.
    bore_room: String,
}

impl Default for Fields {
    fn default() -> Self {
        let s = str::to_string;
        Self {
            diameter: s("50"),
            face: s("1"),
            sketch: None,
            profile: s("0,20; -20,20; -20,40; -40,40"),
            nose: s("0.8"),
            feed: s("0.2"),
            rpm: s("1200"),
            depth: s("1.5"),
            allowance: s("0.3"),
            clearance: s("2"),
            part: false,
            blade: s("3"),
            thread: false,
            // M20 x 2.5 on the sample shaft, ending clear of its shoulder.
            thread_diameter: s("20"),
            pitch: s("2.5"),
            thread_length: s("15"),
            bore: false,
            // Inside the sample shaft's 20 mm end.
            drilled: s("10"),
            bore_diameter: s("14"),
            bore_depth: s("15"),
            bore_room: s("8"),
        }
    }
}

/// A typed number; a comma reads as the decimal point, as in the rest of the workspace.
fn number(key: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{}: {}", torno_ui_text::tr(key), torno_ui_text::tr("ui.cam.not_a_number")))
}

/// `z,d; z,d; …`, with a point as the decimal mark.
fn typed_profile(text: &str) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    for pair in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let wrong = || format!("{}: {pair}", torno_ui_text::tr("ui.turn.bad_point"));
        let mut it = pair.split(',');
        let (Some(z), Some(d), None) = (it.next(), it.next(), it.next()) else { return Err(wrong()) };
        out.push([number("ui.turn.profile", z)?, number("ui.turn.profile", d)?]);
        if out.len() > MAX_TYPED {
            return Err(wrong());
        }
    }
    Ok(out)
}

impl Fields {
    /// The call to `cam.turn`, or what is wrong with a field.
    fn params(&self) -> Result<Value, String> {
        let n = number;
        let mut operations = vec!["face", "rough", "finish"];
        let mut call = json!({
            "bar": {"diameter": n("ui.turn.diameter", &self.diameter)?, "face": n("ui.turn.face", &self.face)?},
            "tool": {"nose": n("ui.turn.nose", &self.nose)?, "feed": n("ui.turn.feed", &self.feed)?, "rpm": n("ui.turn.rpm", &self.rpm)?},
            "cut": {"depth": n("ui.turn.depth", &self.depth)?, "allowance": n("ui.turn.allowance", &self.allowance)?, "clearance": n("ui.turn.clearance", &self.clearance)?},
            "path": true,
        });
        match self.sketch {
            Some(id) => call["sketch"] = json!(id),
            None => call["profile"] = json!(typed_profile(&self.profile)?),
        }
        if self.thread {
            operations.push("thread");
            call["thread"] = json!({"diameter": n("ui.turn.thread_diameter", &self.thread_diameter)?, "pitch": n("ui.turn.pitch", &self.pitch)?, "length": n("ui.turn.thread_length", &self.thread_length)?});
        }
        if self.bore {
            operations.extend(["bore_rough", "bore_finish"]);
            call["bore"] = json!({"drilled": n("ui.turn.drilled", &self.drilled)?});
            // A sketched section carries its own bore.
            if self.sketch.is_none() {
                let (d, depth) = (n("ui.turn.bore_diameter", &self.bore_diameter)?, n("ui.turn.bore_depth", &self.bore_depth)?);
                call["bore"]["profile"] = json!([[0.0, d], [-depth, d]]);
            }
            call["bore_tool"] = json!({"min_diameter": n("ui.turn.bore_room", &self.bore_room)?});
        }
        if self.part {
            operations.push("part");
            let blade = n("ui.turn.blade", &self.blade)?;
            call["part_tool"] = json!({"width": blade, "feed": n("ui.turn.feed", &self.feed)? / 4.0, "rpm": n("ui.turn.rpm", &self.rpm)? / 2.0});
        }
        call["operations"] = json!(operations);
        Ok(call)
    }
}

/// What the answer depends on: the fields and the design.
type Key = (Fields, u64, usize);

/// The answer and where each line of its program starts.
type Worked = (Result<Value, String>, Vec<usize>);

#[derive(Default)]
pub struct TurnPanel {
    fields: Fields,
    open: bool,
    later: Later<Key, Worked>,
    result: Option<(Key, Worked)>,
}

impl TurnPanel {
    /// Works the answer out again when something it depends on changed.
    fn work_out(&mut self, app: &SolveApp) {
        let key = (self.fields.clone(), app.session.revision, std::sync::Arc::as_ptr(&app.session.doc).addr());
        if self.result.as_ref().is_some_and(|(k, _)| *k == key) {
            self.later.stop();
            return;
        }
        let worked = match key.0.params() {
            Ok(params) => {
                let mut design = app.session.scratch();
                self.later.answer(key.clone(), move || {
                    let result = design.execute("cam.turn", &params).map_err(|e| e.to_string());
                    let starts = result.as_ref().ok().and_then(|v| v["gcode"].as_str()).map(line_starts).unwrap_or_default();
                    (result, starts)
                })
            }
            Err(e) => {
                self.later.stop();
                Some((Err(e), Vec::new()))
            }
        };
        if let Some(worked) = worked {
            self.result = Some((key, worked));
        }
    }

    /// Whether the answer on show is the one of what is typed now.
    fn current(&self, app: &SolveApp) -> bool {
        let at = std::sync::Arc::as_ptr(&app.session.doc).addr();
        self.result.as_ref().is_some_and(|(k, _)| k.0 == self.fields && k.1 == app.session.revision && k.2 == at)
    }
}

/// Opens the window, keeping what was typed the last time.
pub fn open(app: &mut SolveApp) {
    let mut panel = app.turn_panel.take().unwrap_or_default();
    panel.open = true;
    panel.work_out(app);
    app.turn_panel = Some(panel);
}

fn form(ui: &mut egui::Ui, f: &mut Fields, sketches: &[(u64, String)]) {
    let tr = torno_ui_text::tr;
    ui_kit::section_heading(ui, tr("ui.turn.bar"));
    ui_kit::text_row(ui, tr("ui.turn.diameter"), &mut f.diameter, "mm");
    ui_kit::text_row(ui, tr("ui.turn.face"), &mut f.face, "mm");
    let mut names = vec![tr("ui.turn.typed").to_string()];
    names.extend(sketches.iter().map(|s| s.1.clone()));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut from = f.sketch.and_then(|id| sketches.iter().position(|s| s.0 == id)).map_or(0, |n| n + 1);
    ui_kit::choice_row(ui, tr("ui.turn.profile_from"), "turn_from", &mut from, &names);
    f.sketch = from.checked_sub(1).and_then(|n| sketches.get(n)).map(|s| s.0);
    if f.sketch.is_none() {
        ui_kit::text_row(ui, tr("ui.turn.profile"), &mut f.profile, "z,d; z,d");
    } else {
        ui_kit::text(ui, tr("ui.turn.sketch_note"), ui_kit::Text::Note("turn_sketch_note"));
    }
    ui_kit::section_heading(ui, tr("ui.turn.tool"));
    ui_kit::text_row(ui, tr("ui.turn.nose"), &mut f.nose, "mm");
    ui_kit::text_row(ui, tr("ui.turn.feed"), &mut f.feed, "mm");
    ui_kit::text_row(ui, tr("ui.turn.rpm"), &mut f.rpm, "rpm");
    ui_kit::section_heading(ui, tr("ui.turn.cutting"));
    ui_kit::text_row(ui, tr("ui.turn.depth"), &mut f.depth, "mm");
    ui_kit::text_row(ui, tr("ui.turn.allowance"), &mut f.allowance, "mm");
    ui_kit::text_row(ui, tr("ui.turn.clearance"), &mut f.clearance, "mm");
    ui_kit::checkbox(ui, tr("ui.turn.bore"), &mut f.bore);
    if f.bore {
        ui_kit::text_row(ui, tr("ui.turn.drilled"), &mut f.drilled, "mm");
        if f.sketch.is_none() {
            ui_kit::text_row(ui, tr("ui.turn.bore_diameter"), &mut f.bore_diameter, "mm");
            ui_kit::text_row(ui, tr("ui.turn.bore_depth"), &mut f.bore_depth, "mm");
        }
        ui_kit::text_row(ui, tr("ui.turn.bore_room"), &mut f.bore_room, "mm");
        ui_kit::text(ui, tr("ui.turn.bore_note"), ui_kit::Text::Note("turn_bore_note"));
    }
    ui_kit::checkbox(ui, tr("ui.turn.thread"), &mut f.thread);
    if f.thread {
        ui_kit::text_row(ui, tr("ui.turn.thread_diameter"), &mut f.thread_diameter, "mm");
        ui_kit::text_row(ui, tr("ui.turn.pitch"), &mut f.pitch, "mm");
        ui_kit::text_row(ui, tr("ui.turn.thread_length"), &mut f.thread_length, "mm");
    }
    ui_kit::checkbox(ui, tr("ui.turn.part"), &mut f.part);
    if f.part {
        ui_kit::text_row(ui, tr("ui.turn.blade"), &mut f.blade, "mm");
    }
}

/// A `[z, diameter]` pair of an answer.
fn pair(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

/// The bar, the part and the tool's moves seen from the side, chuck to the left, both halves at
/// one scale.
fn side_view(ui: &mut egui::Ui, answer: &Value, bar: f64, face: f64) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), VIEW_HEIGHT), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, t.field);
    let profile: Vec<[f64; 2]> = answer["profile"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default();
    let runs = answer["path"].as_array().map_or(&[][..], Vec::as_slice);
    let points = |run: &Value| -> Vec<[f64; 2]> { run["points"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default() };
    let back = profile.last().map_or(0.0, |p| p[0]);
    let (mut left, mut right, mut high) = (back, face.max(0.0), bar.max(1.0) / 2.0);
    for [z, d] in runs.iter().flat_map(&points) {
        (left, right, high) = (left.min(z), right.max(z), high.max(d / 2.0));
    }
    let (wide, tall) = ((right - left).max(1.0), 2.0 * high);
    let inner = rect.shrink(10.0);
    let scale = (f64::from(inner.width()) / wide).min(f64::from(inner.height()) / tall);
    if !(scale.is_finite() && scale > 0.0) {
        return;
    }
    let middle = (left + right) / 2.0;
    let at = |z: f64, r: f64| Pos2::new(inner.center().x + ((z - middle) * scale) as f32, inner.center().y - (r * scale) as f32);
    // The stock is pale, the part stronger: the tool's gold lines read on the first.
    let block = Rect::from_two_pos(at(back.min(left), bar / 2.0), at(face, -bar / 2.0));
    painter.rect(block, 0.0, t.text_dim.gamma_multiply(0.14), Stroke::new(1.0, t.border), egui::StrokeKind::Middle);
    let solid: Color32 = t.text_dim.gamma_multiply(0.45);
    for w in profile.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a[0] > b[0] {
            let shape = vec![at(a[0], a[1] / 2.0), at(b[0], b[1] / 2.0), at(b[0], -b[1] / 2.0), at(a[0], -a[1] / 2.0)];
            painter.add(egui::Shape::convex_polygon(shape, solid, Stroke::NONE));
        }
    }
    for side in [1.0, -1.0] {
        let line: Vec<Pos2> = profile.iter().map(|p| at(p[0], side * p[1] / 2.0)).collect();
        painter.add(egui::Shape::line(line, Stroke::new(1.4, t.text)));
    }
    // A bore is the field showing through the part.
    let bore: Vec<[f64; 2]> = answer["bore"]["profile"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default();
    for w in bore.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a[0] > b[0] {
            let shape = vec![at(a[0], a[1] / 2.0), at(b[0], b[1] / 2.0), at(b[0], -b[1] / 2.0), at(a[0], -a[1] / 2.0)];
            painter.add(egui::Shape::convex_polygon(shape, t.field, Stroke::NONE));
        }
    }
    for side in [1.0, -1.0] {
        let line: Vec<Pos2> = bore.iter().map(|p| at(p[0], side * p[1] / 2.0)).collect();
        painter.add(egui::Shape::line(line, Stroke::new(1.4, t.text)));
    }
    // Its bottom.
    if let Some(&[z, d]) = bore.last() {
        painter.line_segment([at(z, d / 2.0), at(z, -d / 2.0)], Stroke::new(1.4, t.text));
    }
    let axis = [at(left, 0.0), at(right, 0.0)];
    painter.extend(egui::Shape::dashed_line(&axis, Stroke::new(1.0, t.text_dim), 8.0, 4.0));
    for run in runs {
        let line: Vec<Pos2> = points(run).iter().map(|p| at(p[0], p[1] / 2.0)).collect();
        if run["cutting"].as_bool() == Some(true) {
            painter.add(egui::Shape::line(line, Stroke::new(1.0, t.accent)));
        } else {
            painter.extend(egui::Shape::dashed_line(&line, Stroke::new(0.8, t.text_dim), 3.0, 3.0));
        }
    }
}

fn duration(seconds: f64) -> String {
    let all = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", all / 60, all % 60)
}

fn answer_side(ui: &mut egui::Ui, ctx: &egui::Context, panel: &TurnPanel, ready: bool, save: &mut Option<String>) {
    let tr = torno_ui_text::tr;
    ui_kit::section_heading(ui, tr("ui.turn.view"));
    if let Some(time) = panel.later.waiting() {
        let said = torno_ui_text::format("dialog.computing", &[("seconds", &time.as_secs().to_string())]);
        ui_kit::text(ui, &said, ui_kit::Text::Note("turn_computing"));
    }
    let Some((key, (result, starts))) = &panel.result else { return };
    let v = match result {
        Ok(v) => v,
        Err(e) => {
            ui_kit::text(ui, e, ui_kit::Text::Error("turn_error"));
            return;
        }
    };
    let bar = number("ui.turn.diameter", &key.0.diameter).unwrap_or(0.0);
    let face = number("ui.turn.face", &key.0.face).unwrap_or(0.0);
    side_view(ui, v, bar, face);
    let cell = |ui: &mut egui::Ui, label: &str, value: String| {
        ui_kit::row(ui, label, |ui| ui_kit::text(ui, &value, ui_kit::Text::Cell));
    };
    let num = |v: &Value, unit: &str, digits: usize| v.as_f64().map_or_else(|| "-".to_string(), |x| format!("{x:.digits$} {unit}"));
    cell(ui, torno_ui_text::tr_label("Moves"), v["moves"].as_u64().map_or_else(|| "-".to_string(), |m| m.to_string()));
    cell(ui, torno_ui_text::tr_label("Cutting length"), num(&v["cutting_length_mm"], "mm", 0));
    cell(ui, torno_ui_text::tr_label("Estimated time"), v["estimated_seconds"].as_f64().map_or_else(|| "-".to_string(), duration));
    let sim = &v["simulation"];
    cell(ui, tr("ui.cam.sim_removed"), num(&sim["removed_mm3"], "mm³", 0));
    cell(ui, tr("ui.turn.gouge"), num(&sim["gouge_mm"], "mm", 3));
    cell(ui, tr("ui.turn.residual"), num(&sim["residual_mm"], "mm", 3));
    cell(ui, tr("ui.turn.rapids"), sim["rapid_in_material"].as_u64().map_or_else(|| "-".to_string(), |m| m.to_string()));
    if v["left_mm3"].as_f64().is_some_and(|x| x > 0.0) {
        cell(ui, tr("ui.turn.grooves"), num(&v["left_mm3"], "mm³", 0));
    }
    if v["thread"].is_object() {
        cell(ui, tr("ui.turn.thread_depth"), num(&v["thread"]["depth_mm"], "mm", 3));
        ui_kit::text(ui, tr("ui.turn.thread_note"), ui_kit::Text::Note("turn_thread_note"));
    }
    let code = v["gcode"].as_str().unwrap_or_default();
    let height = ui_kit::row_height() * CODE_ROWS;
    let row = ui.painter().layout_no_wrap("G".into(), egui::FontId::monospace(Tokens::get().font_small), Tokens::get().form_dim).size().y;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt("turn_code").min_scrolled_height(height).max_height(height).show_rows(
            ui,
            row,
            starts.len(),
            |ui, range| {
                ui_kit::text(ui, lines(code, starts, range), ui_kit::Text::MonoNote("turn_gcode"));
            },
        );
    });
    ui.horizontal_wrapped(|ui| {
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Copy G-code"), "copy", ready, false).clicked() {
            ctx.copy_text(code.to_string());
        }
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Save G-code"), "save", ready, false).clicked() {
            *save = Some(code.to_string());
        }
    });
}

pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut panel) = app.turn_panel.take() else { return };
    if !panel.open {
        app.turn_panel = Some(panel);
        return;
    }
    panel.work_out(app);
    let sketches = cam_sketch::sketches(&app.session);
    // A sketch deleted since it was chosen leaves the typed profile.
    if panel.fields.sketch.is_some_and(|id| !sketches.iter().any(|s| s.0 == id)) {
        panel.fields.sketch = None;
    }
    let (pivot, at) = crate::shell::floating_editor_anchor(app, ctx);
    let ready = panel.current(app);
    let mut save = None;
    let (closed, action) = ui_kit::Window::new(egui::Id::unique("sc_turn_panel"), "revolve", torno_ui_text::tr("cmd.cam.turn"))
        .placed(pivot, at)
        .fields()
        .cards(2.5)
        .actions("", torno_ui_text::tr("ui.close"), None)
        .show(ctx, true, |ui| {
            ui.columns(2, |columns| {
                if let [left, right] = columns {
                    form(left, &mut panel.fields, &sketches);
                    answer_side(right, ctx, &panel, ready, &mut save);
                }
            });
        });
    if closed || action != ui_kit::Action::None {
        panel.open = false;
        panel.later.stop();
    } else {
        panel.work_out(app);
        if !panel.current(app) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        } else if !ready {
            ctx.request_repaint();
        }
    }
    if let Some(code) = save {
        app.pick_save("turning.nc", &["nc"], move |app, path| {
            let Some(path) = path else { return };
            if let Err(e) = std::fs::write(&path, code.as_bytes()) {
                let text = format!("{}: {e}", torno_ui_text::tr("ui.cam.save_failed"));
                app.set_status(text, true);
            }
        });
    }
    app.turn_panel = Some(panel);
}

#[cfg(test)]
#[path = "turn_panel_tests.rs"]
mod tests;
