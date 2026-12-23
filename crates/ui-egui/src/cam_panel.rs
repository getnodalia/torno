//! The Manufacturing window: one milling operation (facing, contour, pocket, slot, chamfer, bore,
//! drill, or the roughing of a whole body or parallel passes over it) set up with numbers, and the toolpath and G-code
//! `cam.<operation>` returns for it. Each button of the Manufacture workspace opens it with its
//! operation chosen (`ui.start` of `cam.facing` … `cam.parallel`); `engine.execute` still only returns the JSON. The
//! job (work offset, machine travel, stock) sits at the top and applies to every operation. The
//! result follows every edit of the fields. Nothing in the design changes, so closing the window
//! leaves no undo step. Outlines come from the rectangle, points or hole list typed here, or from
//! a sketch or a flat face of the design, and the passes follow one of its bodies; [`paint`] draws the resulting path over the design view.
//! Operations added to the job's list are written as one program by `cam.job`, or as one for each
//! way of holding the part by `cam.setups`.

use serde_json::{Value, json};
use solidcore_record::Vec3;

use crate::SolveApp;
use crate::cam_play::{self, Play, Stretch};
use crate::cam_work::{Later, line_starts, lines};
use crate::ui_kit;
use torno_engine::cmd::cam_body::{self, WAYS};
use torno_engine::cmd::cam_setups::MAX_SETUPS;
use torno_theme::Tokens;

/// Lines of G-code shown before the list scrolls.
const CODE_ROWS: f32 = 12.0;
/// The window's tabs, by the English names of what each holds; the toolpath's numbers stay below
/// all but the last.
const TABS: [&str; 5] = ["Operation", "Tool", "Cutting", "Job", "G-code"];
const JOB_TAB: usize = 3;
const CODE_TAB: usize = 4;
/// The operations in the order of the choice; each is also the `cam.<name>` command.
const OPERATIONS: [&str; 10] = ["facing", "contour", "pocket", "slot", "chamfer", "bore", "drill", "parallel", "rough", "waterline"];
const LABELS: [&str; 10] =
    ["Facing", "Contour", "Pocket", "Slot", "Chamfer", "Helical bore", "Drill", "Parallel passes", "Roughing by levels", "Walls by levels"];
/// The drill operation's rows: which cycle each hole gets, and what it needs.
fn cycle_rows(ui: &mut egui::Ui, f: &mut Fields) {
    let names: Vec<&str> = ["ui.cam.cycle_drill", "ui.cam.cycle_tap", "ui.cam.cycle_bore"].iter().map(|k| torno_ui_text::tr(k)).collect();
    ui_kit::choice_row(ui, torno_ui_text::tr("ui.cam.cycle"), "cam_cycle", &mut f.cycle, &names);
    match f.cycle {
        1 => {
            ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.pitch"), &mut f.pitch, "mm");
        }
        2 => {}
        _ => {
            ui_kit::checkbox(ui, torno_ui_text::tr("ui.cam.canned"), &mut f.canned);
        }
    }
}

const SIDES: [&str; 3] = ["outside", "inside", "on"];
const DIALECTS: [&str; 2] = ["iso", "grbl"];
/// How many choices a hole has: drill, tap, bore.
const CYCLES: usize = 3;
/// The most operations one job takes, as `cam.job`.
const MAX_JOB: usize = 200;
const WCS: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];
/// The material's name for `cam.feeds_speeds` and its label.
const MATERIALS: [(&str, &str); 6] = [
    ("aluminium", "Aluminium"),
    ("brass", "Brass"),
    ("mild_steel", "Mild steel"),
    ("stainless_steel", "Stainless steel"),
    ("plastic", "Plastic"),
    ("hardwood", "Hardwood"),
];

/// What the buttons open: the operation index a ribbon command stands for, or `None` for a command
/// that is not a window one. `cam.setup` and `cam.toolpath` keep the operation the window has.
pub fn operation_for(id: &str) -> Option<Option<usize>> {
    match id {
        "cam.toolpath" | "cam.setup" => Some(None),
        other => other.strip_prefix("cam.").and_then(|name| OPERATIONS.iter().position(|o| *o == name)).map(Some),
    }
}

/// What is read in the design: a face or a sketch's id for the outline, or the body to follow.
#[derive(Clone, PartialEq)]
enum Source {
    Typed,
    Face(String, Vec3),
    Sketch(u64),
    Body(String),
}

/// Everything typed or chosen. The answer is a function of these alone.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Fields {
    #[serde(with = "by_name")]
    operation: usize,
    side: usize,
    dialect: usize,
    material: usize,
    wcs: usize,
    /// The rectangle to face, cut round, pocket or chamfer: lower-left corner and size, mm.
    x: String,
    y: String,
    width: String,
    height: String,
    /// Hole centres for a drill: `x,y; x,y`, mm.
    holes: String,
    /// Write each hole as one canned cycle (G81/G83) rather than as moves.
    canned: bool,
    /// What each hole gets: a drill, a tap (G84) or a bore (G85); and the tap's thread pitch, mm.
    cycle: usize,
    pitch: String,
    /// A slot's end centres, `x,y`, and its width.
    from: String,
    to: String,
    slot_width: String,
    /// A bore's centre, `x,y`, and its diameter.
    centre: String,
    hole_diameter: String,
    /// A pocket's or contour's ramp angle in degrees; empty plunges straight down.
    ramp: String,
    /// A pocket's tool runs past the outline where nothing stands. On when a face is taken: one with
    /// walls all round is milled the same either way.
    open: bool,
    /// A chamfer's width across the top face, the cutter's included angle and its flat tip.
    chamfer_width: String,
    angle: String,
    tip: String,
    diameter: String,
    flutes: String,
    feed: String,
    plunge_feed: String,
    spindle_rpm: String,
    /// The tool's place in the machine's changer; empty lets the job number it.
    number: String,
    depth: String,
    step_down: String,
    safe_z: String,
    stepover: String,
    /// The machine's reach in work coordinates, `x,y,z` each; both empty means no check.
    travel_min: String,
    travel_max: String,
    /// The stock block for the setup sheet, `x,y,z`, or empty.
    stock: String,
    /// The sketch (by feature id) the outline, bore centre or holes are read from, or none for the
    /// typed values; and which of its profiles (empty: the first, and every one for a drill).
    sketch: Option<u64>,
    profile: String,
    /// The tool comes down on the side the sketch does not face.
    from_behind: bool,
    /// The flat face they are read from instead: its body and a point on it. With it, an empty depth
    /// is the face's own, `face_hole` is the diameter of the holes to go down (empty: the only one
    /// there is) and `profile` picks a bore's hole.
    face: Option<(String, Vec3)>,
    face_hole: String,
    /// The body the parallel passes follow, and which of its sides ([`WAYS`]) is up.
    body: Option<String>,
    up: usize,
    /// The passes' angle from X, degrees, and what they leave all over the body, mm; empty is 0.
    direction: String,
    leave: String,
    /// The radius of the tool's rounded edge, mm; empty is a flat end mill.
    corner: String,
    /// Which way of holding the part it is cut in, of the job's (`Job::setups`). Its work offset and
    /// the machine's reach are that one's.
    held: usize,
    /// A fingerprint of that sketch or face as the design has it now, so the answer follows the
    /// design.
    #[serde(skip)]
    design: u64,
}

/// An operation is saved by its command's name, so that the list may grow.
mod by_name {
    use serde::{Deserialize as _, Deserializer, Serializer, de::Error as _};

    pub fn serialize<S: Serializer>(at: &usize, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(super::OPERATIONS.get(*at).copied().unwrap_or_default())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
        let name = String::deserialize(d)?;
        // A blank's operation is read back as it was written.
        if name.is_empty() {
            return Ok(super::OPERATIONS.len());
        }
        super::OPERATIONS.iter().position(|o| *o == name).ok_or_else(|| D::Error::custom("unknown operation"))
    }
}

impl Fields {
    /// Every field empty, off or zero: what a saved one is read over, so a default that changes
    /// later does not change a saved job.
    fn blank() -> Self {
        let empty = String::new;
        Self {
            operation: OPERATIONS.len(),
            side: 0,
            dialect: 0,
            material: 0,
            wcs: 0,
            x: empty(),
            y: empty(),
            width: empty(),
            height: empty(),
            holes: empty(),
            canned: false,
            cycle: 0,
            pitch: empty(),
            from: empty(),
            to: empty(),
            slot_width: empty(),
            centre: empty(),
            hole_diameter: empty(),
            ramp: empty(),
            open: false,
            chamfer_width: empty(),
            angle: empty(),
            tip: empty(),
            diameter: empty(),
            flutes: empty(),
            feed: empty(),
            plunge_feed: empty(),
            spindle_rpm: empty(),
            number: empty(),
            depth: empty(),
            step_down: empty(),
            safe_z: empty(),
            stepover: empty(),
            travel_min: empty(),
            travel_max: empty(),
            stock: empty(),
            sketch: None,
            profile: empty(),
            from_behind: false,
            face: None,
            face_hole: empty(),
            body: None,
            up: 0,
            direction: empty(),
            leave: empty(),
            corner: empty(),
            held: 0,
            design: 0,
        }
    }
}

impl Default for Fields {
    fn default() -> Self {
        let s = |v: &str| v.to_string();
        Self {
            operation: 2,
            side: 0,
            dialect: 0,
            material: 0,
            wcs: 0,
            x: s("0"),
            y: s("0"),
            width: s("40"),
            height: s("30"),
            holes: s("10,10; 30,10; 30,20"),
            canned: false,
            cycle: 0,
            pitch: s("1"),
            from: s("5,15"),
            to: s("35,15"),
            slot_width: s("10"),
            centre: s("20,15"),
            hole_diameter: s("10"),
            ramp: String::new(),
            open: false,
            chamfer_width: s("1"),
            angle: s("90"),
            tip: s("0"),
            diameter: s("6"),
            flutes: s("2"),
            feed: s("800"),
            plunge_feed: s("300"),
            spindle_rpm: s("8000"),
            number: String::new(),
            depth: s("4"),
            step_down: s("2"),
            safe_z: s("5"),
            stepover: s("0.4"),
            travel_min: String::new(),
            travel_max: String::new(),
            stock: String::new(),
            sketch: None,
            face: None,
            face_hole: String::new(),
            body: None,
            up: 0,
            direction: String::new(),
            leave: String::new(),
            corner: String::new(),
            profile: String::new(),
            from_behind: false,
            held: 0,
            design: 0,
        }
    }
}

/// The open window: what was typed, and what the command answered to it.
#[derive(Default)]
pub struct CamPanel {
    fields: Fields,
    /// The last answer, or why there is none, with the fields it was made from.
    result: Option<(Fields, Result<Value, String>)>,
    /// The next one, while it is worked out.
    later: Later<Fields, Worked>,
    /// Why the last "suggest feeds and speeds" gave nothing.
    suggest_error: Option<String>,
    /// The shop's saved tools (`cam.tools`), by name.
    library: Vec<Value>,
    /// Which of them the choice shows: 0 is none, `n` is `library[n - 1]`.
    library_pick: usize,
    /// The name a tool is saved under.
    tool_name: String,
    /// Why the library could not be read or changed, last time.
    library_error: Option<String>,
    /// The sketches of the design, `(feature id, name)`, for the outline to be taken from.
    sketches: Vec<(u64, String)>,
    /// The bodies of the design, for the parallel passes to follow one.
    bodies: Vec<String>,
    /// The flat face selected in the design that the outline could be taken from.
    offered: Option<(String, Vec3)>,
    /// What `Fields::design` was last read for: the design's revision and address, and the source.
    /// Reading a face again on every frame would slow the view down on a face with many edges.
    read: Option<(u64, usize, Source)>,
    /// Which tab of the form shows (see `TABS`). Not part of the answer.
    page: usize,
    /// The answer's path in the part's coordinates, to draw over the model.
    drawn: Drawn,
    /// How much of it the playback has gone through.
    play: Play,
    /// Where the lines of the answer's program start.
    lines: Vec<usize>,
    job: Job,
}

/// Where the job is saved in the design: its own namespaced key of the design's metadata, which
/// every Torno keeps through open and save, and each change to it is one step of the history.
const JOB_KEY: &str = "dev.danielmiguelt.torno.cam";
const JOB_VERSION: u64 = 1;

/// The operations put together in one program, in the order they are cut.
#[derive(Default)]
struct Job {
    /// The design it machines, by its session: sketches and faces are read by their place there.
    design: Option<u64>,
    /// The design's revision and address the job was last looked for in, and what was there.
    seen: Option<(u64, usize)>,
    stored: Option<Value>,
    /// In the order they are cut, so those of one setup are together.
    operations: Vec<Fields>,
    /// The work offset and reach of each way of holding the part, in blank fields. The one on show
    /// is as the fields say, and here as it was when the window turned to it.
    setups: Vec<Fields>,
    /// The one whose fields the window shows, to be changed in place.
    editing: Option<usize>,
    /// The design holds a job this build can't read: it is left as it is.
    unreadable: bool,
    /// Whether the G-code tab shows the job's program rather than the operation's: 1 when it does.
    whole: usize,
    /// What `cam.job`, or `cam.setups` for several, answered, or why it did not, with what it was
    /// asked.
    result: Option<(JobKey, Result<Value, String>)>,
    later: Later<JobKey, Worked>,
    /// Where the lines of each setup's program start.
    lines: Vec<Vec<usize>>,
}

/// `fields` as the design keeps them: what is empty, off or zero is left out.
fn stored_fields(fields: &Fields) -> Value {
    let Ok(Value::Object(mut map)) = serde_json::to_value(fields) else { return Value::Null };
    map.retain(|_, v| !(v.is_null() || v.as_str() == Some("") || v.as_u64() == Some(0) || v.as_bool() == Some(false)));
    Value::Object(map)
}

/// What [`stored_fields`] wrote, or nothing for what this build would not write: a field it does
/// not have (a newer one's), a value of the wrong kind or a choice that is not on its list.
fn restored_fields(value: &Value) -> Option<Fields> {
    let Ok(Value::Object(mut all)) = serde_json::to_value(Fields::blank()) else { return None };
    for (key, v) in value.as_object()? {
        *all.get_mut(key)? = v.clone();
    }
    let f: Fields = serde_json::from_value(Value::Object(all)).ok()?;
    let listed = f.side < SIDES.len()
        && f.dialect < DIALECTS.len()
        && f.wcs < WCS.len()
        && f.material < MATERIALS.len()
        && f.cycle < CYCLES
        && f.up < WAYS.len()
        && f.held < MAX_SETUPS;
    listed.then_some(f)
}

/// The job a design holds: what its operations share, its setups and its operations. `Err` when this
/// build cannot read it.
fn saved_job(value: &Value) -> Result<(Fields, Vec<Fields>, Vec<Fields>), ()> {
    let list = value["operations"].as_array().filter(|l| l.len() <= MAX_JOB && value["version"].as_u64() == Some(JOB_VERSION)).ok_or(())?;
    let shared = restored_fields(&value["setup"]).ok_or(())?;
    let operations = list.iter().map(|op| op.get("operation").and_then(|_| restored_fields(op))).collect::<Option<Vec<_>>>().ok_or(())?;
    let mut setups = vec![shared.own_setup()];
    for more in value["setups"].as_array().into_iter().flatten() {
        setups.push(restored_fields(more).ok_or(())?.own_setup());
    }
    // One after another, none skipped.
    let mut held = operations.iter().map(|op| op.held);
    let ordered = held.try_fold(0, |last, h| (h == last || h == last + 1).then_some(h));
    if ordered.is_none_or(|last| last + 1 != setups.len()) || operations.first().is_some_and(|op| op.held > 0) {
        return Err(());
    }
    Ok((shared, setups, operations))
}

/// Gives the window the job the open design holds, when the design or what it holds has changed:
/// another design, a file just opened, an undo.
fn follow_design(app: &mut SolveApp, panel: &mut CamPanel) {
    let design = app.session.uid;
    let at = (app.session.revision, std::sync::Arc::as_ptr(&app.session.doc).addr());
    let same = panel.job.design == Some(design);
    if same && panel.job.seen == Some(at) {
        return;
    }
    let stored = app.session.doc.metadata.get(JOB_KEY).cloned();
    if same && panel.job.stored == stored {
        panel.job.seen = Some(at);
        return;
    }
    let read = stored.as_ref().map(saved_job);
    let unreadable = matches!(read, Some(Err(())));
    let (shared, setups, operations) = match read {
        Some(Ok((shared, setups, operations))) => (Some(shared), setups, operations),
        _ => (None, Vec::new(), Vec::new()),
    };
    // An undo leaves the window at the setup it showed, while there is one.
    let held = if same { panel.fields.held.min(setups.len().saturating_sub(1)) } else { 0 };
    if let Some(shared) = shared {
        panel.fields = panel.fields.in_job_of(setups.get(held).map_or(&shared, |own| own)).sharing(&shared);
    }
    panel.fields.held = held;
    let whole = if same { panel.job.whole } else { usize::from(!operations.is_empty()) };
    panel.job = Job { design: Some(design), seen: Some(at), stored, operations, setups, unreadable, whole, ..Job::default() };
}

/// Writes the job and its setup into the design. A refusal is shown and the window goes back to
/// what the design holds.
fn save_job(app: &mut SolveApp, panel: &mut CamPanel) {
    let job = &panel.job;
    let value = if job.operations.is_empty() {
        Value::Null
    } else {
        let mut value = job.stored_setups(&panel.fields);
        value["version"] = json!(JOB_VERSION);
        value["operations"] = job.operations.iter().map(stored_fields).collect();
        value
    };
    match app.run("document.metadata.set", json!({"key": JOB_KEY, "value": value.clone()})) {
        Ok(_) => panel.job.stored = (!value.is_null()).then_some(value),
        Err(e) => {
            app.set_status(e, true);
            panel.job = Job::default();
        }
    }
}

/// Puts the operation on show in the job.
fn put_in_job(app: &mut SolveApp, panel: &mut CamPanel) {
    // The job written is the open design's, whatever changed since the window drew it.
    follow_design(app, panel);
    if panel.job.unreadable {
        return;
    }
    let held = setup_for(app, panel);
    panel.job.turn_to(&mut panel.fields, held);
    panel.job.put(&mut panel.fields);
    save_job(app, panel);
    if panel.job.count() > 1 && !panel.job.operations.is_empty() {
        let n = (panel.fields.held + 1).to_string();
        app.set_status(torno_ui_text::format("ui.cam.held_added", &[("n", &n)]), false);
    }
}

