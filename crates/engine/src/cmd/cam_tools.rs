//! `cam.tools`, `cam.tool_save` and `cam.tool_delete`: the shop's named tools (`nodalia-cam`'s
//! [`Library`]), kept in `cam-tools.json` in Torno's per-user data folder (`TORNO_CAM_TOOLS` names
//! another file). A `cam.*` call may give its `tool` as one of these names instead of the four
//! numbers. The file is the whole store: each command reads it, changes it and writes it back
//! through a temporary file, so a crash never leaves half a library. A file that cannot be read
//! is never overwritten; the error names it so the person can move it aside. None of these
//! changes the design, so none has an undo step.

use std::path::{Path, PathBuf};

use nodalia_cam::{Library, LibraryTool, Tool, ToolKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::bad;
use crate::{Result, Session};

/// The largest library file read: 500 tools are a few tens of kilobytes.
const MAX_FILE: u64 = 1 << 20;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("cam.tools", "Tool library", list).icon("sheet").noundo().read_only().any_part().params(
        "none → tools: [{name, kind, diameter, feed, plunge_feed, spindle_rpm, flutes, angle, corner}] by name, file (where the library is kept)",
    ),
    CommandSpec::new("cam.tool_save", "Save tool", save).icon("sheet").noundo().read_only().any_part().params(
        "name (1 to 64 characters; the same name in any case replaces that tool); kind? \"end_mill\" (default) | \"drill\" | \"v_cutter\"; diameter, feed, plunge_feed, spindle_rpm; flutes? (1 to 12, default 2); angle? (a V cutter's included angle, default 90); corner? (an end mill's rounded edge, mm: 0, the default, is flat and half the diameter is a ball) \
         → saved name, tools (how many the library holds). A `cam.*` call can then give `tool` as the name",
    ),
    CommandSpec::new("cam.tool_delete", "Delete tool", delete).icon("sheet").noundo().read_only().any_part().params("name → deleted: whether there was such a tool"),
];

thread_local! {
    /// A library file chosen for this thread, so tests running side by side never share one.
    static THIS_THREAD: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Keeps this thread's `cam.*` calls on the library in `file` (`None` returns to the usual one).
/// For tests, which must not read or write the person's own library.
pub fn use_tools_file(file: Option<PathBuf>) {
    THIS_THREAD.with(|f| *f.borrow_mut() = file);
}

/// Where the library is kept, if the system has a place for it.
fn library_file() -> Option<PathBuf> {
    if let Some(p) = THIS_THREAD.with(|f| f.borrow().clone()) {
        return Some(p);
    }
    std::env::var_os("TORNO_CAM_TOOLS")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::recovery::data_dir().map(|d| d.join("cam-tools.json")))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileTool {
    name: String,
    kind: String,
    diameter: f64,
    feed: f64,
    plunge_feed: f64,
    spindle_rpm: f64,
    flutes: u32,
    angle: f64,
    // Written only for a rounded tool, so that a Torno without them still reads any other library.
    #[serde(default, skip_serializing_if = "is_flat")]
    corner: f64,
}

fn is_flat(corner: &f64) -> bool {
    *corner == 0.0
}

// An unknown key is refused rather than dropped: a newer Torno's file is never rewritten without it.
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileLibrary {
    tools: Vec<FileTool>,
}

impl FileTool {
    fn of(t: &LibraryTool) -> FileTool {
        FileTool {
            name: t.name.clone(),
            kind: t.kind.name().to_string(),
            diameter: t.tool.diameter,
            feed: t.tool.feed,
            plunge_feed: t.tool.plunge_feed,
            spindle_rpm: t.tool.spindle_rpm,
            flutes: t.flutes,
            angle: t.angle,
            corner: t.tool.corner,
        }
    }

    fn tool(&self) -> std::result::Result<LibraryTool, nodalia_cam::CamError> {
        Ok(LibraryTool {
            name: self.name.clone(),
            kind: ToolKind::parse(&self.kind)?,
            tool: Tool {
                diameter: self.diameter,
                feed: self.feed,
                plunge_feed: self.plunge_feed,
                spindle_rpm: self.spindle_rpm,
                corner: self.corner,
            },
            flutes: self.flutes,
            angle: self.angle,
        })
    }
}

fn describe(t: &LibraryTool) -> Value {
    json!({
        "name": t.name, "kind": t.kind.name(), "diameter": t.tool.diameter, "feed": t.tool.feed,
        "plunge_feed": t.tool.plunge_feed, "spindle_rpm": t.tool.spindle_rpm, "flutes": t.flutes, "angle": t.angle, "corner": t.tool.corner,
    })
}

/// The library in `file`; empty when there is no file yet.
fn load(cmd: &str, file: &Path) -> Result<Library> {
    let text = match std::fs::metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Library::new()),
        Err(e) => return Err(bad(cmd, format!("cannot read {}: {e}", file.display()))),
        Ok(m) if m.len() > MAX_FILE => return Err(bad(cmd, format!("{} is over {MAX_FILE} bytes; move it aside", file.display()))),
        Ok(_) => std::fs::read_to_string(file).map_err(|e| bad(cmd, format!("cannot read {}: {e}", file.display())))?,
    };
    let damaged = |why: String| bad(cmd, format!("{} is damaged ({why}); move it aside to start a new library", file.display()));
    let parsed: FileLibrary = serde_json::from_str(&text).map_err(|e| damaged(e.to_string()))?;
    let tools = parsed.tools.iter().map(FileTool::tool).collect::<std::result::Result<Vec<_>, _>>().map_err(|e| damaged(e.to_string()))?;
    Library::from_tools(tools).map_err(|e| damaged(e.to_string()))
}

/// Writes the library through a temporary file beside it, so the old one stays whole until the
/// new one is complete.
fn store(cmd: &str, file: &Path, lib: &Library) -> Result<()> {
    let out = FileLibrary { tools: lib.tools().iter().map(FileTool::of).collect() };
    let text = serde_json::to_string_pretty(&out).map_err(|e| bad(cmd, e.to_string()))?;
    let fail = |e: std::io::Error| bad(cmd, format!("cannot write {}: {e}", file.display()));
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(fail)?;
    std::fs::rename(&tmp, file).map_err(fail)
}

fn file_for(cmd: &str) -> Result<PathBuf> {
    library_file().ok_or_else(|| bad(cmd, "this system has no per-user data folder; set TORNO_CAM_TOOLS to a file"))
}

/// A named tool for a `cam.*` call: its numbers, and a V cutter's angle.
pub(super) fn resolve(cmd: &str, name: &str) -> Result<(Tool, Option<f64>)> {
    let lib = load(cmd, &file_for(cmd)?)?;
    let t = lib.get(name).ok_or_else(|| bad(cmd, format!("no tool named \"{name}\" in the library (`cam.tools` lists them)")))?;
    Ok((t.tool, (t.kind == ToolKind::VCutter).then_some(t.angle)))
}

fn list(_s: &mut Session, p: &Value) -> Result<Value> {
    if p.as_object().is_some_and(|o| !o.is_empty()) {
        return Err(bad("cam.tools", "takes no parameters"));
    }
    let file = file_for("cam.tools")?;
    let lib = load("cam.tools", &file)?;
    Ok(json!({"tools": lib.tools().iter().map(describe).collect::<Vec<_>>(), "file": file.display().to_string()}))
}