/// The setup the operation on show goes into: the one chosen, unless it holds the part another way;
/// then the one that holds it as the operation needs, or a new one.
fn setup_for(app: &SolveApp, panel: &CamPanel) -> usize {
    use torno_engine::cmd::cam_frame::{same_way, way_held};
    let way = |f: &Fields| f.params().ok().and_then(|p| way_held(&app.session, f.operation_name(), &p));
    let (job, chosen) = (&panel.job, panel.fields.held);
    let Some(needs) = way(&panel.fields) else { return chosen };
    // The operation being changed does not count: its place is what is being decided.
    let others = job.operations.iter().enumerate().filter(|(i, _)| job.editing != Some(*i)).map(|(_, op)| op);
    let ways: Vec<_> = others.filter_map(|op| way(op).map(|w| (op.held, w))).collect();
    if ways.iter().all(|(held, w)| *held != chosen || same_way(w, &needs)) {
        return chosen;
    }
    let other = ways.iter().find(|(_, w)| same_way(w, &needs)).map(|(held, _)| *held);
    other.unwrap_or_else(|| if job.count() < MAX_SETUPS { job.count() } else { chosen })
}

/// Moves, opens or removes an operation of the job.
fn edit_job(app: &mut SolveApp, panel: &mut CamPanel, edit: JobEdit) {
    let shown = panel.job.stored.clone();
    follow_design(app, panel);
    // The button was beside another list than the design holds now.
    if panel.job.stored != shown {
        return;
    }
    panel.job.apply(edit, &mut panel.fields);
    if !matches!(edit, JobEdit::Open(_)) {
        save_job(app, panel);
    }
}

/// Saves the job's setup when it was changed in the form: not while it is being typed, so that a
/// change is one step of the history.
fn keep_setup(app: &mut SolveApp, panel: &mut CamPanel) {
    follow_design(app, panel);
    let Some(stored) = panel.job.stored.as_ref().filter(|_| !panel.job.operations.is_empty()) else { return };
    let now = panel.job.stored_setups(&panel.fields);
    if stored["setup"] != now["setup"] || stored["setups"] != now["setups"] {
        save_job(app, panel);
    }
}

/// The operations with the job's setup in each, and the design's revision and address.
type JobKey = (Vec<Fields>, u64, usize);

/// What a button beside an operation of the job does to it.
#[derive(Clone, Copy)]
enum JobEdit {
    /// Exchanges it with the one after it.
    Swap(usize),
    Open(usize),
    Remove(usize),
}

impl Job {
    /// How many ways of holding the part it has operations in.
    fn count(&self) -> usize {
        self.operations.last().map_or(0, |op| op.held + 1)
    }

    /// The work offset and reach of setup `held`, with what the window says now for the one on show.
    fn own<'a>(&'a self, held: usize, now: &'a Fields) -> &'a Fields {
        if held == now.held { now } else { self.setups.get(held).unwrap_or(now) }
    }

    /// The operations as they are cut: each with what the job and its setup say now.
    fn asked(&self, now: &Fields) -> Vec<Fields> {
        self.operations.iter().map(|op| op.in_job_of(self.own(op.held, now)).sharing(now)).collect()
    }

    /// `setup` (what the operations share, and the first setup's own) and `setups` (the others'), as
    /// the design keeps them.
    fn stored_setups(&self, now: &Fields) -> Value {
        let first = Fields::blank().in_job_of(self.own(0, now)).sharing(now);
        let mut value = json!({"setup": stored_fields(&first)});
        if self.count() > 1 {
            value["setups"] = (1..self.count()).map(|held| stored_fields(&self.own(held, now).own_setup())).collect();
        }
        value
    }

    /// Shows setup `held`; the one after the last is a new one.
    fn turn_to(&mut self, fields: &mut Fields, held: usize) {
        let held = held.min(self.count()).min(MAX_SETUPS - 1);
        if held == fields.held {
            return;
        }
        let len = self.setups.len().max(fields.held + 1).max(held + 1);
        self.setups.resize_with(len, Fields::blank);
        if let Some(own) = self.setups.get_mut(fields.held) {
            *own = fields.own_setup();
        }
        if let Some(own) = self.setups.get(held) {
            *fields = fields.in_job_of(own).sharing(fields);
            fields.held = held;
        }
    }

    /// Lets go of the setups that were left with no operation, and shows the one that took the place
    /// of a setup that went.
    fn close_up(&mut self, fields: &mut Fields) {
        for gone in (0..self.count()).rev().filter(|k| !self.operations.iter().any(|op| op.held == *k)).collect::<Vec<_>>() {
            // Turned away first, so that the fields are never those of a setup that is gone.
            if fields.held == gone {
                self.turn_to(fields, gone + 1);
            }
            if gone < self.setups.len() {
                self.setups.remove(gone);
            }
            self.operations.iter_mut().filter(|op| op.held > gone).for_each(|op| op.held -= 1);
            fields.held -= usize::from(fields.held > gone);
        }
        let last = self.count().saturating_sub(1);
        if fields.held > last && !self.operations.is_empty() {
            self.turn_to(fields, last);
        }
        self.setups.truncate(self.count());
        if self.operations.is_empty() {
            fields.held = 0;
        }
    }

    fn apply(&mut self, edit: JobEdit, fields: &mut Fields) {
        match edit {
            JobEdit::Swap(i) => {
                let held = |i: usize| self.operations.get(i).map(|op| op.held);
                if i + 1 < self.operations.len() && held(i) == held(i + 1) {
                    self.operations.swap(i, i + 1);
                    self.editing = self.editing.map(|e| match e {
                        e if e == i => i + 1,
                        e if e == i + 1 => i,
                        e => e,
                    });
                }
            }
            JobEdit::Open(i) => {
                if let Some(op) = self.operations.get(i).cloned() {
                    self.turn_to(fields, op.held);
                    *fields = op.in_job_of(fields);
                    self.editing = Some(i);
                }
            }
            JobEdit::Remove(i) => {
                if i < self.operations.len() {
                    self.operations.remove(i);
                    self.editing = self.editing.filter(|e| *e != i).map(|e| if e > i { e - 1 } else { e });
                    self.close_up(fields);
                }
            }
        }
    }

    /// Puts the operation in the list: in place of the one being changed, or last in its setup.
    fn put(&mut self, fields: &mut Fields) {
        // What was read in the design is not part of the operation: it is read again when opened.
        let new = Fields { design: 0, held: fields.held.min(self.count()), ..fields.clone() };
        let old = self.editing.take().filter(|i| *i < self.operations.len());
        match old.and_then(|i| self.operations.get_mut(i)) {
            Some(op) if op.held == new.held => *op = new,
            _ => {
                if let Some(i) = old {
                    self.operations.remove(i);
                }
                let after = self.operations.iter().take_while(|op| op.held <= new.held).count();
                self.operations.insert(after, new);
                self.close_up(fields);
            }
        }
        self.whole = 1;
    }
}

fn vector(v: &Value) -> Option<Vec3> {
    Some(Vec3::new(v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?))
}

/// A toolpath placed in the part: its stretches, the tool that goes along them, and where a rapid
/// first ran through the stock.
#[derive(Default)]
struct Drawn {
    runs: Vec<Stretch>,
    tool: Option<cam_play::Tool>,
    crash: Option<Vec3>,
}

impl Drawn {
    fn of(answer: &Value) -> Self {
        // The program's axes and zero in the part, whichever way it is turned.
        let axis = |name: &str| vector(&answer["frame"][name]);
        let Some((((origin, x), y), z)) = axis("origin").zip(axis("x")).zip(axis("y")).zip(axis("z")) else { return Self::default() };
        let place = |p: &Value| vector(p).map(|p| origin + x * p.x + y * p.y + z * p.z);
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let run = |r: &Value| Stretch {
            cutting: r["cutting"].as_bool().unwrap_or(true),
            points: list(&r["points"]).iter().filter_map(place).collect(),
            seconds: list(&r["seconds"]).iter().filter_map(Value::as_f64).collect(),
        };
        Self {
            runs: answer["path"].as_array().into_iter().flatten().map(run).collect(),
            tool: cam_play::Tool::of(&answer["cutter"], [x, y, z]),
            crash: place(&answer["simulation"]["first_rapid_in_material"]),
        }
    }
}

/// What a `cam.*` command answered, with what the window needs to show it.
struct Worked {
    result: Result<Value, String>,
    drawn: Drawn,
    /// Of its program, or of each of its setups'.
    lines: Vec<Vec<usize>>,
}

impl Worked {
    fn of(result: Result<Value, String>) -> Self {
        let answer = result.as_ref().ok();
        let programs = answer.map_or(&[][..], |v| v["setups"].as_array().map_or(std::slice::from_ref(v), Vec::as_slice));
        let lines = programs.iter().map(|v| line_starts(v["gcode"].as_str().unwrap_or_default())).collect();
        Self { drawn: answer.map(Drawn::of).unwrap_or_default(), lines, result }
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

/// Exactly `n` numbers from `a,b,c` style text.
fn numbers(label: &str, text: &str, n: usize) -> Result<Vec<f64>, String> {
    let items: Vec<&str> = text.split(',').map(str::trim).collect();
    if items.len() != n {
        let key = if n == 2 { "ui.cam.bad_point" } else { "ui.cam.bad_triplet" };
        return Err(format!("{}: {}", torno_ui_text::tr_label(label), torno_ui_text::tr(key)));
    }
    items.into_iter().map(|v| number(label, v)).collect()
}

fn point(label: &str, text: &str) -> Result<[f64; 2], String> {
    let v = numbers(label, text, 2)?;
    Ok([v[0], v[1]])
}

fn triple(label: &str, text: &str) -> Result<[f64; 3], String> {
    let v = numbers(label, text, 3)?;
    Ok([v[0], v[1], v[2]])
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

impl Fields {
    fn operation_name(&self) -> &'static str {
        OPERATIONS.get(self.operation).copied().unwrap_or("pocket")
    }

    /// Whether it mills a whole body.
    fn takes_body(&self) -> bool {
        matches!(self.operation_name(), "parallel" | "rough" | "waterline")
    }

    /// Whether its outline can come from the design: a slot is typed, and some mill a whole body.
    fn takes_outline(&self) -> bool {
        self.operation_name() != "slot" && !self.takes_body()
    }

    /// The face it reads.
    fn faced(&self) -> Option<&(String, Vec3)> {
        self.face.as_ref().filter(|_| self.takes_outline())
    }

    /// The body it reads, or whose face it does.
    fn part(&self) -> Option<&str> {
        if self.takes_body() { self.body.as_deref() } else { self.faced().map(|(body, _)| body.as_str()) }
    }

    fn source(&self) -> Source {
        match (&self.face, self.sketch, &self.body) {
            (_, _, Some(body)) if self.takes_body() => Source::Body(body.clone()),
            (Some((body, at)), _, _) => Source::Face(body.clone(), *at),
            (None, Some(id), _) => Source::Sketch(id),
            (None, None, _) => Source::Typed,
        }
    }

    fn label(&self) -> &'static str {
        torno_ui_text::tr_label(LABELS.get(self.operation).copied().unwrap_or("Pocket"))
    }

    /// This operation under the setup that `now` holds: work offset, travel, stock and dialect are
    /// not its own, whichever operation the window showed when they were typed.
    fn in_job_of(&self, now: &Fields) -> Fields {
        Fields {
            wcs: now.wcs,
            dialect: now.dialect,
            travel_min: now.travel_min.clone(),
            travel_max: now.travel_max.clone(),
            stock: now.stock.clone(),
            ..self.clone()
        }
    }

    /// The same with the stock and the dialect of `now`, which every setup of a job shares.
    fn sharing(self, now: &Fields) -> Fields {
        Fields { dialect: now.dialect, stock: now.stock.clone(), ..self }
    }

    /// What belongs to one way of holding the part and to no other, in blank fields.
    fn own_setup(&self) -> Fields {
        Fields { wcs: self.wcs, travel_min: self.travel_min.clone(), travel_max: self.travel_max.clone(), ..Fields::blank() }
    }

    /// Whether its tool is an end mill, whose edge may be rounded.
    fn end_mill(&self) -> bool {
        !matches!(self.operation_name(), "chamfer" | "drill")
    }

    fn tool(&self) -> Result<Value, String> {
        let mut tool = json!({
            "diameter": number("Tool diameter", &self.diameter)?,
            "feed": number("Feed", &self.feed)?,
            "plunge_feed": number("Plunge feed", &self.plunge_feed)?,
            "spindle_rpm": number("Spindle speed", &self.spindle_rpm)?,
        });
        if self.end_mill() && !self.corner.trim().is_empty() {
            tool["corner"] = json!(number("Edge radius", &self.corner)?);
        }
        Ok(tool)
    }

    /// The job: the work offset, and the machine's reach when it was typed.
    fn setup(&self) -> Result<Value, String> {
        let mut s = json!({"wcs": 54 + self.wcs.min(5)});
        match (self.travel_min.trim().is_empty(), self.travel_max.trim().is_empty()) {
            (true, true) => {}
            (false, false) => {
                s["travel"] = json!({"min": triple("Machine minimum", &self.travel_min)?, "max": triple("Machine maximum", &self.travel_max)?});
            }
            _ => return Err(torno_ui_text::tr("ui.cam.travel_both").to_string()),
        }
        Ok(s)
    }

    /// The `cam.<operation>` call the fields describe.
    fn params(&self) -> Result<Value, String> {
        let operation = self.operation_name();
        let mut p = json!({
            "operation": operation,
            "tool": self.tool()?,
            "cut": {
                "step_down": number("Step down", &self.step_down)?,
                "safe_z": number("Safe height", &self.safe_z)?,
                "stepover": number("Stepover", &self.stepover)?,
            },
            "dialect": DIALECTS.get(self.dialect).copied().unwrap_or("iso"),
            "setup": self.setup()?,
            "name": operation,
            // Drawn over the model while the window is open.
            "path": true,
        });
        if !self.number.trim().is_empty() {
            let bad = |_| format!("{}: {}", torno_ui_text::tr("ui.cam.tool_number"), torno_ui_text::tr("ui.cam.not_a_number"));
            p["number"] = json!(self.number.trim().parse::<u32>().map_err(bad)?);
        }
        let faced = self.faced();
        if !(faced.is_some() || self.takes_body()) || !self.depth.trim().is_empty() {
            p["cut"]["depth"] = json!(number("Depth", &self.depth)?);
        }
        // The stock is centred on what the design gives, or has its corner at the work origin, with its
        // top at Z 0; the answer then carries the simulated removal. A stock that is not three numbers just leaves it out:
        // the toolpath itself does not depend on it.
        if let Ok([x, y, z]) = triple("Stock size", &self.stock) {
            p["stock"] = json!({"size": [x, y], "thickness": z});
        }
        if matches!(operation, "pocket" | "contour" | "rough" | "waterline") && !self.ramp.trim().is_empty() {
            p["ramp"] = json!(number("Ramp angle", &self.ramp)?);
        }
        if operation == "pocket" && self.open {
            p["open"] = json!(true);
        }
        let profile = |label: &str| match self.profile.trim() {
            "" => Ok(None),
            n => n.parse::<u64>().map(Some).map_err(|_| torno_ui_text::tr(label).to_string()),
        };
        if let Some((body, at)) = faced {
            p["face"] = json!([at.x, at.y, at.z]);
            p["face_body"] = json!(body);
            if let ("bore", Some(n)) = (operation, profile("ui.cam.face_hole_number")?) {
                p["profile"] = json!(n);
            }
            if matches!(operation, "drill" | "bore") && !self.face_hole.trim().is_empty() {
                p["hole_diameter"] = json!(number("Hole diameter", &self.face_hole)?);
            }
        } else if let Some(id) = self.sketch.filter(|_| self.takes_outline()) {
            p["sketch"] = json!(id);
            if self.from_behind {
                p["from_behind"] = json!(true);
            }
            if let Some(n) = profile("ui.cam.sketch_profile")? {
                p["profile"] = json!(n);
            }
        }
        let sketched = p.get("sketch").is_some() || faced.is_some();
        match operation {
            "parallel" | "rough" | "waterline" => {
                p["body"] = json!(self.body);
                p["up"] = json!(WAYS.get(self.up).map(|w| w.0));
                for (key, label, value) in [("direction", "Pass direction", &self.direction), ("leave", "Material to leave", &self.leave)] {
                    if !value.trim().is_empty() && (key != "direction" || operation == "parallel") {
                        p[key] = json!(number(label, value)?);
                    }
                }
            }
            "drill" => {
                if !sketched {
                    p["points"] = json!(holes(&self.holes)?);
                }
                match self.cycle {
                    1 => {
                        p["cycle"] = json!("tap");
                        p["pitch"] = json!(number("Thread pitch", &self.pitch)?);
                    }
                    2 => p["cycle"] = json!("bore"),
                    _ => p["canned"] = json!(self.canned),
                }
            }
            "slot" => {
                p["from"] = json!(point("From", &self.from)?);
                p["to"] = json!(point("To", &self.to)?);
                p["width"] = json!(number("Slot width", &self.slot_width)?);
            }
            "bore" => {
                if !sketched {
                    p["center"] = json!(point("Centre", &self.centre)?);
                }
                if faced.is_none() {
                    p["hole_diameter"] = json!(number("Hole diameter", &self.hole_diameter)?);
                }
            }
            _ if sketched => match operation {
                "contour" => p["side"] = json!(SIDES.get(self.side).copied().unwrap_or("outside")),
                "chamfer" => {
                    p["side"] = json!(SIDES.get(self.side.min(1)).copied().unwrap_or("outside"));
                    p["width"] = json!(number("Chamfer width", &self.chamfer_width)?);
                    p["angle"] = json!(number("Cutter angle", &self.angle)?);
                    p["tip"] = json!(number("Flat tip", &self.tip)?);
                }
                _ => {}
            },
            _ => {
                let (x, y) = (number("X", &self.x)?, number("Y", &self.y)?);
                let (w, h) = (number("Width", &self.width)?, number("Height", &self.height)?);
                if w <= 0.0 || h <= 0.0 {
                    return Err(torno_ui_text::tr("ui.cam.size_positive").to_string());
                }
                if operation == "facing" {
                    p["rect"] = json!([x, y, x + w, y + h]);
                } else {
                    p["outline"] = json!([[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
                    match operation {
                        "contour" => p["side"] = json!(SIDES.get(self.side).copied().unwrap_or("outside")),
                        "chamfer" => {
                            // A chamfer has no "on the line": it breaks an edge from one side.
                            p["side"] = json!(SIDES.get(self.side.min(1)).copied().unwrap_or("outside"));
                            p["width"] = json!(number("Chamfer width", &self.chamfer_width)?);
                            p["angle"] = json!(number("Cutter angle", &self.angle)?);
                            p["tip"] = json!(number("Flat tip", &self.tip)?);
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(p)
    }

    /// The `cam.setup_sheet` call for the answer to these fields.
    fn sheet(&self, answer: &Value) -> Result<Value, String> {
        let stock = if self.stock.trim().is_empty() { Value::Null } else { json!(triple("Stock size", &self.stock)?) };
        let mut call = json!({
            "title": torno_ui_text::tr_label(LABELS.get(self.operation).copied().unwrap_or("Pocket")),
            "setup": self.setup()?,
            "frame": answer["frame"],
            "operations": [{
                "name": torno_ui_text::tr_label(LABELS.get(self.operation).copied().unwrap_or("Pocket")),
                "tool": self.tool()?,
                "depth": answer["min_z"].as_f64().map_or(0.0, |z| -z),
                "length_mm": answer["cutting_length_mm"].as_f64().unwrap_or(0.0),
                "seconds": answer["estimated_seconds"].as_f64().unwrap_or(0.0),
            }],
        });
        if !stock.is_null() {
            call["stock"] = stock;
        }
        Ok(call)
    }
}

/// The command that works `operations` out, and its call: `cam.job`, or `cam.setups` when the part is
/// held in several ways.
fn job_call(operations: &[Fields]) -> Result<(&'static str, Value), String> {
    let setups: Vec<&[Fields]> = operations.chunk_by(|a, b| a.held == b.held).collect();
    // What is left at the end is compared with the body that is being cut.
    let with_part = |mut call: Value| {
        if let Some(body) = part_cut(operations).filter(|_| !call["stock"].is_null()) {
            call["part"] = json!(body);
        }
        call
    };
    if let [only] = setups.as_slice() {
        return Ok(("cam.job", with_part(job_params(only)?)));
    }
    let mut call = json!({"title": "Job"});
    let mut each = Vec::with_capacity(setups.len());
    for (n, operations) in setups.iter().enumerate() {
        let mut one = job_params(operations).map_err(|e| format!("{}: {e}", held_name(n)))?;
        if let Some(one) = one.as_object_mut() {
            one.remove("title");
            for shared in ["stock", "dialect"] {
                if let Some(v) = one.remove(shared) {
                    call[shared] = v;
                }
            }
        }
        each.push(one);
    }
    call["setups"] = Value::Array(each);
    Ok(("cam.setups", with_part(call)))
}

/// The one body the operations read, or whose faces they do; nothing when it is none or several.
fn part_cut(operations: &[Fields]) -> Option<&str> {
    let mut bodies = operations.iter().filter_map(Fields::part);
    let first = bodies.next()?;
    bodies.all(|body| body == first).then_some(first)
}

fn held_name(held: usize) -> String {
    torno_ui_text::format("ui.cam.held_n", &[("n", &(held + 1).to_string())])
}

/// The `cam.job` call for `operations`, whose setup is the first one's (they share it).
fn job_params(operations: &[Fields]) -> Result<Value, String> {
    let mut job = json!({"title": "Job"});
    let mut calls = Vec::with_capacity(operations.len());
    for (i, op) in operations.iter().enumerate() {
        let mut call = op.params().map_err(|e| format!("{}. {}: {e}", i + 1, op.label()))?;
        // The name is a comment in the program, which a control reads in Latin letters.
        if op.label().chars().all(|c| c <= '\u{ff}') {
            call["name"] = json!(op.label());
        }
        if let Some(call) = call.as_object_mut() {
            call.remove("path");
            for shared in ["setup", "stock", "dialect"] {
                if let Some(v) = call.remove(shared) {
                    job[shared] = v;
                }
            }
        }
        calls.push(call);
    }
    job["operations"] = Value::Array(calls);
    Ok(job)
}

/// Open the window with its defaults, or bring it to `operation` when it is open.
pub fn open(app: &mut SolveApp, operation: Option<usize>) {
    let fresh = app.cam_panel.is_none();
    let mut panel = app.cam_panel.take().unwrap_or_default();
    if let Some(op) = operation.filter(|o| *o < OPERATIONS.len()) {
        panel.fields.operation = op;
    }
    if fresh {
        refresh_library(app, &mut panel);
    }
    follow_design(app, &mut panel);
    refresh_design(app, &mut panel);
    // A face selected before the button was pressed is what the operation is for.
    if panel.fields.takes_body() {
        if operation.is_some() {
            take_body(app, &mut panel);
        }
    } else if panel.offered.is_some() && panel.fields.takes_outline() {
        take_face(app, &mut panel);
    }
    work_out(app, &mut panel);
    work_out_job(app, &mut panel);
    app.cam_panel = Some(panel);
}

/// The one flat face selected in the design, as its body and the point picked.
fn selected_face(app: &SolveApp) -> Option<(String, Vec3)> {
    let [torno_engine::Sel::Face { body, index, point }] = app.session.selection.as_slice() else { return None };
    crate::dialogs::planar_face(&app.session, body, *index)?;
    Some((body.clone(), *point))
}

/// The side of the part that is up in an answer, as the program names it (`Y-`), when the part is
/// not as it was modelled.
fn way_up(answer: &Value) -> Option<String> {
    torno_engine::cmd::cam_frame::way_up(&answer["frame"])
}

/// Takes the outline from the face selected in the design, and the depth too when there is one to
/// take: the face lies below the top of its body, or the operation goes down its holes.
fn take_face(app: &SolveApp, panel: &mut CamPanel) {
    let Some((body, at)) = panel.offered.take() else { return };
    if matches!(panel.fields.operation_name(), "drill" | "bore") || torno_engine::cmd::cam_face::depth(&app.session, &body, at).is_some() {
        panel.fields.depth.clear();
    }
    panel.fields.profile.clear();
    panel.fields.sketch = None;
    panel.fields.face = Some((body, at));
    panel.fields.open = true;
    refresh_design(app, panel);
}

/// Takes the body selected in the design, or the first there is, whole: down to its lowest point.
fn take_body(app: &SolveApp, panel: &mut CamPanel) {
    use torno_engine::Sel;
    if let [Sel::Body { name: body } | Sel::Face { body, .. } | Sel::Edge { body, .. }] = app.session.selection.as_slice() {
        panel.fields.body = Some(body.clone());
    }
    panel.fields.depth.clear();
    refresh_design(app, panel);
}

/// The design's sketches and selected face for the outline choice, and a fingerprint of the one
/// picked so the answer is made again when it changes. A sketch that is gone is let go of; a face
/// that is gone stays, and the answer says so.
fn refresh_design(app: &SolveApp, panel: &mut CamPanel) {
    panel.sketches = torno_engine::cmd::cam_sketch::sketches(&app.session);
    if panel.fields.sketch.is_some_and(|id| !panel.sketches.iter().any(|(s, _)| *s == id)) {
        panel.fields.sketch = None;
    }
    panel.offered = selected_face(app).filter(|face| panel.fields.face.as_ref() != Some(face));
    if panel.fields.takes_body() {
        panel.bodies = cam_body::bodies(&app.session);
        if panel.fields.body.is_none() {
            panel.fields.body = panel.bodies.first().cloned();
        }
    }
    let now = (app.session.revision, std::sync::Arc::as_ptr(&app.session.doc).addr(), panel.fields.source());
    if panel.read.as_ref() == Some(&now) {
        return;
    }
    panel.fields.design = match &now.2 {
        Source::Body(body) => cam_body::fingerprint(&app.session, body),
        Source::Face(body, at) => torno_engine::cmd::cam_face::fingerprint(&app.session, body, *at),
        Source::Sketch(id) => torno_engine::cmd::cam_sketch::fingerprint(&app.session, *id),
        Source::Typed => 0,
    };
    panel.read = Some(now);
}

/// Works the operation out again when something in it changed. Until the answer is in, the window
/// goes on showing the last one, says so and offers none of it to be saved.
fn work_out(app: &SolveApp, panel: &mut CamPanel) {
    if panel.current() {
        panel.later.stop();
        return;
    }
    let worked = match panel.fields.params() {
        Ok(params) => {
            let id = format!("cam.{}", panel.fields.operation_name());
            panel.later.answer(panel.fields.clone(), ask(app, id, params))
        }
        Err(e) => {
            panel.later.stop();
            Some(Worked::of(Err(e)))
        }
    };
    if let Some(Worked { result, drawn, lines }) = worked {
        // Another path is shown whole.
        panel.play = Play::default();
        (panel.drawn, panel.lines) = (drawn, lines.into_iter().next().unwrap_or_default());
        panel.result = Some((panel.fields.clone(), result));
    }
}

/// A command of the engine to be run beside the window, on a copy of the design.
fn ask(app: &SolveApp, id: String, params: Value) -> impl FnOnce() -> Worked + Send + 'static {
    let mut design = app.session.scratch();
    move || Worked::of(design.execute(&id, &params).map_err(|e| e.to_string()))
}

/// Works the job out again when it shows and something in it changed.
fn work_out_job(app: &SolveApp, panel: &mut CamPanel) {
    if !panel.shows_job() {
        panel.job.later.stop();
        return;
    }
    let key = (panel.job.asked(&panel.fields), app.session.revision, std::sync::Arc::as_ptr(&app.session.doc).addr());
    if panel.job.result.as_ref().is_some_and(|(k, _)| *k == key) {
        panel.job.later.stop();
        return;
    }
    let worked = match job_call(&key.0) {
        Ok((id, params)) => panel.job.later.answer(key.clone(), ask(app, id.into(), params)),
        Err(e) => {
            panel.job.later.stop();
            Some(Worked::of(Err(e)))
        }
    };
    if let Some(Worked { result, lines, .. }) = worked {
        panel.job.lines = lines;
        panel.job.result = Some((key, result));
    }
}

impl CamPanel {
    /// Whether the numbers, or the program, on show are the job's: on its own tab, and on the last
    /// one when that is what was chosen there. A new setup has none yet.
    fn shows_job(&self) -> bool {
        self.fields.held < self.job.count() && (self.page == JOB_TAB || (self.page == CODE_TAB && self.job.whole == 1))
    }

    /// Whether the operation's answer is the one of the fields as they are now.
    fn current(&self) -> bool {
        self.result.as_ref().is_some_and(|(k, _)| *k == self.fields)
    }

    /// How long the answer that should be on show has been worked out for, while it is not in.
    fn waiting(&self) -> Option<std::time::Duration> {
        if self.shows_job() { self.job.later.waiting() } else { self.later.waiting() }
    }

    /// How what the job leaves differs from the part, when that was compared.
    fn finished(&self) -> &Value {
        let answer = self.job.result.as_ref().and_then(|(_, r)| r.as_ref().ok());
        answer.map_or(&Value::Null, |v| &v["finished"])
    }

    /// Where the job on show leaves most to take off, and where it cuts furthest into the part.
    fn marks(&self) -> [Option<Vec3>; 2] {
        ["left_at", "gouged_at"].map(|key| vector(&self.finished()[key]).filter(|_| self.shows_job()))
    }

    /// The answer on show, or why there is none: of the job, that of the setup on show.
    fn shown(&self) -> Option<Result<&Value, &String>> {
        if !self.shows_job() {
            return self.result.as_ref().map(|r| r.1.as_ref());
        }
        let result = self.job.result.as_ref()?.1.as_ref();
        Some(result.map(|v| v["setups"].as_array().map_or(v, |all| all.get(self.fields.held).unwrap_or(&Value::Null))))
    }
}

/// A number as typed back into a field: no trailing zeros.
fn typed(v: &Value, key: &str) -> String {
    v[key].as_f64().map_or_else(String::new, |x| format!("{x}"))
}

/// Reads the saved tools again, keeping the same tool chosen when it is still there.
fn refresh_library(app: &mut SolveApp, panel: &mut CamPanel) {
    let chosen = panel.library_pick.checked_sub(1).and_then(|i| panel.library.get(i)).and_then(|t| t["name"].as_str().map(str::to_string));
    match app.session.execute("cam.tools", &json!({})) {
        Ok(v) => {
            panel.library = v["tools"].as_array().cloned().unwrap_or_default();
            panel.library_error = None;
        }
        Err(e) => {
            panel.library.clear();
            panel.library_error = Some(e.to_string());
        }
    }
    panel.library_pick = chosen.and_then(|n| panel.library.iter().position(|t| t["name"].as_str() == Some(n.as_str()))).map_or(0, |i| i + 1);
}

/// Fills the tool fields from the saved tool the choice shows.
fn pick_tool(panel: &mut CamPanel) {
    let Some(t) = panel.library_pick.checked_sub(1).and_then(|i| panel.library.get(i)).cloned() else { return };
    let f = &mut panel.fields;
    f.diameter = typed(&t, "diameter");
    f.feed = typed(&t, "feed");
    f.plunge_feed = typed(&t, "plunge_feed");
    f.spindle_rpm = typed(&t, "spindle_rpm");
    f.flutes = typed(&t, "flutes");
    f.corner = if t["corner"].as_f64() == Some(0.0) { String::new() } else { typed(&t, "corner") };
    if t["kind"].as_str() == Some("v_cutter") {
        f.angle = typed(&t, "angle");
    }
    panel.tool_name = t["name"].as_str().unwrap_or_default().to_string();
}

/// Saves the tool the fields describe under the typed name, replacing a saved tool of that name.
fn save_tool(app: &mut SolveApp, panel: &mut CamPanel) {
    let f = &panel.fields;
    let call = (|| -> Result<Value, String> {
        let kind = match f.operation_name() {
            "chamfer" => "v_cutter",
            "drill" => "drill",
            _ => "end_mill",
        };
        let mut c = f.tool()?;
        c["name"] = json!(panel.tool_name);
        c["kind"] = json!(kind);
        c["flutes"] = json!(number("Flutes", &f.flutes)?.max(0.0) as u32);
        if kind == "v_cutter" {
            c["angle"] = json!(number("Cutter angle", &f.angle)?);
        }
        Ok(c)
    })();
    match call.and_then(|c| app.session.execute("cam.tool_save", &c).map_err(|e| e.to_string())) {
        Ok(_) => {
            refresh_library(app, panel);
            panel.library_pick = panel
                .library
                .iter()
                .position(|t| t["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(panel.tool_name.trim())))
                .map_or(0, |i| i + 1);
        }
        Err(e) => panel.library_error = Some(e),
    }
}

/// Takes the chosen saved tool out of the library.
fn delete_tool(app: &mut SolveApp, panel: &mut CamPanel) {
    let Some(name) = panel.library_pick.checked_sub(1).and_then(|i| panel.library.get(i)).and_then(|t| t["name"].as_str().map(str::to_string)) else {
        return;
    };
    match app.session.execute("cam.tool_delete", &json!({"name": name})) {
        Ok(_) => {
            panel.library_pick = 0;
            refresh_library(app, panel);
        }
        Err(e) => panel.library_error = Some(e.to_string()),
    }
}

/// Fills the feed and spindle fields from the material, the tool and its flutes.
fn suggest(app: &mut SolveApp, panel: &mut CamPanel) {
    let f = &panel.fields;
    let call = (|| -> Result<Value, String> {
        Ok(json!({
            "material": MATERIALS.get(f.material).map_or("aluminium", |m| m.0),
            "diameter": number("Tool diameter", &f.diameter)?,
            "flutes": number("Flutes", &f.flutes)?.max(0.0) as u32,
        }))
    })();
    let answer = call.and_then(|c| app.session.execute("cam.feeds_speeds", &c).map_err(|e| e.to_string()));
    match answer {
        Ok(v) => {
            let n = |k: &str| v["tool"][k].as_f64().map_or_else(String::new, |x| format!("{x:.0}"));
            panel.fields.feed = n("feed");
            panel.fields.plunge_feed = n("plunge_feed");
            panel.fields.spindle_rpm = n("spindle_rpm");
            panel.suggest_error = None;
        }
        Err(e) => panel.suggest_error = Some(e),
    }
}

/// "1 234 moves" style numbers need no thousands logic: the report shows plain values.
fn stat(v: &Value, key: &str, unit: &str, digits: usize) -> String {
    match v[key].as_f64() {
        Some(n) => format!("{n:.digits$} {unit}"),
        None => "-".into(),
    }
}

/// What the simulated removal found, when a stock was given: the volume taken, and the two
/// mistakes a program can be stopped for before it reaches a machine.
fn simulation_rows(ui: &mut egui::Ui, sim: &Value) {
    if sim.is_null() {
        return;
    }
    if let Some(e) = sim["error"].as_str() {
        ui_kit::row(ui, torno_ui_text::tr_label("Simulation"), |ui| ui_kit::text(ui, e, ui_kit::Text::Error("cam_sim_error")));
        return;
    }
    let removed = stat(sim, "removed_mm3", "mm\u{b3}", 0);
    ui_kit::row(ui, torno_ui_text::tr("ui.cam.sim_removed"), |ui| ui_kit::text(ui, &removed, ui_kit::Text::Cell));
    let rapids = match sim["rapid_in_material"].as_u64() {
        Some(0) => torno_ui_text::tr("ui.cam.sim_none").to_string(),
        Some(n) => {
            let at = sim["first_rapid_in_material"].as_array().map(|a| {
                let c: Vec<String> = a.iter().filter_map(Value::as_f64).map(|x| format!("{x:.1}")).collect();
                c.join(", ")
            });
            format!("{n} ({})", at.unwrap_or_default())
        }
        None => "-".into(),
    };
    ui_kit::row(ui, torno_ui_text::tr("ui.cam.sim_rapids"), |ui| ui_kit::text(ui, &rapids, ui_kit::Text::Cell));
    let below = if sim["below_stock"].as_bool().unwrap_or(false) { torno_ui_text::tr("ui.cam.sim_yes") } else { torno_ui_text::tr("ui.cam.sim_no") };
    ui_kit::row(ui, torno_ui_text::tr("ui.cam.sim_below"), |ui| ui_kit::text(ui, below, ui_kit::Text::Cell));
}

/// How what is left after the whole job differs from the part.
fn finished_rows(ui: &mut egui::Ui, finished: &Value) {
    if finished.is_null() {
        return;
    }
    ui_kit::section_heading(ui, torno_ui_text::tr("ui.cam.fin"));
    if let Some(e) = finished["error"].as_str() {
        ui_kit::text(ui, e, ui_kit::Text::Error("cam_fin_error"));
        return;
    }
    let volume = |key: &str| match finished[key].as_f64() {
        Some(v) if v > 0.0 => stat(finished, key, "mm\u{b3}", usize::from(v < 10.0)),
        _ => torno_ui_text::tr("ui.cam.sim_none").to_string(),
    };
    let left = volume("left_mm3");
    ui_kit::row(ui, torno_ui_text::tr("ui.cam.fin_left"), |ui| ui_kit::text(ui, &left, ui_kit::Text::Cell));
    let mut gouged = volume("gouged_mm3");
    let bad = finished["gouged_setup"].as_u64();
    if let Some(n) = bad {
        gouged = format!("{gouged} ({})", torno_ui_text::format("ui.cam.held_n", &[("n", &n.to_string())]));
    }
    let warn = |is: bool| if is { ui_kit::Text::Value("cam_fin", true) } else { ui_kit::Text::Cell };
    ui_kit::row(ui, torno_ui_text::tr("ui.cam.fin_gouged"), |ui| ui_kit::text(ui, &gouged, warn(bad.is_some())));
    if finished["outside_block"].as_bool() == Some(true) {
        ui_kit::row(ui, torno_ui_text::tr("ui.cam.fin_outside"), |ui| ui_kit::text(ui, torno_ui_text::tr("ui.cam.sim_yes"), warn(true)));
    }
}

fn duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn save(app: &mut SolveApp, name: &str, ext: &'static str, text: String) {
    app.pick_save(name, &[ext], move |app, path| {
        let Some(path) = path else { return };
        if let Err(e) = std::fs::write(&path, text.as_bytes()) {
            let text = format!("{}: {e}", torno_ui_text::tr("ui.cam.save_failed"));
            app.set_status(text, true);
        }
    });
}

/// The setup sheet's text for the current answer, or why there is none.
fn sheet_text(app: &mut SolveApp, panel: &CamPanel) -> Result<String, String> {
    if panel.shows_job() {
        // One sheet for every setup: the operator turns the part between them.
        let text = panel.job.result.as_ref().and_then(|(_, r)| r.as_ref().ok()).and_then(|v| v["sheet"].as_str());
        return text.map(str::to_string).ok_or_else(|| torno_ui_text::tr("ui.cam.no_toolpath").to_string());
    }
    let Some((_, Ok(answer))) = panel.result.as_ref().filter(|_| panel.current()) else {
        return Err(torno_ui_text::tr("ui.cam.no_toolpath").to_string());
    };
    let call = panel.fields.sheet(answer)?;
    let sheet = app.session.execute("cam.setup_sheet", &call).map_err(|e| e.to_string())?;
    sheet["text"].as_str().map(str::to_string).ok_or_else(|| torno_ui_text::tr("ui.cam.no_toolpath").to_string())
}

/// The tab strip and the tab chosen.
fn form(ui: &mut egui::Ui, ctx: &egui::Context, panel: &mut CamPanel, asked: &mut Asked) {
    ui_kit::segmented(ui, &mut panel.page, &TABS, Default::default());
    panel.page = panel.page.min(TABS.len() - 1);
    match panel.page {
        0 => operation_tab(ui, panel, asked),
        1 => tool_tab(ui, panel, asked),
        2 => cut_tab(ui, &mut panel.fields),
        JOB_TAB => job_tab(ui, panel, asked),
        _ => code_tab(ui, ctx, panel, asked),
    }
}

/// Which way of holding the part is on show; the choice after the last is a new one.
fn setup_choice(ui: &mut egui::Ui, panel: &mut CamPanel, new: bool) {
    let count = panel.job.count();
    let mut names: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
    if new && count < MAX_SETUPS || panel.fields.held >= count {
        names.push(torno_ui_text::tr("ui.cam.held_new").to_string());
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut held = panel.fields.held;
    ui_kit::choice_row(ui, torno_ui_text::tr("ui.cam.held"), "cam_held", &mut held, &names);
    panel.job.turn_to(&mut panel.fields, held);
}

fn job_tab(ui: &mut egui::Ui, panel: &mut CamPanel, asked: &mut Asked) {
    // What the whole job shares, then what each way of holding the part has of its own.
    let f = &mut panel.fields;
    ui_kit::text_row(ui, torno_ui_text::tr_label("Stock size"), &mut f.stock, torno_ui_text::tr("ui.cam.hint_stock"));
    let dialects: Vec<&str> = ["ISO (Fanuc, LinuxCNC)", "GRBL"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
    ui_kit::choice_row(ui, torno_ui_text::tr_label("G-code"), "cam_dialect", &mut f.dialect, &dialects);
    if panel.job.count() > 0 {
        setup_choice(ui, panel, true);
    }
    let f = &mut panel.fields;
    ui_kit::choice_row(ui, torno_ui_text::tr_label("Work offset"), "cam_wcs", &mut f.wcs, &WCS);
    ui_kit::text_row(ui, torno_ui_text::tr_label("Machine minimum"), &mut f.travel_min, "x,y,z");
    ui_kit::text_row(ui, torno_ui_text::tr_label("Machine maximum"), &mut f.travel_max, "x,y,z");
    job_rows(ui, panel, asked);
}

/// The operations of the setup on show in the order they are cut, each with its tool and what can be
/// done with it.
fn job_rows(ui: &mut egui::Ui, panel: &CamPanel, asked: &mut Asked) {
    let (job, held) = (&panel.job, panel.fields.held);
    if job.unreadable {
        ui_kit::text(ui, torno_ui_text::tr("ui.cam.job_unreadable"), ui_kit::Text::Error("cam_job_unreadable"));
    }
    if held >= job.count() {
        return;
    }
    ui_kit::section_heading(ui, "Operations");
    let answered = panel.shown().and_then(Result::ok);
    let first = job.operations.iter().take_while(|op| op.held < held).count();
    for (n, op) in job.operations.iter().skip(first).take_while(|op| op.held == held).enumerate() {
        let i = first + n;
        let name = format!("{}. {}", n + 1, op.label());
        let number = answered.and_then(|v| v["operations"][n]["number"].as_u64()).map(|n| format!("T{n}, ")).unwrap_or_default();
        ui_kit::row(ui, &name, |ui| {
            ui.push_id(("cam_job_row", i), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let last = job.operations.get(i + 1).is_none_or(|next| next.held != held);
                if ui_kit::compact_button(ui, ui_kit::MOVE_UP, "Move up", n > 0, false).clicked() {
                    asked.job = Some(JobEdit::Swap(i.saturating_sub(1)));
                }
                if ui_kit::compact_button(ui, ui_kit::MOVE_DOWN, "Move down", !last, false).clicked() {
                    asked.job = Some(JobEdit::Swap(i));
                }
                if ui_kit::icon_action(ui, torno_ui_text::tr_label("Edit"), "edit", job.editing != Some(i), false).clicked() {
                    asked.job = Some(JobEdit::Open(i));
                }
                if ui_kit::bin_button(ui, "Remove").clicked() {
                    asked.job = Some(JobEdit::Remove(i));
                }
                ui_kit::text(ui, &format!("{number}{} mm", op.diameter.trim()), ui_kit::Text::Cell);
            });
        });
    }
}

fn cut_tab(ui: &mut egui::Ui, f: &mut Fields) {
    let chamfer = f.operation_name() == "chamfer";
    let mut rows: Vec<(&str, &mut String, &str)> = Vec::new();
    if !chamfer {
        let hint = if f.takes_body() {
            torno_ui_text::tr("ui.cam.body_hint")
        } else if f.faced().is_some() {
            torno_ui_text::tr("ui.cam.face_hint")
        } else {
            "mm"
        };
        rows.push(("Depth", &mut f.depth, hint));
        rows.push(("Step down", &mut f.step_down, "mm"));
    }
    rows.push(("Safe height", &mut f.safe_z, "mm"));
    if !chamfer {
        rows.push(("Stepover", &mut f.stepover, "0 - 0.5"));
    }
    for (label, value, hint) in rows {
        ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, hint);
    }
}

fn tool_tab(ui: &mut egui::Ui, panel: &mut CamPanel, asked: &mut Asked) {
    let names: Vec<&str> =
        std::iter::once(torno_ui_text::tr("ui.cam.lib_none")).chain(panel.library.iter().map(|t| t["name"].as_str().unwrap_or_default())).collect();
    let before = panel.library_pick;
    ui_kit::choice_row(ui, torno_ui_text::tr("ui.cam.lib_pick"), "cam_library", &mut panel.library_pick, &names);
    asked.lib_picked = panel.library_pick != before;
    ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.lib_name"), &mut panel.tool_name, "");
    ui.horizontal(|ui| {
        if ui_kit::icon_label_button(ui, torno_ui_text::tr("ui.cam.lib_save"), "save", !panel.tool_name.trim().is_empty(), false).clicked() {
            asked.lib_save = true;
        }
        if ui_kit::icon_label_button(ui, torno_ui_text::tr("ui.cam.lib_delete"), "delete", panel.library_pick > 0, true).clicked() {
            asked.lib_delete = true;
        }
    });
    if let Some(e) = &panel.library_error {
        ui_kit::text(ui, e, ui_kit::Text::Error("cam_library_error"));
    }
    let f = &mut panel.fields;
    let mats: Vec<&str> = MATERIALS.iter().map(|m| torno_ui_text::tr_label(m.1)).collect();
    ui_kit::choice_row(ui, torno_ui_text::tr_label("Material"), "cam_material", &mut f.material, &mats);
    ui_kit::text_row(ui, torno_ui_text::tr_label("Flutes"), &mut f.flutes, "1 - 12");
    let end_mill = f.end_mill();
    for (label, value, hint) in [
        ("Tool diameter", &mut f.diameter, "mm"),
        ("Feed", &mut f.feed, "mm/min"),
        ("Plunge feed", &mut f.plunge_feed, "mm/min"),
        ("Spindle speed", &mut f.spindle_rpm, "rpm"),
    ] {
        ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, hint);
        if end_mill && label == "Tool diameter" {
            ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.corner"), &mut f.corner, torno_ui_text::tr("ui.cam.hint_corner"));
        }
    }
    ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.tool_number"), &mut f.number, torno_ui_text::tr("ui.cam.hint_number"));
    if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Suggest feeds and speeds"), "settings", true, false).clicked() {
        asked.suggest = true;
    }
    if let Some(e) = &panel.suggest_error {
        ui_kit::text(ui, e, ui_kit::Text::Error("cam_suggest_error"));
    }
}

/// Where the operation's geometry comes from: the typed values, the face taken from the design or
/// one of its sketches, with the rows that choose among a face's holes or a sketch's profiles.
fn source_rows(ui: &mut egui::Ui, panel: &mut CamPanel, asked: &mut Asked) {
    let f = &mut panel.fields;
    let face = f.face.as_ref().map(|(body, _)| torno_ui_text::format("ui.cam.face_on", &[("body", body)]));
    if face.is_some() || !panel.sketches.is_empty() {
        let names: Vec<&str> = std::iter::once(torno_ui_text::tr("ui.cam.sketch_typed"))
            .chain(face.as_deref())
            .chain(panel.sketches.iter().map(|s| s.1.as_str()))
            .collect();
        let first = 1 + usize::from(face.is_some());
        let picked = match (&face, f.sketch) {
            (Some(_), _) => 1,
            (None, Some(id)) => panel.sketches.iter().position(|s| s.0 == id).map_or(0, |i| i + first),
            (None, None) => 0,
        };
        let mut pick = picked;
        ui_kit::choice_row(ui, torno_ui_text::tr("ui.cam.sketch_pick"), "cam_sketch", &mut pick, &names);
        if pick != picked {
            f.face = None;
            f.open = false;
            f.sketch = pick.checked_sub(first).and_then(|i| panel.sketches.get(i)).map(|s| s.0);
        }
    }
    if panel.offered.is_some() && ui_kit::icon_label_button(ui, torno_ui_text::tr("ui.cam.face_take"), "plane", true, false).clicked() {
        asked.take_face = true;
    }
    if f.sketch.is_some() {
        ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.sketch_profile"), &mut f.profile, "0");
        ui_kit::checkbox(ui, torno_ui_text::tr("ui.cam.from_behind"), &mut f.from_behind);
    }
    if f.face.is_some() && matches!(f.operation_name(), "drill" | "bore") {
        ui_kit::text_row(ui, torno_ui_text::tr_label("Hole diameter"), &mut f.face_hole, torno_ui_text::tr("ui.cam.face_hint"));
        if f.operation_name() == "bore" {
            ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.face_hole_number"), &mut f.profile, "0");
        }
    }
}

/// The body to mill, how it is held and what is asked of the way it is done.
fn body_rows(ui: &mut egui::Ui, panel: &mut CamPanel) {
    let f = &mut panel.fields;
    // One that is no longer in the design stays on show: the answer says that it is gone.
    let gone = f.body.as_ref().filter(|b| !panel.bodies.contains(b));
    let names: Vec<&str> = panel.bodies.iter().chain(gone).map(String::as_str).collect();
    let picked = f.body.as_deref().and_then(|b| names.iter().position(|n| *n == b));
    if let Some(picked) = picked {
        let mut pick = picked;
        ui_kit::choice_row(ui, torno_ui_text::tr_label("Body"), "cam_body", &mut pick, &names);
        if pick != picked {
            f.body = names.get(pick).map(|n| (*n).to_string());
        }
    }
    let ways: Vec<&str> = WAYS.iter().map(|w| w.0).collect();
    ui_kit::choice_row(ui, torno_ui_text::tr("ui.cam.way_up"), "cam_up", &mut f.up, &ways);
    if f.operation_name() == "parallel" {
        ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.direction"), &mut f.direction, torno_ui_text::tr("ui.cam.hint_direction"));
    }
    ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.leave"), &mut f.leave, "mm");
}

fn operation_tab(ui: &mut egui::Ui, panel: &mut CamPanel, asked: &mut Asked) {
    let f = &mut panel.fields;
    let ops: Vec<&str> = LABELS.iter().map(|l| torno_ui_text::tr_label(l)).collect();
    ui_kit::choice_row(ui, torno_ui_text::tr_label("Operation"), "cam_operation", &mut f.operation, &ops);
    let operation = f.operation_name();
    let mut from_design = false;
    if f.takes_outline() {
        source_rows(ui, panel, asked);
        from_design = panel.fields.sketch.is_some() || panel.fields.face.is_some();
    }
    let f = &mut panel.fields;
    match operation {
        "parallel" | "rough" | "waterline" => body_rows(ui, panel),
        "drill" if from_design => cycle_rows(ui, f),
        "bore" if from_design && f.face.is_none() => {
            ui_kit::text_row(ui, torno_ui_text::tr_label("Hole diameter"), &mut f.hole_diameter, "mm");
        }
        _ if from_design => {}
        "drill" => {
            ui_kit::text_row(ui, torno_ui_text::tr_label("Holes"), &mut f.holes, "x,y; x,y");
            cycle_rows(ui, f);
        }
        "slot" => {
            ui_kit::text_row(ui, torno_ui_text::tr_label("From"), &mut f.from, "x,y");
            ui_kit::text_row(ui, torno_ui_text::tr_label("To"), &mut f.to, "x,y");
            ui_kit::text_row(ui, torno_ui_text::tr_label("Slot width"), &mut f.slot_width, "mm");
        }
        "bore" => {
            ui_kit::text_row(ui, torno_ui_text::tr_label("Centre"), &mut f.centre, "x,y");
            ui_kit::text_row(ui, torno_ui_text::tr_label("Hole diameter"), &mut f.hole_diameter, "mm");
        }
        _ => {
            ui_kit::section_heading(ui, "Shape");
            for (label, value) in [("X", &mut f.x), ("Y", &mut f.y), ("Width", &mut f.width), ("Height", &mut f.height)] {
                ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, "mm");
            }
        }
    }
    if matches!(operation, "pocket" | "contour" | "rough" | "waterline") {
        ui_kit::text_row(ui, torno_ui_text::tr("ui.cam.ramp"), &mut panel.fields.ramp, torno_ui_text::tr("ui.cam.hint_ramp"));
    }
    let f = &mut panel.fields;
    if operation == "pocket" {
        ui_kit::checkbox(ui, torno_ui_text::tr("ui.cam.open_sides"), &mut f.open);
    }
    if operation == "contour" {
        let sides: Vec<&str> = ["Outside", "Inside", "On the line"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
        ui_kit::choice_row(ui, torno_ui_text::tr_label("Side"), "cam_side", &mut f.side, &sides);
    }
    if operation == "chamfer" {
        let sides: Vec<&str> = ["Outside", "Inside"].iter().map(|l| torno_ui_text::tr_label(l)).collect();
        ui_kit::choice_row(ui, torno_ui_text::tr_label("Side"), "cam_side", &mut f.side, &sides);
        for (label, value, hint) in
            [("Chamfer width", &mut f.chamfer_width, "mm"), ("Cutter angle", &mut f.angle, "deg"), ("Flat tip", &mut f.tip, "mm")]
        {
            ui_kit::text_row(ui, torno_ui_text::tr_label(label), value, hint);
        }
    }
}

/// The program, with what can be done with it. Why there is none stands with the numbers below.
fn code_tab(ui: &mut egui::Ui, ctx: &egui::Context, panel: &mut CamPanel, asked: &mut Asked) {
    if !panel.job.operations.is_empty() {
        // Its own id: the page tabs above are the same control and would share its clicks.
        ui.push_id("cam_job_scope", |ui| ui_kit::segmented(ui, &mut panel.job.whole, &["This operation", "Whole job"], Default::default()));
        if panel.job.whole == 1 && panel.job.count() > 1 {
            setup_choice(ui, panel, false);
        }
    }
    computing_row(ui, panel);
    let Some(Ok(v)) = panel.shown() else { return };
    let code = v["gcode"].as_str().unwrap_or_default();
    let of_setup = panel.job.lines.get(if panel.job.lines.len() > 1 { panel.fields.held } else { 0 });
    let starts: &[usize] = if panel.shows_job() { of_setup.map_or(&[], Vec::as_slice) } else { &panel.lines };
    let height = ui_kit::row_height() * CODE_ROWS;
    // Only the lines in view are laid out: a program can have a million.
    let row = ui.painter().layout_no_wrap("G".into(), egui::FontId::monospace(Tokens::get().font_small), Tokens::get().form_dim).size().y;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().min_scrolled_height(height).max_height(height).show_rows(ui, row, starts.len(), |ui, range| {
            ui_kit::text(ui, lines(code, starts, range), ui_kit::Text::MonoNote("cam_gcode"));
        });
    });
    // What it says is for what was typed before.
    let ready = panel.waiting().is_none();
    ui.horizontal_wrapped(|ui| {
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Copy G-code"), "copy", ready, false).clicked() {
            ctx.copy_text(code.to_string());
        }
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Save G-code"), "save", ready, false).clicked() {
            let name = if panel.shows_job() && panel.job.count() > 1 { format!("setup-{}.nc", panel.fields.held + 1) } else { "toolpath.nc".into() };
            asked.save_code = Some((name, code.to_string()));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Copy setup sheet"), "copy", ready, false).clicked() {
            asked.copy_sheet = true;
        }
        if ui_kit::icon_label_button(ui, torno_ui_text::tr_label("Save setup sheet"), "save", ready, false).clicked() {
            asked.save_sheet = true;
        }
    });
}

/// Says that what is on show is still being worked out again, and for how long.
fn computing_row(ui: &mut egui::Ui, panel: &CamPanel) {
    if let Some(time) = panel.waiting() {
        let said = torno_ui_text::format("dialog.computing", &[("seconds", &time.as_secs().to_string())]);
        ui_kit::text(ui, &said, ui_kit::Text::Note("cam_computing"));
    }
}

/// The toolpath's numbers and the simulation, or why there is no toolpath.
fn answer(ui: &mut egui::Ui, panel: &CamPanel, asked: &mut Asked) {
    let of_job = panel.shows_job();
    let several = of_job && panel.job.count() > 1;
    let setup = held_name(panel.fields.held);
    ui_kit::section_heading(
        ui,
        if several {
            &setup
        } else if of_job {
            "Whole job"
        } else {
            "Toolpath"
        },
    );
    computing_row(ui, panel);
    match panel.shown() {
        None => {}
        Some(Err(e)) => {
            ui_kit::text(ui, e, ui_kit::Text::Error("cam_error"));
        }
        Some(Ok(v)) => {
            if let Some(up) = way_up(v) {
                ui_kit::row(ui, torno_ui_text::tr("ui.cam.way_up"), |ui| ui_kit::text(ui, &up, ui_kit::Text::Cell));
            }
            let moves = v["moves"].as_u64().map_or_else(|| "-".to_string(), |m| m.to_string());
            ui_kit::row(ui, torno_ui_text::tr_label("Moves"), |ui| ui_kit::text(ui, &moves, ui_kit::Text::Cell));
            let cutting = stat(v, "cutting_length_mm", "mm", 0);
            ui_kit::row(ui, torno_ui_text::tr_label("Cutting length"), |ui| ui_kit::text(ui, &cutting, ui_kit::Text::Cell));
            let time = v["estimated_seconds"].as_f64().map_or_else(|| "-".to_string(), duration);
            ui_kit::row(ui, torno_ui_text::tr_label("Estimated time"), |ui| ui_kit::text(ui, &time, ui_kit::Text::Cell));
            let total = cam_play::total(&panel.drawn.runs);
            if !of_job && total > 0.0 {
                asked.play = Some(cam_play::row(ui, panel.play, total, duration));
                if v["path_truncated"].as_bool() == Some(true) {
                    ui_kit::text(ui, torno_ui_text::tr("ui.cam.path_cut"), ui_kit::Text::Note("cam_path_cut"));
                }
            }
            if v["scallop_mm"].is_number() {
                let ridges = stat(v, "scallop_mm", "mm", 3);
                ui_kit::row(ui, torno_ui_text::tr("ui.cam.ridges"), |ui| ui_kit::text(ui, &ridges, ui_kit::Text::Cell));
            }
            if let Some(changes) = v["tool_changes"].as_u64() {
                ui_kit::row(ui, torno_ui_text::tr("ui.cam.tool_changes"), |ui| ui_kit::text(ui, &changes.to_string(), ui_kit::Text::Cell));
            }
            // Where the part stands in a later setup: what the ones before it left of the block.
            if let Some((bottom, top)) = v["simulation"]["material"]["bottom"].as_f64().zip(v["simulation"]["material"]["top"].as_f64())
                && panel.fields.held > 0
            {
                let from = format!("Z{bottom:.1} \u{2013} Z{top:.1}");
                ui_kit::row(ui, torno_ui_text::tr("ui.cam.sim_material"), |ui| ui_kit::text(ui, &from, ui_kit::Text::Cell));
            }
            simulation_rows(ui, &v["simulation"]);
            if of_job {
                finished_rows(ui, panel.finished());
            }
        }
    }
    let ready = panel.current() && matches!(panel.result, Some((_, Ok(_))));
    let (label, icon) = if panel.job.editing.is_some() { ("ui.cam.job_update", "save") } else { ("ui.cam.job_add", "plus") };
    if (!of_job || panel.job.editing.is_some())
        && ui_kit::icon_label_button(ui, torno_ui_text::tr(label), icon, ready && !panel.job.unreadable, false).clicked()
    {
        asked.job_put = true;
    }
}

/// Draws the open window's toolpath over the model: cuts as solid lines, travel dashed, what the
/// playback has not reached fainter and the tool where it is, a ring where a rapid first runs through the stock and, for the job, where it differs most from the part. Returns how many stretches it drew.
pub(crate) fn paint(app: &SolveApp, painter: &egui::Painter, proj: &crate::viewport::Proj) -> usize {
    let Some(panel) = &app.cam_panel else { return 0 };
    let (tokens, ink) = (Tokens::get(), crate::ink::Ink::get());
    let cut = egui::Stroke::new(1.6, tokens.preview_sketch);
    let travel = egui::Stroke::new(1.0, tokens.rubber_band);
    let at = panel.play.at;
    let mut drawn = 0;
    // Travel first, so the cuts stay on top.
    for cutting in [false, true] {
        for run in panel.drawn.runs.iter().filter(|r| r.cutting == cutting) {
            let (gone, left) = at.map_or_else(|| (run.points.clone(), Vec::new()), |at| run.split(at));
            for (points, strength) in [(left, 0.35), (gone, 1.0)] {
                for line in cam_play::lines(&points, proj) {
                    drawn += 1;
                    let stroke = if cutting { cut } else { travel };
                    let stroke = egui::Stroke::new(stroke.width, stroke.color.gamma_multiply(strength));
                    if cutting {
                        painter.add(egui::Shape::line(line, stroke));
                    } else {
                        painter.extend(ui_kit::dashed_line(&line, painter.clip_rect(), stroke, 5.0, 4.0));
                    }
                }
            }
        }
    }
    if let Some((tip, tool)) = at.and_then(|at| cam_play::tip(&panel.drawn.runs, at)).zip(panel.drawn.tool.as_ref()) {
        tool.paint(painter, proj, tip, tokens.accent);
    }
    if let Some(at) = panel.drawn.crash.and_then(|p| proj.to_screen(p)) {
        painter.circle_stroke(at, 7.0, egui::Stroke::new(2.0, ink.form_error));
    }
    for (at, colour) in panel.marks().into_iter().zip([tokens.warning, ink.form_error]) {
        if let Some(at) = at.and_then(|p| proj.to_screen(p)) {
            painter.circle_filled(at, 3.0, colour);
            painter.circle_stroke(at, 8.0, egui::Stroke::new(2.0, colour));
        }
    }
    drawn
}

/// What the buttons of the window asked for during one frame.
#[derive(Default)]
struct Asked {
    /// The file's name and its text.
    save_code: Option<(String, String)>,
    copy_sheet: bool,
    save_sheet: bool,
    suggest: bool,
    take_face: bool,
    lib_picked: bool,
    lib_save: bool,
    lib_delete: bool,
    /// Put the operation on show in the job, or change one that is there.
    job_put: bool,
    job: Option<JobEdit>,
    /// Where the playback is to be.
    play: Option<Play>,
}

/// Draw the window when it is open. Called once per frame.
pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut panel) = app.cam_panel.take() else { return };
    let title = torno_ui_text::tr_label("Toolpath");
    let mut asked = Asked::default();
    // An undo or another design since the last frame.
    follow_design(app, &mut panel);
    // Beside the design, not over it: the path is drawn there while the fields are typed.
    let (pivot, at) = crate::shell::floating_editor_anchor(app, ctx);
    let operation = panel.fields.operation;
    let (closed, action) = ui_kit::Window::new(egui::Id::unique("sc_cam_panel"), "cam", title)
        .placed(pivot, at)
        .fields()
        .cards(2.0)
        .actions("", torno_ui_text::tr("ui.close"), None)
        .show(ctx, true, |ui| {
            form(ui, ctx, &mut panel, &mut asked);
            // The program's own tab needs the room; why there is none shows everywhere.
            if panel.page != CODE_TAB || !matches!(panel.shown(), Some(Ok(_))) {
                answer(ui, &panel, &mut asked);
            }
        });
    if closed || action != ui_kit::Action::None {
        keep_setup(app, &mut panel);
        return;
    }
    if panel.fields.operation != operation && panel.fields.takes_body() {
        take_body(app, &mut panel);
    }
    if asked.lib_picked {
        pick_tool(&mut panel);
    }
    if asked.lib_save {
        save_tool(app, &mut panel);
    }
    if asked.lib_delete {
        delete_tool(app, &mut panel);
    }
    if asked.suggest {
        suggest(app, &mut panel);
    }
    if asked.job_put {
        put_in_job(app, &mut panel);
    }
    if let Some(edit) = asked.job {
        edit_job(app, &mut panel, edit);
    }
    if !ctx.egui_wants_keyboard_input() {
        keep_setup(app, &mut panel);
    }
    follow_design(app, &mut panel);
    refresh_design(app, &mut panel);
    if asked.take_face {
        take_face(app, &mut panel);
    }
    if let Some(play) = asked.play {
        panel.play = play;
    }
    // The numbers of the whole job are not those of the path that plays.
    if panel.shows_job() {
        panel.play = Play::default();
    }
    if panel.play.running {
        let passed = f64::from(ctx.input(|i| i.stable_dt).min(0.1));
        panel.play = panel.play.after(passed, cam_play::total(&panel.drawn.runs));
        ctx.request_repaint();
    }
    work_out(app, &mut panel);
    work_out_job(app, &mut panel);
    if panel.later.waiting().is_some() || panel.job.later.waiting().is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    if asked.copy_sheet || asked.save_sheet {
        match sheet_text(app, &panel) {
            Ok(text) if asked.copy_sheet => ctx.copy_text(text),
            Ok(text) => save(app, "setup-sheet.txt", "txt", text),
            Err(e) => app.set_status(e, true),
        }
    }
    app.cam_panel = Some(panel);
    if let Some((name, code)) = asked.save_code {
        save(app, &name, "nc", code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Works the operation out as the window does, waiting for the answer.
    fn recompute(app: &mut SolveApp, panel: &mut CamPanel) {
        until(|| {
            work_out(app, panel);
            panel.later.waiting().is_none()
        });
    }

    fn recompute_job(app: &mut SolveApp, panel: &mut CamPanel) {
        until(|| {
            work_out_job(app, panel);
            panel.job.later.waiting().is_none()
        });
    }

    fn until(mut done: impl FnMut() -> bool) {
        for _ in 0..12_000 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no answer in a minute");
    }

    /// Opens the window and waits for its answers.
    fn open(app: &mut SolveApp, operation: Option<usize>) {
        super::open(app, operation);
        settle(app);
    }

    /// Waits for the answers the open window is working out.
    fn settle(app: &mut SolveApp) {
        let mut panel = app.cam_panel.take().unwrap();
        recompute(app, &mut panel);
        recompute_job(app, &mut panel);
        app.cam_panel = Some(panel);
    }

    /// Many seconds of simulation in a test build.
    fn long_job(fields: &mut Fields) {
        for (field, value) in [
            (&mut fields.width, "900"),
            (&mut fields.height, "900"),
            (&mut fields.stock, "900,900,60"),
            (&mut fields.depth, "50"),
            (&mut fields.step_down, "1"),
        ] {
            *field = value.into();
        }
    }

    #[test]
    fn a_long_answer_leaves_the_window_free_and_a_change_replaces_it() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        open(&mut h.app, Some(2));
        let mut panel = h.app.cam_panel.take().unwrap();
        let before = panel.result.clone().unwrap().1.unwrap()["moves"].clone();
        long_job(&mut panel.fields);
        let asked = std::time::Instant::now();
        work_out(&h.app, &mut panel);
        assert!(asked.elapsed() < std::time::Duration::from_secs(2), "{:?}", asked.elapsed());
        assert!(panel.waiting().is_some());
        // The last answer stays on show, and nothing of it can be taken for the new one.
        assert_eq!(panel.shown().unwrap().unwrap()["moves"], before);
        assert!(!panel.current() && sheet_text(&mut h.app, &panel).is_err());
        h.app.cam_panel = Some(panel);
        h.frames(2);
        assert!(h.app.cam_panel.as_ref().unwrap().waiting().is_some(), "still at it");
        let mut panel = h.app.cam_panel.take().unwrap();
        panel.fields = Fields { depth: "1".into(), ..Fields::default() };
        let asked = std::time::Instant::now();
        recompute(&mut h.app, &mut panel);
        assert!(asked.elapsed() < std::time::Duration::from_secs(20), "it did not wait for the long one: {:?}", asked.elapsed());
        assert!(panel.current() && panel.result.clone().unwrap().1.unwrap()["min_z"] == json!(-1.0));
    }

    #[test]
    fn a_long_program_lays_out_only_the_lines_in_view() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        open(&mut h.app, Some(2));
        let panel = h.app.cam_panel.as_mut().unwrap();
        panel.page = CODE_TAB;
        let code: String = (0..50_000).map(|i| format!("X{i}\n")).collect();
        panel.lines = line_starts(&code);
        let Some((_, Ok(v))) = &mut panel.result else { panic!("no answer") };
        v["gcode"] = json!(code);
        h.ctx = egui::Context::default();
        crate::fonts::setup_bundled_fonts(&h.ctx);
        // The first frame only measures the window.
        let (mut laid, mut found) = (0, false);
        for _ in 0..3 {
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1500., 1000.))), ..Default::default() };
            let mut output = h.ctx.run_ui(input, |ui| show(&mut h.app, ui.ctx()));
            output.textures_delta.clear();
            (laid, found) = (0, false);
            for shape in output.shapes {
                if let egui::Shape::Text(text) = shape.shape {
                    laid += text.galley.text().len();
                    found |= text.galley.text().starts_with("X0\nX1\n");
                }
            }
        }
        assert!(found, "the program's first lines show");
        assert!(laid < 4_000, "{laid} characters for a few lines");
    }

    #[test]
    fn the_defaults_make_a_pocket() {
        let p = CamPanel::default().fields.params().unwrap();
        assert_eq!(p["operation"], "pocket");
        assert_eq!(p["outline"].as_array().map(Vec::len), Some(4));
        assert_eq!(p["setup"]["wcs"], json!(54));
        assert!(p["setup"].get("travel").is_none(), "no machine travel typed, none checked");
    }

    #[test]
    fn typed_numbers_are_checked_and_commas_are_decimal_points() {
        let mut f = Fields { diameter: "6,5".into(), ..Fields::default() };
        assert_eq!(f.params().unwrap()["tool"]["diameter"], json!(6.5));
        f.diameter = "abc".into();
        assert!(f.params().is_err());
        f.diameter = "nan".into();
        assert!(f.params().is_err(), "a non-finite number is refused");
        f.diameter = "6".into();
        f.width = "0".into();
        assert!(f.params().is_err(), "a rectangle needs a size");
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
    fn points_and_triples_need_exactly_their_numbers() {
        assert_eq!(point("From", "1, 2").unwrap(), [1.0, 2.0]);
        assert_eq!(triple("Stock size", "80,60,12.5").unwrap(), [80.0, 60.0, 12.5]);
        assert!(point("From", "1").is_err());
        assert!(point("From", "1,2,3").is_err());
        assert!(triple("Stock size", "1,2").is_err());
        assert!(point("From", "1,inf").is_err());
    }

    #[test]
    fn the_job_carries_the_offset_and_the_machine_reach_only_when_both_ends_are_typed() {
        let mut f = Fields { wcs: 2, ..Fields::default() };
        assert_eq!(f.setup().unwrap()["wcs"], json!(56));
        f.travel_min = "0,0,-50".into();
        assert!(f.setup().is_err(), "a minimum without a maximum is a mistake");
        f.travel_max = "300,200,50".into();
        assert_eq!(f.setup().unwrap()["travel"]["max"], json!([300.0, 200.0, 50.0]));
        f.travel_max = "300,200".into();
        assert!(f.setup().is_err());
    }

    #[test]
    fn each_button_names_the_operation_it_opens() {
        assert_eq!(operation_for("cam.slot"), Some(Some(3)));
        assert_eq!(operation_for("cam.drill"), Some(Some(6)));
        assert_eq!(operation_for("cam.setup"), Some(None));
        assert_eq!(operation_for("cam.toolpath"), Some(None));
        assert_eq!(operation_for("cam.feeds_speeds"), None);
        assert_eq!(operation_for("sketch.line"), None);
        for (i, name) in OPERATIONS.iter().enumerate() {
            assert_eq!(operation_for(&format!("cam.{name}")), Some(Some(i)));
        }
    }

    #[test]
    fn each_operation_is_described_and_runs() {
        let mut h = crate::scenario::Harness::new();
        pocketed(&mut h);
        for (operation, name) in OPERATIONS.iter().enumerate() {
            for side in 0..SIDES.len() {
                let f = Fields { operation, side, body: Some("Part".into()), ..Fields::default() };
                let call = f.params().unwrap();
                let id = format!("cam.{name}");
                let r = h.app.session.execute(&id, &call).unwrap_or_else(|e| panic!("{id}: {e}"));
                assert!(r["gcode"].as_str().is_some_and(|g| g.contains("G0")), "{operation} {side}");
            }
        }
    }

    #[test]
    fn the_bore_makes_arcs_and_the_machine_limit_stops_a_program_that_does_not_fit() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let f = Fields { operation: 5, ..Fields::default() };
        let r = h.app.session.execute("cam.bore", &f.params().unwrap()).unwrap();
        assert!(r["gcode"].as_str().unwrap().contains("G3 "));
        let small = Fields { travel_min: "0,0,-10".into(), travel_max: "10,10,10".into(), ..f };
        let e = h.app.session.execute("cam.bore", &small.params().unwrap()).unwrap_err();
        assert!(e.to_string().contains("machine"), "{e}");
    }

    #[test]
    fn feeds_and_speeds_fill_the_tool_fields_and_a_bad_tool_says_why() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel { fields: Fields { feed: "1".into(), spindle_rpm: "1".into(), ..Fields::default() }, ..CamPanel::default() };
        suggest(&mut h.app, &mut panel);
        assert!(panel.suggest_error.is_none());
        assert!(panel.fields.spindle_rpm.parse::<f64>().unwrap() > 10_000.0);
        assert!(panel.fields.feed.parse::<f64>().unwrap() > 100.0);
        panel.fields.diameter = "0".into();
        suggest(&mut h.app, &mut panel);
        assert!(panel.suggest_error.is_some());
    }

    #[test]
    fn a_sketch_replaces_the_typed_shape_and_the_answer_follows_the_design() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        let sk = run(&mut h, "sketch.create", json!({"plane": "XY", "name": "Plate"}))["sketch"].as_u64().unwrap();
        run(&mut h, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 20], [0, 20]], "closed": true}));
        run(&mut h, "sketch.finish", json!({}));

        let mut panel = CamPanel::default();
        refresh_design(&h.app, &mut panel);
        assert_eq!(panel.sketches, vec![(sk, "Plate".to_string())]);
        // Typed values first: the 40 x 30 default rectangle.
        recompute(&mut h.app, &mut panel);
        let typed = panel.result.clone().unwrap().1.unwrap()["cutting_length_mm"].as_f64().unwrap();
        // The sketch's 60 x 20 plate instead, whatever is typed in the shape fields.
        panel.fields.sketch = Some(sk);
        panel.fields.width = "not a number".into();
        refresh_design(&h.app, &mut panel);
        assert!(panel.fields.params().unwrap()["sketch"] == json!(sk) && panel.fields.params().unwrap().get("outline").is_none());
        recompute(&mut h.app, &mut panel);
        let drawn = panel.result.clone().unwrap().1.unwrap()["cutting_length_mm"].as_f64().unwrap();
        assert!((drawn - typed).abs() > 1.0, "typed {typed} mm, sketched {drawn} mm");
        // Drawing more in the sketch makes the next answer again.
        let key = panel.fields.design;
        run(&mut h, "sketch.edit", json!({"sketch": sk}));
        run(&mut h, "sketch.line", json!({"points": [[70, 0], [90, 0], [90, 20], [70, 20]], "closed": true}));
        run(&mut h, "sketch.finish", json!({}));
        refresh_design(&h.app, &mut panel);
        assert_ne!(panel.fields.design, key, "the fingerprint follows the sketch");
        // A sketch that is no longer in the design is let go of and the typed values are back.
        run(&mut h, "selection.delete", json!({"items": [{"type": "feature", "id": sk}]}));
        refresh_design(&h.app, &mut panel);
        assert!(panel.fields.sketch.is_none() && panel.sketches.is_empty());
    }

    /// A block 60 x 40 x 20 with a pocket whose floor is 8 mm down, and the index of that floor.
    fn pocketed(h: &mut crate::scenario::Harness) -> usize {
        h.app.home.open = false;
        let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        run(h, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run(h, "solid.box", json!({"length": 30, "width": 20, "height": 8, "corner": [10, 10, 12], "operation": "cut", "targets": ["Part"]}));
        run(h, "solid.cylinder", json!({"diameter": 6, "height": 30, "base": [25, 20, -5], "operation": "cut", "targets": ["Part"]}));
        facing(h, |at, normal| normal.z > 0.9 && (at.z - 12.0).abs() < 1e-6)
    }

    /// The first flat face of the body "Part" whose point and normal pass.
    fn facing(h: &crate::scenario::Harness, wanted: impl Fn(Vec3, Vec3) -> bool) -> usize {
        let faces = h.app.session.world_state().unwrap().body("Part").unwrap().body.face_count();
        (0..faces).find(|i| crate::dialogs::planar_face(&h.app.session, "Part", *i).is_some_and(|(at, normal)| wanted(at, normal))).unwrap()
    }

    #[test]
    fn the_selected_face_gives_the_outline_and_the_depth_and_the_answer_follows_it() {
        let mut h = crate::scenario::Harness::new();
        let index = pocketed(&mut h);
        let point = Vec3::new(12.0, 12.0, 12.0);
        h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point }];
        open(&mut h.app, Some(2));
        let mut panel = h.app.cam_panel.take().unwrap();
        assert_eq!(panel.fields.face, Some(("Part".to_string(), point)));
        assert!(panel.fields.depth.is_empty() && panel.offered.is_none(), "the face gives the depth, and is not offered again");
        let low = |p: &CamPanel| p.drawn.runs.iter().flat_map(|r| &r.points).map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!((low(&panel) - 12.0).abs() < 1e-6, "the path goes down to the floor: {}", low(&panel));
        // A typed depth wins; the bore takes the hole in the floor.
        panel.fields.depth = "3".into();
        recompute(&mut h.app, &mut panel);
        assert!((low(&panel) - 17.0).abs() < 1e-6, "{}", low(&panel));
        panel.fields.operation = 5;
        panel.fields.diameter = "4".into();
        recompute(&mut h.app, &mut panel);
        let bored = panel.result.clone().unwrap().1.unwrap();
        assert!(bored["gcode"].as_str().unwrap().contains("X26 Y20"), "a turn of radius 1 round (25, 20): {}", bored["gcode"]);
        // Its depth left to the design is the hole's own, through the block.
        panel.fields.depth.clear();
        recompute(&mut h.app, &mut panel);
        assert!(low(&panel).abs() < 1e-6, "{}", low(&panel));
        // Deepening the pocket makes the answer again.
        refresh_design(&h.app, &mut panel);
        let key = panel.fields.design;
        h.app
            .session
            .execute("solid.box", &json!({"length": 5, "width": 5, "height": 2, "corner": [30, 12, 12], "operation": "join", "targets": ["Part"]}))
            .unwrap();
        refresh_design(&h.app, &mut panel);
        assert_ne!(panel.fields.design, key);
        // Only a round face has nothing to give.
        let faces = h.app.session.world_state().unwrap().body("Part").unwrap().body.face_count();
        let round = (0..faces).find(|i| crate::dialogs::planar_face(&h.app.session, "Part", *i).is_none()).unwrap();
        h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index: round, point: Vec3::new(28.0, 20.0, 5.0) }];
        assert_eq!(selected_face(&h.app), None);
    }

    const PARALLEL: usize = 7;

    #[test]
    fn the_passes_follow_the_whole_body_whichever_side_is_up() {
        let mut h = crate::scenario::Harness::new();
        pocketed(&mut h);
        open(&mut h.app, Some(PARALLEL));
        let mut panel = h.app.cam_panel.take().unwrap();
        assert_eq!(panel.fields.body.as_deref(), Some("Part"));
        assert!(panel.fields.depth.is_empty(), "down to the body's lowest point");
        // Each run starts straight down from the safe height, which is no part of the passes.
        let reach = |p: &CamPanel, safe: f64, of: fn(&Vec3) -> f64| {
            let cut = p.drawn.runs.iter().filter(|r| r.cutting).flat_map(|r| &r.points).map(of).filter(|v| *v < safe - 1e-6);
            cut.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
        };
        let (low, high) = reach(&panel, 25.0, |p| p.z);
        // The block's top is at 20 and its pocket's floor at 12; the drill hole in it is too narrow.
        assert!((low - 12.0).abs() < 0.02 && (high - 20.0).abs() < 0.02, "{low} {high}");
        assert_eq!(panel.result.as_ref().unwrap().1.as_ref().unwrap()["scallop_mm"], json!(0.0));
        // A ball leaves ridges.
        panel.fields.corner = "3".into();
        recompute(&mut h.app, &mut panel);
        let ridge = panel.result.as_ref().unwrap().1.as_ref().unwrap()["scallop_mm"].as_f64().unwrap();
        assert!((ridge - (3.0 - (9.0_f64 - 1.44).sqrt())).abs() < 1e-9, "{ridge}");
        // With its right side up the passes go down to a step cut there, and leave what they are told to.
        let step = json!({"length": 10, "width": 40, "height": 8, "corner": [50, 0, 0], "operation": "cut", "targets": ["Part"]});
        h.app.session.execute("solid.box", &step).unwrap();
        panel.fields.up = WAYS.iter().position(|w| w.0 == "X+").unwrap();
        panel.fields.direction = "90".into();
        panel.fields.leave = "0.5".into();
        recompute(&mut h.app, &mut panel);
        let (low, _) = reach(&panel, 65.0, |p| p.x);
        assert!((low - 50.5).abs() < 0.02, "{low}");
        assert_eq!(way_up(panel.result.as_ref().unwrap().1.as_ref().unwrap()).as_deref(), Some("X+"));
        // Another shape is another answer, and a body that is gone is said to be.
        refresh_design(&h.app, &mut panel);
        let key = panel.fields.design;
        h.app.session.execute("solid.box", &json!({"length": 5, "width": 5, "height": 5, "operation": "cut", "targets": ["Part"]})).unwrap();
        refresh_design(&h.app, &mut panel);
        assert_ne!(panel.fields.design, key);
        panel.fields.body = Some("Lid".into());
        recompute(&mut h.app, &mut panel);
        assert!(panel.result.as_ref().unwrap().1.as_ref().unwrap_err().contains("Lid"));
    }

    #[test]
    fn the_selected_body_is_the_one_milled_and_the_job_compares_with_it() {
        let mut h = crate::scenario::Harness::new();
        pocketed(&mut h);
        h.app.session.execute("solid.box", &json!({"length": 20, "width": 10, "height": 6, "corner": [100, 0, 0], "body_name": "Lid"})).unwrap();
        h.app.session.selection = vec![torno_engine::Sel::Body { name: "Lid".into() }];
        open(&mut h.app, Some(PARALLEL));
        h.app.cam_panel.as_mut().unwrap().fields.stock = "20,10,6".into();
        settle(&mut h.app);
        let mut panel = h.app.cam_panel.take().unwrap();
        assert_eq!((panel.fields.body.as_deref(), panel.bodies.len()), (Some("Lid"), 2));
        put_in_job(&mut h.app, &mut panel);
        // The same body on its side is held another way.
        panel.fields.up = WAYS.iter().position(|w| w.0 == "Y-").unwrap();
        put_in_job(&mut h.app, &mut panel);
        assert_eq!(helds(&panel), [0, 1]);
        let (id, call) = job_call(&panel.job.asked(&panel.fields)).unwrap();
        assert_eq!((id, &call["part"]), ("cam.setups", &json!("Lid")));
        // What the design keeps is read back as it was.
        let kept = saved_job(panel.job.stored.as_ref().unwrap()).unwrap().2;
        assert_eq!((kept[1].body.as_deref(), kept[1].up, kept[1].operation_name()), (Some("Lid"), panel.fields.up, "parallel"));
        // Coming back to it from its button changes nothing that was chosen by hand.
        h.app.session.selection.clear();
        h.app.cam_panel = Some(panel);
        open(&mut h.app, None);
        assert_eq!(h.app.cam_panel.as_ref().unwrap().fields.body.as_deref(), Some("Lid"));
    }

    #[test]
    fn a_side_of_the_part_is_milled_with_the_path_drawn_on_it_and_the_window_says_which_way_is_up() {
        let mut h = crate::scenario::Harness::new();
        pocketed(&mut h);
        let index = facing(&h, |_, normal| normal.x > 0.9);
        let point = Vec3::new(60.0, 5.0, 5.0);
        h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point }];
        open(&mut h.app, Some(0));
        let mut panel = h.app.cam_panel.take().unwrap();
        assert_eq!(panel.fields.face, Some(("Part".to_string(), point)));
        // The side is the part's outermost there, so the depth is still the typed one.
        panel.fields.depth = "1".into();
        panel.fields.stock = "40,20,60".into();
        recompute(&mut h.app, &mut panel);
        let cuts: Vec<Vec3> = panel.drawn.runs.iter().filter(|r| r.cutting).flat_map(|r| r.points.clone()).collect();
        let low = cuts.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        assert!((low - 59.0).abs() < 1e-6, "1 mm into the side at x 60: {low}");
        let mid = |f: fn(&Vec3) -> f64| {
            let (a, b) = cuts.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            (a + b) / 2.0
        };
        assert!((mid(|p| p.y) - 20.0).abs() < 0.5 && (mid(|p| p.z) - 10.0).abs() < 0.5, "over the 40 x 20 side");
        // The typed stock lies round the part, not beside it.
        let answer = panel.result.clone().unwrap().1.unwrap();
        assert!((answer["simulation"]["removed_mm3"].as_f64().unwrap() - 800.0).abs() < 1.0, "{}", answer["simulation"]);
        assert_eq!(way_up(&answer).as_deref(), Some("X+"));
        let sheet = h.app.session.execute("cam.setup_sheet", &panel.fields.sheet(&answer).unwrap()).unwrap();
        assert!(sheet["text"].as_str().unwrap().contains("Part turned: Z+ is its X+"), "{sheet}");
        // As it was modelled there is nothing to say.
        panel.fields.face = None;
        panel.fields.depth = "1".into();
        recompute(&mut h.app, &mut panel);
        assert_eq!(way_up(&panel.result.clone().unwrap().1.unwrap()), None);
    }

    #[test]
    fn a_sketch_can_be_milled_from_behind() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        let sk = run(&mut h, "sketch.create", json!({"plane": "XZ", "name": "Front"}))["sketch"].as_u64().unwrap();
        run(&mut h, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 20], [0, 20]], "closed": true}));
        run(&mut h, "sketch.finish", json!({}));
        let mut panel = CamPanel::default();
        panel.fields.sketch = Some(sk);
        let reach = |h: &mut crate::scenario::Harness, panel: &mut CamPanel| {
            refresh_design(&h.app, panel);
            recompute(&mut h.app, panel);
            let cuts = panel.drawn.runs.iter().filter(|r| r.cutting).flat_map(|r| &r.points);
            cuts.map(|p| p.y).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| (a.min(y), b.max(y)))
        };
        // 4 mm deep from each side; a cut starts above the sketch, so the other end is no depth.
        let (low, _) = reach(&mut h, &mut panel);
        assert!((low + 4.0).abs() < 1e-9, "the XZ plane faces +Y: {low}");
        panel.fields.from_behind = true;
        let (_, high) = reach(&mut h, &mut panel);
        assert!((high - 4.0).abs() < 1e-9, "{high}");
        assert_eq!(restored_fields(&stored_fields(&panel.fields)).map(|f| f.from_behind), Some(true));
        // It says nothing of a typed shape.
        panel.fields.sketch = None;
        assert!(panel.fields.params().unwrap().get("from_behind").is_none());
    }

    #[test]
    fn the_path_is_placed_on_the_sketch_and_follows_the_fields() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel::default();
        recompute(&mut h.app, &mut panel);
        let low = |p: &CamPanel| p.drawn.runs.iter().flat_map(|r| &r.points).map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(panel.drawn.runs.iter().any(|r| r.cutting) && panel.drawn.runs.iter().any(|r| !r.cutting), "cuts and travel");
        assert_eq!(low(&panel), -4.0, "typed values: the stock's top is the part's z 0");
        // A sketch on a plane 12 mm up: the path is drawn from there.
        let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        let sk = run(&mut h, "sketch.create", json!({"plane": "XY", "offset": "12 mm", "name": "Top"}))["sketch"].as_u64().unwrap();
        run(&mut h, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 20], [0, 20]], "closed": true}));
        run(&mut h, "sketch.finish", json!({}));
        panel.fields.sketch = Some(sk);
        refresh_design(&h.app, &mut panel);
        recompute(&mut h.app, &mut panel);
        assert!((low(&panel) - 8.0).abs() < 1e-9, "{}", low(&panel));
        // Fields that make no toolpath leave nothing drawn.
        panel.fields.diameter = "x".into();
        recompute(&mut h.app, &mut panel);
        assert!(panel.drawn.runs.is_empty());
    }

    #[test]
    fn the_tool_plays_along_the_path_until_something_changes() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        open(&mut h.app, None);
        h.frames(3);
        let play = |h: &crate::scenario::Harness| h.app.cam_panel.as_ref().unwrap().play;
        assert_eq!(play(&h), Play::default(), "the whole path at first");
        let panel = h.app.cam_panel.as_mut().unwrap();
        let total = cam_play::total(&panel.drawn.runs);
        let said = panel.result.as_ref().unwrap().1.as_ref().unwrap()["estimated_seconds"].as_f64().unwrap();
        assert!((total - said).abs() < 1e-6, "the time line is as long as the program: {total} against {said}");
        assert!(panel.drawn.tool.is_some());
        panel.play = Play { at: Some(0.0), running: true };
        h.frames(3);
        let at = play(&h).at.unwrap();
        assert!(play(&h).running && at > 0.0 && at < total, "{at} of {total}");
        // The whole job is another program: nothing of this path plays there.
        let panel = h.app.cam_panel.as_mut().unwrap();
        panel.job.put(&mut panel.fields);
        panel.page = JOB_TAB;
        h.frames(2);
        assert_eq!(play(&h), Play::default());
        // Another path starts whole again.
        let panel = h.app.cam_panel.as_mut().unwrap();
        (panel.page, panel.play) = (0, Play { at: Some(1.0), running: false });
        h.frames(2);
        assert_eq!(play(&h).at, Some(1.0));
        h.app.cam_panel.as_mut().unwrap().fields.depth = "3".into();
        settle(&mut h.app);
        assert_eq!(play(&h), Play::default());
    }

    #[test]
    fn a_ramp_angle_reaches_the_pocket_and_a_bad_one_says_so() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel::default();
        recompute(&mut h.app, &mut panel);
        let plunge = panel.result.clone().unwrap().1.unwrap()["gcode"].clone();
        panel.fields.ramp = "3".into();
        assert_eq!(panel.fields.params().unwrap()["ramp"], json!(3.0));
        recompute(&mut h.app, &mut panel);
        assert_ne!(panel.result.clone().unwrap().1.unwrap()["gcode"], plunge, "the ramp changes the program");
        panel.fields.ramp = "abc".into();
        assert!(panel.fields.params().is_err());
        panel.fields.ramp = "80".into();
        recompute(&mut h.app, &mut panel);
        assert!(panel.result.clone().unwrap().1.unwrap_err().contains("ramp angle"));
        // A drill has no ramp: the field is not sent.
        panel.fields.operation = OPERATIONS.iter().position(|o| *o == "drill").unwrap();
        assert!(panel.fields.params().unwrap().get("ramp").is_none());
    }

    /// A block 60 x 40 x 20 with a step 25 long and 8 deep across one end, and a boss on the step.
    fn stepped(h: &mut crate::scenario::Harness) -> Vec3 {
        h.app.home.open = false;
        let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        run(h, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run(h, "solid.box", json!({"length": 25, "width": 40, "height": 8, "corner": [0, 0, 12], "operation": "cut", "targets": ["Part"]}));
        run(h, "solid.cylinder", json!({"diameter": 8, "height": 8, "base": [11, 20, 12], "operation": "join", "targets": ["Part"]}));
        let point = Vec3::new(3.0, 3.0, 12.0);
        let index = facing(h, |at, normal| normal.z > 0.9 && (at.z - 12.0).abs() < 1e-6);
        h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point }];
        point
    }

    #[test]
    fn a_step_taken_from_the_design_is_milled_past_its_open_sides_until_told_not_to() {
        let mut h = crate::scenario::Harness::new();
        stepped(&mut h);
        open(&mut h.app, Some(2));
        let mut panel = h.app.cam_panel.take().unwrap();
        assert!(panel.fields.face.is_some() && panel.fields.open);
        recompute(&mut h.app, &mut panel);
        let least = |p: &CamPanel| p.drawn.runs.iter().filter(|r| r.cutting).flat_map(|r| &r.points).map(|p| p.x).fold(f64::INFINITY, f64::min);
        assert!(least(&panel) < -2.8, "past the side at x 0: {}", least(&panel));
        panel.fields.open = false;
        recompute(&mut h.app, &mut panel);
        assert!((least(&panel) - 3.0).abs() < 0.01, "{}", least(&panel));
        // Typed values are a pocket in the block, and another operation has no open sides.
        assert!(!Fields::default().open && !Fields::blank().open);
        panel.fields.open = true;
        panel.fields.operation = 1;
        assert!(panel.fields.params().unwrap().get("open").is_none());
    }

    #[test]
    fn the_setup_sheet_follows_the_answer_and_waits_for_one() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel { fields: Fields { stock: "80,60,12".into(), ..Fields::default() }, ..CamPanel::default() };
        assert!(sheet_text(&mut h.app, &panel).is_err(), "no toolpath yet");
        recompute(&mut h.app, &mut panel);
        let text = sheet_text(&mut h.app, &panel).unwrap();
        assert!(text.contains("80 x 60 x 12") && text.contains("G54") && text.contains("6 mm"), "{text}");
    }

    /// A pocket with a 6 mm mill, then a hole with a 4 mm drill, both in the job.
    fn two_in_a_job(h: &mut crate::scenario::Harness) {
        open(&mut h.app, Some(2));
        let mut panel = h.app.cam_panel.take().unwrap();
        panel.fields.stock = "80,60,12".into();
        put_in_job(&mut h.app, &mut panel);
        panel.fields.operation = OPERATIONS.iter().position(|o| *o == "drill").unwrap();
        (panel.fields.diameter, panel.fields.holes, panel.fields.depth) = ("4".into(), "10,10".into(), "8".into());
        put_in_job(&mut h.app, &mut panel);
        panel.page = JOB_TAB;
        h.app.cam_panel = Some(panel);
        open(&mut h.app, None);
    }

    fn job_answer(h: &crate::scenario::Harness) -> Value {
        h.app.cam_panel.as_ref().unwrap().shown().unwrap().unwrap().clone()
    }

    #[test]
    fn operations_added_to_the_job_become_one_program_with_a_tool_change() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let v = job_answer(&h);
        assert_eq!((v["tool_changes"].as_u64(), v["operations"].as_array().map(Vec::len)), (Some(1), Some(2)), "{v}");
        let code = v["gcode"].as_str().unwrap();
        assert!(code.contains("T1 M6") && code.contains("T2 M6") && code.contains("G43 H2"), "{code}");
        assert!(v["simulation"]["removed_mm3"].as_f64().unwrap() > 0.0, "{v}");
        let panel = h.app.cam_panel.take().unwrap();
        let sheet = sheet_text(&mut h.app, &panel);
        assert!(sheet.unwrap().contains("Tool T2, 4 mm"));
    }

    #[test]
    fn the_job_shares_one_setup_and_its_operations_can_be_moved_changed_and_removed() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let mut panel = h.app.cam_panel.take().unwrap();
        // The offset chosen now is the whole job's, whatever it was when each one was added.
        panel.fields.wcs = 2;
        recompute_job(&mut h.app, &mut panel);
        let code = panel.shown().unwrap().unwrap()["gcode"].as_str().unwrap().to_string();
        assert!(code.contains("\nG56\n") && !code.contains("G54"), "{code}");
        // Open the drill, move it first and change its depth in place.
        panel.job.apply(JobEdit::Open(1), &mut panel.fields);
        assert_eq!((panel.fields.operation_name(), panel.fields.wcs, panel.job.editing), ("drill", 2, Some(1)));
        panel.job.apply(JobEdit::Swap(0), &mut panel.fields);
        assert_eq!(panel.job.editing, Some(0));
        panel.fields.depth = "9".into();
        panel.job.put(&mut panel.fields);
        assert_eq!((panel.job.operations.len(), panel.job.editing), (2, None));
        let kinds: Vec<(&str, &str)> = panel.job.operations.iter().map(|o| (o.operation_name(), o.depth.as_str())).collect();
        assert_eq!(kinds, [("drill", "9"), ("pocket", "4")]);
        // What is wrong with one of them says which.
        panel.job.operations[1].feed = "fast".into();
        recompute_job(&mut h.app, &mut panel);
        assert!(panel.shown().unwrap().unwrap_err().starts_with("2. "));
        panel.job.apply(JobEdit::Remove(1), &mut panel.fields);
        panel.job.apply(JobEdit::Remove(7), &mut panel.fields);
        panel.job.apply(JobEdit::Swap(0), &mut panel.fields);
        recompute_job(&mut h.app, &mut panel);
        assert_eq!(panel.shown().unwrap().unwrap()["tool_changes"], json!(0));
        // With none left the tab shows the operation's own numbers again.
        panel.job.apply(JobEdit::Remove(0), &mut panel.fields);
        assert!(!panel.shows_job() && panel.shown().is_some());
    }

    #[test]
    fn the_job_is_saved_in_the_designs_file_and_undone_with_it() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let count = |h: &crate::scenario::Harness| h.app.cam_panel.as_ref().unwrap().job.operations.len();
        let path = std::env::temp_dir().join(format!("torno-cam-job-{}.sc", std::process::id()));
        h.app.session.execute("file.save", &json!({"path": path})).unwrap();
        let mut again = crate::scenario::Harness::new();
        again.app.home.open = false;
        again.app.session.execute("doc.open", &json!({"path": path})).unwrap();
        let _ = std::fs::remove_file(&path);
        open(&mut again.app, None);
        assert_eq!(count(&again), 2, "the job came back with the file");
        let kinds: Vec<&str> = again.app.cam_panel.as_ref().unwrap().job.operations.iter().map(Fields::operation_name).collect();
        assert_eq!(kinds, ["pocket", "drill"]);
        again.app.cam_panel.as_mut().unwrap().page = JOB_TAB;
        open(&mut again.app, None);
        assert_eq!(job_answer(&again), job_answer(&h));
        // A setup changed in the form is saved with the job.
        let mut panel = again.app.cam_panel.take().unwrap();
        assert_eq!(panel.fields.stock, "80,60,12");
        panel.fields.wcs = 2;
        keep_setup(&mut again.app, &mut panel);
        again.app.cam_panel = None;
        open(&mut again.app, None);
        assert_eq!(again.app.cam_panel.as_ref().unwrap().fields.wcs, 2);
        // A long job still fits where it is saved.
        let mut panel = again.app.cam_panel.take().unwrap();
        for _ in 0..60 {
            put_in_job(&mut again.app, &mut panel);
        }
        assert_eq!(panel.job.operations.len(), 62, "{:?}", again.app.status);
        // Each change to the job is one step of the design's history.
        h.app.session.execute("edit.undo", &json!({})).unwrap();
        open(&mut h.app, None);
        assert_eq!(count(&h), 1);
    }

    /// Puts an operation read from the face of "Part" at `point` in the job, as its button does.
    fn add_from(h: &mut crate::scenario::Harness, facing_it: impl Fn(Vec3, Vec3) -> bool, point: Vec3) {
        let index = facing(h, facing_it);
        h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point }];
        h.app.cam_panel.as_mut().unwrap().fields.depth = "2".into();
        open(&mut h.app, Some(2));
        let mut panel = h.app.cam_panel.take().unwrap();
        put_in_job(&mut h.app, &mut panel);
        h.app.cam_panel = Some(panel);
    }

    /// The top's pocket, the right side, the top again: two setups, the first with two operations.
    fn two_setups(h: &mut crate::scenario::Harness) {
        pocketed(h);
        open(&mut h.app, Some(2));
        h.app.cam_panel.as_mut().unwrap().fields.stock = "40,20,60".into();
        add_from(h, |_, n| n.x > 0.9, Vec3::new(60., 5., 5.));
        let top = |at: Vec3, n: Vec3| n.z > 0.9 && at.z > 19.9;
        add_from(h, top, Vec3::new(2., 2., 20.));
        add_from(h, |_, n| n.x > 0.9, Vec3::new(60., 5., 5.));
        let panel = h.app.cam_panel.as_mut().unwrap();
        panel.page = JOB_TAB;
        open(&mut h.app, None);
    }

    fn helds(panel: &CamPanel) -> Vec<usize> {
        panel.job.operations.iter().map(|op| op.held).collect()
    }

    #[test]
    fn a_face_on_another_side_goes_in_a_setup_of_its_own_with_its_own_program() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_setups(&mut h);
        let panel = h.app.cam_panel.as_mut().unwrap();
        // The third one is on the first one's side, and went back to it.
        assert_eq!((helds(panel), panel.fields.held), (vec![0, 0, 1], 0));
        assert_eq!(panel.shown().unwrap().unwrap()["operations"].as_array().map(Vec::len), Some(2));
        let first = panel.shown().unwrap().unwrap()["frame"]["z"].clone();
        // Each has its own work offset and reach.
        panel.job.turn_to(&mut panel.fields, 1);
        assert_eq!((panel.fields.wcs, panel.fields.stock.as_str()), (0, "40,20,60"));
        panel.fields.wcs = 1;
        settle(&mut h.app);
        let mut panel = h.app.cam_panel.take().unwrap();
        let second = panel.shown().unwrap().unwrap().clone();
        assert_eq!((first, second["frame"]["z"].clone()), (json!([1.0, 0.0, 0.0]), json!([0.0, 0.0, 1.0])));
        assert!(second["gcode"].as_str().unwrap().contains("\nG55\n"), "{}", second["gcode"]);
        assert!(second["simulation"]["material"]["top"].is_number(), "{}", second["simulation"]);
        assert_eq!(panel.job.lines.len(), 2);
        let sheet = sheet_text(&mut h.app, &panel).unwrap();
        assert!(sheet.contains("setup 1 of 2") && sheet.contains("setup 2 of 2") && sheet.contains("G55"), "{sheet}");
        panel.job.turn_to(&mut panel.fields, 0);
        assert_eq!(panel.fields.wcs, 0);
        assert!(panel.shown().unwrap().unwrap()["gcode"].as_str().unwrap().contains("\nG54\n"));

        // They are kept in the design, and come back with it.
        keep_setup(&mut h.app, &mut panel);
        let mut again = CamPanel::default();
        follow_design(&mut h.app, &mut again);
        assert_eq!((helds(&again), again.fields.held, again.fields.wcs), (vec![0, 0, 1], 0, 0));
        assert_eq!(again.job.asked(&again.fields), panel.job.asked(&panel.fields));
        again.job.turn_to(&mut again.fields, 1);
        assert_eq!(again.fields.wcs, 1);
    }

    #[test]
    fn what_the_job_leaves_is_compared_with_the_part_it_cuts() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_setups(&mut h);
        let mut panel = h.app.cam_panel.take().unwrap();
        // The top of the box is one of its faces, so a pocket over it cuts into the part.
        let f = panel.finished().clone();
        assert!(f["gouged_mm3"].as_f64().unwrap() > 0.0 && f["gouged_setup"].is_u64(), "{f}");
        assert!(panel.marks().iter().all(Option::is_some), "{f}");
        panel.page = 0;
        assert_eq!(panel.marks(), [None; 2], "the marks are the job's, not the operation's");
        panel.page = JOB_TAB;
        let rows = |panel: &CamPanel| {
            let ctx = egui::Context::default();
            crate::fonts::setup_bundled_fonts(&ctx);
            let mut seen = String::new();
            let mut out = ctx.run_ui(Default::default(), |ui| answer(ui, panel, &mut Asked::default()));
            out.textures_delta.clear();
            for shape in &out.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    seen += &format!("{}\n", t.galley.text());
                }
            }
            seen
        };
        let seen = rows(&panel);
        assert!(seen.contains("Cut into the part") && seen.contains("(Setup "), "{seen}");
        // One operation's own page says nothing of the whole job.
        panel.page = 0;
        assert!(!rows(&panel).contains("Cut into the part"));
        // Without a stock there is nothing to compare, and with faces of two bodies no one part.
        let operations = panel.job.asked(&panel.fields);
        assert_eq!(job_call(&operations).unwrap().1["part"], json!("Part"));
        let bare: Vec<Fields> = operations.iter().map(|op| Fields { stock: String::new(), ..op.clone() }).collect();
        assert!(job_call(&bare).unwrap().1.get("part").is_none());
        let mut two = operations;
        two[0].face.as_mut().unwrap().0 = "Lid".into();
        assert!(job_call(&two).unwrap().1.get("part").is_none());
    }

    #[test]
    fn a_job_of_one_setup_is_saved_as_before() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let kept = h.app.session.execute("document.metadata", &json!({})).unwrap()["metadata"][JOB_KEY].clone();
        // An older Torno reads this; one it could not read would have a key it does not know.
        assert!(kept.get("setups").is_none() && kept["operations"].as_array().unwrap().iter().all(|op| op.get("held").is_none()), "{kept}");
    }

    #[test]
    fn setups_are_added_changed_and_closed_up() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let mut panel = h.app.cam_panel.take().unwrap();
        panel.fields.wcs = 3;
        // The choice after the last one is a new setup; until it has an operation the numbers on show
        // are the operation's own.
        panel.job.turn_to(&mut panel.fields, 1);
        assert_eq!((panel.fields.held, panel.fields.wcs, panel.shows_job()), (1, 0, false));
        panel.fields.wcs = 4;
        put_in_job(&mut h.app, &mut panel);
        panel.job.turn_to(&mut panel.fields, 9);
        assert_eq!(panel.fields.held, 2, "no further than a new one");
        panel.fields.wcs = 5;
        put_in_job(&mut h.app, &mut panel);
        let offsets = |panel: &CamPanel| panel.job.asked(&panel.fields).iter().map(|op| (op.held, op.wcs)).collect::<Vec<_>>();
        assert_eq!(offsets(&panel), [(0, 3), (0, 3), (1, 4), (2, 5)]);
        // An operation moves within its setup only.
        panel.job.apply(JobEdit::Swap(1), &mut panel.fields);
        assert_eq!(panel.job.operations.iter().map(Fields::operation_name).collect::<Vec<_>>(), ["pocket", "drill", "drill", "drill"]);
        // Opened and put in another setup it is cut last there, and the one it left is closed up.
        panel.job.apply(JobEdit::Open(2), &mut panel.fields);
        assert_eq!((panel.fields.held, panel.fields.wcs), (1, 4));
        panel.job.turn_to(&mut panel.fields, 0);
        panel.fields.depth = "7".into();
        panel.job.put(&mut panel.fields);
        assert_eq!(offsets(&panel), [(0, 3), (0, 3), (0, 3), (1, 5)]);
        assert_eq!((panel.job.operations[2].depth.as_str(), panel.fields.held, panel.fields.wcs), ("7", 0, 3));
        // Removing the last operation of the setup on show turns to the one that is left.
        panel.job.turn_to(&mut panel.fields, 1);
        panel.job.apply(JobEdit::Remove(3), &mut panel.fields);
        assert_eq!((offsets(&panel), panel.fields.held, panel.fields.wcs), (vec![(0, 3); 3], 0, 3));
        // Emptying a setup before the one on show does not take its offset away.
        panel.job.turn_to(&mut panel.fields, 1);
        panel.fields.wcs = 2;
        panel.job.put(&mut panel.fields);
        for _ in 0..3 {
            panel.job.apply(JobEdit::Remove(0), &mut panel.fields);
        }
        assert_eq!((offsets(&panel), panel.fields.held, panel.fields.wcs), (vec![(0, 2)], 0, 2));
        // What is wrong says in which setup.
        panel.job.turn_to(&mut panel.fields, 1);
        panel.job.put(&mut panel.fields);
        panel.job.operations[1].feed = "fast".into();
        recompute_job(&mut h.app, &mut panel);
        let e = panel.shown().unwrap().unwrap_err();
        assert!(e.starts_with("Setup 2: 1. "), "{e}");
    }

    #[test]
    fn a_saved_job_the_window_cannot_read_is_left_as_it_is() {
        for saved in [
            json!({"version": 2, "operations": []}),
            json!({"version": 1, "operations": [{"operation": "turning"}]}),
            json!({"version": 1, "operations": [{"operation": "pocket", "wcs": 99}]}),
            json!({"version": 1, "setup": {}, "operations": [{"operation": "pocket", "held": 1}]}),
            json!({"version": 1, "setup": {}, "setups": [{}], "operations": [{"operation": "pocket"}]}),
            json!({"version": 1, "setup": {}, "setups": [{"reach": 1}], "operations": [{"operation": "pocket"}, {"operation": "pocket", "held": 1}]}),
        ] {
            let mut h = crate::scenario::Harness::new();
            h.app.home.open = false;
            h.app.session.execute("document.metadata.set", &json!({"key": "dev.danielmiguelt.torno.cam", "value": saved})).unwrap();
            open(&mut h.app, Some(2));
            let mut panel = h.app.cam_panel.take().unwrap();
            assert!(panel.job.unreadable && panel.job.operations.is_empty(), "{saved}");
            put_in_job(&mut h.app, &mut panel);
            assert!(panel.job.operations.is_empty(), "{saved}");
            let kept = h.app.session.execute("document.metadata", &json!({})).unwrap();
            assert_eq!(kept["metadata"]["dev.danielmiguelt.torno.cam"], saved);
        }
    }

    #[test]
    fn a_job_is_not_written_into_another_design() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let mut panel = h.app.cam_panel.take().unwrap();
        // Another design comes up before the window has followed it.
        h.app.session = torno_engine::Session::default();
        panel.fields.wcs = 2;
        keep_setup(&mut h.app, &mut panel);
        put_in_job(&mut h.app, &mut panel);
        let other = h.app.session.execute("document.metadata", &json!({})).unwrap();
        let saved = &other["metadata"]["dev.danielmiguelt.torno.cam"];
        // The new design takes the operation on show, and nothing of the other design's job.
        assert_eq!(saved["operations"].as_array().map(Vec::len), Some(1), "{saved}");
    }

    #[test]
    fn a_job_outlives_the_window_and_stays_with_its_design() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        two_in_a_job(&mut h);
        let count = |h: &crate::scenario::Harness| h.app.cam_panel.as_ref().unwrap().job.operations.len();
        h.app.cam_panel = None;
        open(&mut h.app, None);
        assert_eq!(count(&h), 2, "closing the window keeps the job");
        // Another design has a job of its own; the first one's waits for it.
        let first = std::mem::replace(&mut h.app.session, torno_engine::Session::default());
        open(&mut h.app, None);
        assert_eq!(count(&h), 0);
        h.app.session = first;
        open(&mut h.app, None);
        assert_eq!(count(&h), 2);
    }

    /// The window's page tabs and the choice between one operation and the job are both segmented
    /// controls; with the same id egui paints a warning over them and they share clicks.
    #[test]
    fn the_job_pages_give_no_widget_the_same_id_twice() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.ctx.options_mut(|options| options.warn_on_id_clash = true);
        two_in_a_job(&mut h);
        for page in [JOB_TAB, CODE_TAB] {
            h.app.cam_panel.as_mut().unwrap().page = page;
            h.frames(4);
            let warnings: Vec<String> = h
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text().contains("use of widget ID") => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
            assert!(warnings.is_empty(), "page {page}: {warnings:?}");
        }
    }

    #[test]
    fn the_tool_number_reaches_the_program_and_a_bad_one_says_so() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel::default();
        panel.fields.number = "7".into();
        recompute(&mut h.app, &mut panel);
        assert!(panel.result.clone().unwrap().1.unwrap()["gcode"].as_str().unwrap().contains("T7 M6"));
        panel.fields.number = "x".into();
        assert!(panel.fields.params().unwrap_err().contains("Tool number"));
    }

    #[test]
    fn a_stock_adds_the_simulated_removal_and_none_leaves_it_out() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel { fields: Fields { stock: "80,60,12".into(), ..Fields::default() }, ..CamPanel::default() };
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer: {:?}", panel.result) };
        assert!(v["simulation"]["removed_mm3"].as_f64().unwrap_or(0.0) > 0.0, "{v}");
        assert_eq!(v["simulation"]["rapid_in_material"], 0, "{v}");
        panel.fields.stock = String::new();
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer") };
        assert!(v["simulation"].is_null(), "no stock, no simulation: {v}");
    }

    #[test]
    fn the_canned_cycle_choice_reaches_the_gcode() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel { fields: Fields { operation: 6, ..Fields::default() }, ..CamPanel::default() };
        assert_eq!(panel.fields.operation_name(), "drill");
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer") };
        assert!(!v["gcode"].as_str().unwrap_or_default().contains("G8"));
        panel.fields.canned = true;
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer") };
        assert!(v["gcode"].as_str().unwrap_or_default().contains("G83"), "the default depth pecks, so G83: {v}");
    }

    #[test]
    fn a_tap_or_a_bore_cycle_reaches_the_gcode_and_a_bad_pitch_says_so() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel =
            CamPanel { fields: Fields { operation: 6, cycle: 1, spindle_rpm: "400".to_string(), ..Fields::default() }, ..CamPanel::default() };
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer: {:?}", panel.result) };
        let g = v["gcode"].as_str().unwrap_or_default();
        assert!(g.contains("G84") && g.contains("F400"), "pitch 1 at 400 rev/min: {g}");
        panel.fields.pitch = "9".to_string();
        recompute(&mut h.app, &mut panel);
        assert!(matches!(&panel.result, Some((_, Err(e))) if e.contains("pitch")), "{:?}", panel.result);
        panel.fields.pitch = "abc".to_string();
        recompute(&mut h.app, &mut panel);
        assert!(matches!(&panel.result, Some((_, Err(_)))), "a pitch that is not a number is an error, not a guess");
        panel.fields.cycle = 2;
        recompute(&mut h.app, &mut panel);
        let Some((_, Ok(v))) = &panel.result else { panic!("no answer: {:?}", panel.result) };
        assert!(v["gcode"].as_str().unwrap_or_default().contains("G85"), "{v}");
        panel.fields.dialect = 1;
        panel.fields.cycle = 1;
        panel.fields.pitch = "1".to_string();
        recompute(&mut h.app, &mut panel);
        assert!(matches!(&panel.result, Some((_, Err(e))) if e.contains("GRBL")), "GRBL cannot tap: {:?}", panel.result);
    }

    #[test]
    fn a_tool_is_saved_picked_back_into_the_fields_and_deleted() {
        let dir = std::env::temp_dir().join(format!("torno-cam-panel-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        torno_engine::cmd::cam_tools::use_tools_file(Some(dir.join("cam-tools.json")));
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let mut panel = CamPanel::default();
        refresh_library(&mut h.app, &mut panel);
        assert!(panel.library.is_empty() && panel.library_error.is_none(), "no file yet is an empty library");

        panel.fields.diameter = "3.5".into();
        panel.fields.feed = "450".into();
        panel.fields.flutes = "3".into();
        panel.fields.corner = "1.75".into();
        save_tool(&mut h.app, &mut panel);
        assert!(panel.library_error.is_some(), "a tool needs a name");
        panel.tool_name = "3.5 mm carbide".into();
        save_tool(&mut h.app, &mut panel);
        assert_eq!(panel.library_error, None);
        assert_eq!(panel.library.len(), 1);
        assert_eq!(panel.library_pick, 1, "the saved tool is the chosen one");

        panel.fields.diameter = "6".into();
        panel.fields.feed = "800".into();
        panel.fields.flutes = "2".into();
        panel.fields.corner.clear();
        pick_tool(&mut panel);
        assert_eq!(panel.fields.corner, "1.75", "a ball comes back as a ball");
        assert_eq!((panel.fields.diameter.as_str(), panel.fields.feed.as_str(), panel.fields.flutes.as_str()), ("3.5", "450", "3"));
        assert_eq!(panel.fields.params().unwrap()["tool"]["diameter"], json!(3.5), "the picked tool is what the toolpath uses");

        delete_tool(&mut h.app, &mut panel);
        assert!(panel.library.is_empty() && panel.library_pick == 0);
        torno_engine::cmd::cam_tools::use_tools_file(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_ribbon_button_opens_the_window_on_its_operation_and_closing_changes_nothing() {
        use serde_json::json;
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let undo = h.app.session.undo.len();
        h.step(&json!({"start": "cam.slot"})).unwrap();
        h.frames(3);
        let panel = h.app.cam_panel.as_ref().expect("opened");
        assert_eq!(panel.fields.operation, 3, "the slot button opens on the slot");
        assert!(matches!(panel.result, Some((_, Ok(_)))), "the first answer is already there");
        // Another button of the workspace changes the operation of the window that is open.
        h.step(&json!({"start": "cam.chamfer"})).unwrap();
        h.frames(2);
        assert_eq!(h.app.cam_panel.as_ref().map(|p| p.fields.operation), Some(4));
        h.step(&json!({"click": {"handle": "dialog:cancel"}})).unwrap();
        h.frames(2);
        assert!(h.app.cam_panel.is_none());
        assert_eq!(h.app.session.undo.len(), undo);
    }

    /// Screenshots of the Manufacture workspace for a review, written where `TORNO_CAM_EVIDENCE`
    /// points; without it the test does nothing.
    #[test]
    fn evidence_screenshots_of_the_manufacture_workspace() {
        let Ok(dir) = std::env::var("TORNO_CAM_EVIDENCE") else { return };
        let previous = torno_theme::is_dark();
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            for (name, button) in [
                ("ribbon", None),
                ("slot", Some("cam.slot")),
                ("chamfer", Some("cam.chamfer")),
                ("bore", Some("cam.bore")),
                ("simulation", Some("cam.pocket")),
                ("library", Some("cam.pocket")),
                ("sketch", Some("cam.pocket")),
                ("face", Some("cam.pocket")),
                ("side", Some("cam.pocket")),
                ("step", Some("cam.pocket")),
                ("parallel", Some("cam.parallel")),
                ("parallel-tool", Some("cam.parallel")),
                ("rough", Some("cam.rough")),
                ("rough-spanish", Some("cam.rough")),
                ("waterline", Some("cam.waterline")),
                ("playback", Some("cam.pocket")),
                ("waterline-playback-spanish", Some("cam.waterline")),
                ("waterline-spanish", Some("cam.waterline")),
                ("ramp", Some("cam.pocket")),
                ("tap", Some("cam.drill")),
                ("preview", Some("cam.pocket")),
                ("code", Some("cam.pocket")),
                ("spanish", Some("cam.pocket")),
                ("job", Some("cam.pocket")),
                ("job-code", Some("cam.pocket")),
                ("computing", Some("cam.pocket")),
                ("setups", Some("cam.pocket")),
                ("setups-code", Some("cam.pocket")),
                ("setups-spanish", Some("cam.pocket")),
            ] {
                // One picture at a time while its part of the window is worked on.
                if std::env::var("TORNO_CAM_EVIDENCE_ONLY").is_ok_and(|only| !name.contains(&only)) {
                    continue;
                }
                let mut h = crate::scenario::Harness::new();
                h.app.home.open = false;
                h.app.ui.dark = dark;
                h.app.preferences.theme = if dark { "dark" } else { "light" }.into();
                crate::workspace::enter(&mut h.app, "manufacture").unwrap();
                if let Some(id) = button {
                    h.step(&json!({"start": id})).unwrap();
                }
                if name.ends_with("spanish") {
                    // Longer words than the English ones: the tabs must still fit.
                    h.app.preferences.language = "es".into();
                }
                if name == "simulation" {
                    // A stock makes the window show what the program would take off.
                    h.app.cam_panel.as_mut().unwrap().fields.stock = "80,60,12".into();
                    settle(&mut h.app);
                }
                if name == "computing" {
                    // Values that take many seconds, just typed over the ones on show.
                    long_job(&mut h.app.cam_panel.as_mut().unwrap().fields);
                }
                if name == "library" {
                    // Two saved tools, the first chosen: the Tool group as a shop would see it.
                    let file = std::env::temp_dir().join(format!("torno-cam-evidence-{}.json", std::process::id()));
                    let _ = std::fs::remove_file(&file);
                    torno_engine::cmd::cam_tools::use_tools_file(Some(file));
                    for (name, d, feed, flutes) in [("6 mm carbide, 2 flutes", 6.0, 800.0, 2), ("3 mm carbide, 3 flutes", 3.0, 450.0, 3)] {
                        let call =
                            json!({"name": name, "diameter": d, "feed": feed, "plunge_feed": feed / 3.0, "spindle_rpm": 8000, "flutes": flutes});
                        h.app.session.execute("cam.tool_save", &call).unwrap();
                    }
                    let mut panel = h.app.cam_panel.take().unwrap();
                    refresh_library(&mut h.app, &mut panel);
                    panel.library_pick = 1;
                    pick_tool(&mut panel);
                    panel.page = 1;
                    h.app.cam_panel = Some(panel);
                }
                if name.starts_with("job") {
                    two_in_a_job(&mut h);
                    let mut panel = h.app.cam_panel.take().unwrap();
                    panel.fields = Fields { operation: 4, diameter: "10".into(), stock: panel.fields.stock.clone(), ..Fields::default() };
                    panel.job.put(&mut panel.fields);
                    panel.page = if name == "job" { JOB_TAB } else { CODE_TAB };
                    h.app.cam_panel = Some(panel);
                    open(&mut h.app, None);
                }
                if name.starts_with("setups") {
                    two_setups(&mut h);
                    let panel = h.app.cam_panel.as_mut().unwrap();
                    panel.job.turn_to(&mut panel.fields, 1);
                    panel.page = if name == "setups-code" { CODE_TAB } else { JOB_TAB };
                    settle(&mut h.app);
                    // The whole part in view, with the marks on it, not the face picked last.
                    h.app.session.selection.clear();
                }
                if name == "tap" {
                    let f = &mut h.app.cam_panel.as_mut().unwrap().fields;
                    (f.cycle, f.spindle_rpm, f.depth, f.stock) = (1, "400".into(), "8".into(), "80,60,12".into());
                    open(&mut h.app, None);
                }
                if name == "ramp" {
                    h.app.cam_panel.as_mut().unwrap().fields.ramp = "3".into();
                    open(&mut h.app, None);
                }
                if matches!(name, "sketch" | "preview" | "code" | "playback") {
                    // A bracket plate with a round hole, drawn in the design and picked as the outline.
                    let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap();
                    let sk = run(&mut h, "sketch.create", json!({"plane": "XY", "name": "Bracket plate"}))["sketch"].as_u64().unwrap();
                    run(&mut h, "sketch.line", json!({"points": [[5, 5], [75, 5], [75, 55], [5, 55]], "closed": true}));
                    run(&mut h, "sketch.circle.center", json!({"center": [40, 30], "radius": 10}));
                    run(&mut h, "sketch.finish", json!({}));
                    let mut panel = h.app.cam_panel.take().unwrap();
                    panel.fields.sketch = Some(sk);
                    panel.fields.stock = "80,60,12".into();
                    panel.page = if name == "code" { 4 } else { 0 };
                    h.app.cam_panel = Some(panel);
                    open(&mut h.app, None);
                }
                if name == "face" {
                    // The floor of a pocket picked in the design, then the button pressed.
                    let index = pocketed(&mut h);
                    h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point: Vec3::new(12., 12., 12.) }];
                    open(&mut h.app, Some(2));
                }
                if name == "step" {
                    // A step picked in the design, compared with the part it should leave.
                    stepped(&mut h);
                    h.app.cam_panel.as_mut().unwrap().fields.stock = "60,40,20".into();
                    open(&mut h.app, Some(2));
                }
                if ["parallel", "rough", "waterline"].iter().any(|o| name.starts_with(o)) {
                    // A dome milled, simulated in the block it comes out of.
                    let run = |h: &mut crate::scenario::Harness, id: &str, p: Value| h.app.session.execute(id, &p).unwrap();
                    run(&mut h, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Dome"}));
                    let ball = json!({"radius": 40, "center": [30, 20, -20], "operation": "intersect", "targets": ["Dome"]});
                    run(&mut h, "solid.sphere", ball);
                    let panel = h.app.cam_panel.as_mut().unwrap();
                    let f = &mut panel.fields;
                    (f.diameter, f.corner, f.step_down, f.stepover, f.stock) = ("8".into(), "4".into(), "10".into(), "0.2".into(), "60,40,20".into());
                    panel.page = usize::from(name == "parallel-tool");
                    if name.starts_with("rough") {
                        (f.diameter, f.corner, f.step_down) = ("10".into(), String::new(), "3".into());
                        (f.stepover, f.leave, f.ramp) = ("0.4".into(), "0.5".into(), "3".into());
                    }
                    if name.starts_with("waterline") {
                        (f.step_down, f.ramp) = ("1".into(), "3".into());
                    }
                    open(&mut h.app, OPERATIONS.iter().position(|o| name.starts_with(o)));
                }
                if name == "side" {
                    // The part's right side picked: it is milled with that side up.
                    pocketed(&mut h);
                    let index = facing(&h, |_, normal| normal.x > 0.9);
                    h.app.session.selection = vec![torno_engine::Sel::Face { body: "Part".into(), index, point: Vec3::new(60., 5., 5.) }];
                    let f = &mut h.app.cam_panel.as_mut().unwrap().fields;
                    (f.stock, f.depth) = ("40,20,60".into(), "2".into());
                    open(&mut h.app, Some(2));
                }
                if name.contains("playback") {
                    // Stopped part of the way, with the tool in the part.
                    let panel = h.app.cam_panel.as_mut().unwrap();
                    panel.play.at = Some(0.6 * cam_play::total(&panel.drawn.runs));
                }
                h.ctx = egui::Context::default();
                crate::fonts::setup_bundled_fonts(&h.ctx);
                h.ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
                let mut textures = std::collections::HashMap::new();
                // The simulation rows sit under the long form: a taller screen shows them.
                let size = egui::vec2(1500., 1000.);
                for frame in 0..10 {
                    if (matches!(name, "preview" | "face" | "side" | "step" | "playback")
                        || name.starts_with("parallel")
                        || name.starts_with("rough")
                        || name.starts_with("waterline")
                        || name.starts_with("setups"))
                        && frame == 4
                    {
                        h.app.run("view.fit", json!({})).unwrap();
                    }
                    let mut output = h.ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            time: Some(frame as f64 / 5.),
                            ..Default::default()
                        },
                        |ui| {
                            h.app.logic(ui.ctx());
                            h.app.ui(ui);
                        },
                    );
                    crate::ui_kit::test_textures_update(&mut textures, &output.textures_delta);
                    output.textures_delta.clear();
                    if frame == 9 {
                        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                        let image = crate::ui_kit::test_raster(&h.ctx, output.shapes, output.pixels_per_point, bounds, &textures);
                        std::fs::create_dir_all(&dir).unwrap();
                        let theme = if dark { "dark" } else { "light" };
                        image.save(std::path::Path::new(&dir).join(format!("manufacture-{name}-{theme}.png"))).unwrap();
                    }
                }
            }
        }
        torno_engine::cmd::cam_tools::use_tools_file(None);
        torno_theme::set_dark(previous);
    }
}