fn save(_s: &mut Session, p: &Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct In {
        name: String,
        kind: Option<String>,
        diameter: f64,
        feed: f64,
        plunge_feed: f64,
        spindle_rpm: f64,
        flutes: Option<u32>,
        angle: Option<f64>,
        corner: Option<f64>,
    }
    const CMD: &str = "cam.tool_save";
    let i: In = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let kind = ToolKind::parse(i.kind.as_deref().unwrap_or("end_mill")).map_err(|e| bad(CMD, e.to_string()))?;
    let tool = LibraryTool {
        name: i.name,
        kind,
        tool: Tool { diameter: i.diameter, feed: i.feed, plunge_feed: i.plunge_feed, spindle_rpm: i.spindle_rpm, corner: i.corner.unwrap_or(0.0) },
        flutes: i.flutes.unwrap_or(2),
        angle: i.angle.unwrap_or(90.0),
    };
    let file = file_for(CMD)?;
    let mut lib = load(CMD, &file)?;
    lib.save(tool.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    store(CMD, &file, &lib)?;
    Ok(json!({"saved": tool.name.trim(), "tools": lib.tools().len()}))
}

fn delete(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "cam.tool_delete";
    let name = p.get("name").and_then(Value::as_str).ok_or_else(|| bad(CMD, "`name` is required"))?;
    let file = file_for(CMD)?;
    let mut lib = load(CMD, &file)?;
    let deleted = lib.remove(name);
    if deleted {
        store(CMD, &file, &lib)?;
    }
    Ok(json!({"deleted": deleted}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library file of this test's own; the thread keeps it until the test ends.
    fn own_file(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("torno-cam-tools-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("nested").join("cam-tools.json");
        use_tools_file(Some(file.clone()));
        file
    }

    fn session() -> Session {
        Session::new(torno_doc::Document::new("Untitled"))
    }

    fn mill(name: &str, d: f64) -> Value {
        json!({"name": name, "diameter": d, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000})
    }

    #[test]
    fn a_saved_tool_is_listed_after_a_restart_and_deleted_by_name() {
        let file = own_file("roundtrip");
        let mut s = session();
        assert_eq!(list(&mut s, &json!({})).unwrap()["tools"], json!([]), "no file yet is an empty library");
        let a = save(&mut s, &mill("6 mm carbide", 6.0)).unwrap();
        assert_eq!(a["tools"], 1);
        save(&mut s, &json!({"name": "90 deg V", "kind": "v_cutter", "angle": 60, "diameter": 12, "feed": 600, "plunge_feed": 200, "spindle_rpm": 9000, "flutes": 3})).unwrap();
        assert!(file.exists(), "written to the library file, creating its folder");
        // A fresh read, as after restarting the app, sees both, by name.
        let l = list(&mut s, &json!({})).unwrap();
        assert_eq!(l["tools"][0]["name"], "6 mm carbide");
        assert_eq!(l["tools"][1]["kind"], "v_cutter");
        assert_eq!(l["tools"][1]["angle"], 60.0);
        assert_eq!(delete(&mut s, &json!({"name": "6 MM CARBIDE"})).unwrap()["deleted"], true);
        assert_eq!(delete(&mut s, &json!({"name": "6 mm carbide"})).unwrap()["deleted"], false);
        assert_eq!(list(&mut s, &json!({})).unwrap()["tools"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(file.parent().and_then(Path::parent).unwrap());
    }

    #[test]
    fn a_call_can_name_its_tool_and_a_v_cutter_brings_its_angle() {
        let file = own_file("by-name");
        let mut s = session();
        save(&mut s, &mill("6 mm carbide", 6.0)).unwrap();
        save(&mut s, &json!({"name": "60 V", "kind": "v_cutter", "angle": 60, "diameter": 12, "feed": 600, "plunge_feed": 200, "spindle_rpm": 9000}))
            .unwrap();
        let cut = json!({"depth": 4, "step_down": 2, "safe_z": 5, "stepover": 0.4});
        let by_name = |tool: Value| {
            let p = json!({"operation": "pocket", "tool": tool, "cut": cut, "outline": [[0, 0], [40, 0], [40, 30], [0, 30]]});
            super::super::cam::run(&mut session(), &p)
        };
        let named = by_name(json!("6 mm CARBIDE")).unwrap();
        let typed = by_name(json!({"diameter": 6, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000})).unwrap();
        assert_eq!(named["gcode"], typed["gcode"], "the named tool cuts exactly like the same four numbers");
        let err = by_name(json!("no such tool")).unwrap_err().to_string();
        assert!(err.contains("no tool named") && err.contains("cam.tools"), "{err}");
        let chamfer = |tool: Value, angle: Option<f64>| {
            let mut p = json!({"operation": "chamfer", "tool": tool, "cut": cut, "outline": [[0, 0], [40, 0], [40, 30], [0, 30]],
                "side": "outside", "width": 1.0, "stock": {"min": [-5, -5], "max": [45, 35], "thickness": 10}});
            if let Some(a) = angle {
                p["angle"] = json!(a);
            }
            super::super::cam::run(&mut session(), &p).unwrap()["simulation"]["removed_mm3"].as_f64().unwrap()
        };
        let named_v = chamfer(json!("60 V"), None);
        let typed_60 = chamfer(json!({"diameter": 12, "feed": 600, "plunge_feed": 200, "spindle_rpm": 9000}), Some(60.0));
        assert_eq!(named_v, typed_60, "the library's angle is used when the call gives none");
        // In any other operation the same cutter is simulated as the V it is, not as a 12 mm end mill.
        let groove = |tool: Value| {
            let p = json!({"operation": "contour", "side": "on", "tool": tool, "cut": cut, "outline": [[10, 10], [50, 10], [50, 40], [10, 40]],
                "stock": {"min": [0, 0], "max": [60, 50], "thickness": 10}});
            super::super::cam::run(&mut session(), &p).unwrap()["simulation"]["removed_mm3"].as_f64().unwrap()
        };
        let v = groove(json!("60 V"));
        let flat = groove(json!({"diameter": 12, "feed": 600, "plunge_feed": 200, "spindle_rpm": 9000}));
        // 140 mm of a 4 mm deep 60 degree groove: 4 * 4 * tan(30) mm2 across, against 48 mm2.
        assert!((v / (140.0 * 16.0 * 30f64.to_radians().tan()) - 1.0).abs() < 0.1, "{v}");
        assert!(flat > 4.0 * v, "{flat} against {v}");
        let _ = std::fs::remove_dir_all(file.parent().and_then(Path::parent).unwrap());
    }

    #[test]
    fn hostile_input_and_a_damaged_file_give_errors_and_lose_nothing() {
        let file = own_file("hostile");
        let mut s = session();
        for bad_call in [
            json!({"name": "", "diameter": 6, "feed": 1, "plunge_feed": 1, "spindle_rpm": 1}),
            json!({"name": "x", "diameter": -1, "feed": 1, "plunge_feed": 1, "spindle_rpm": 1}),
            json!({"name": "x", "kind": "saw", "diameter": 6, "feed": 1, "plunge_feed": 1, "spindle_rpm": 1}),
            json!({"name": "x", "diameter": 6, "feed": 1, "plunge_feed": 1, "spindle_rpm": 1, "flutes": 99}),
            json!({"name": "x", "diameter": 6, "feed": 1, "plunge_feed": 1, "spindle_rpm": 1, "colour": "red"}),
            json!({"name": "x"}),
            json!(null),
        ] {
            assert!(save(&mut s, &bad_call).is_err(), "{bad_call}");
        }
        assert!(delete(&mut s, &json!({})).is_err());
        assert!(list(&mut s, &json!({"x": 1})).is_err());
        assert!(!file.exists(), "a refused call writes nothing");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        for text in [
            "{not json",
            r#"{"tools":[{"name":"a","kind":"saw","diameter":1,"feed":1,"plunge_feed":1,"spindle_rpm":1,"flutes":2,"angle":0}]}"#,
            r#"{"tools":[],"extra":1}"#,
        ] {
            std::fs::write(&file, text).unwrap();
            let e = list(&mut s, &json!({})).unwrap_err().to_string();
            assert!(e.contains("damaged") && e.contains("move it aside"), "{e}");
            assert!(save(&mut s, &mill("new", 6.0)).is_err(), "a damaged file is never overwritten");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        std::fs::write(&file, vec![b' '; (MAX_FILE + 1) as usize]).unwrap();
        assert!(list(&mut s, &json!({})).unwrap_err().to_string().contains("over"));
        let _ = std::fs::remove_dir_all(file.parent().and_then(Path::parent).unwrap());
    }
}
