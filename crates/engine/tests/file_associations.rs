//! The files Torno opens are the files its installers say it opens: the Linux MIME package, the
//! macOS document types and the Windows registrations name the same extensions, `torno_io` reads
//! every one of them, and the ones a design can be written to open again in any letter case.

use std::path::Path;

use serde_json::{Value, json};
use torno_engine::Session;

/// A design, and the names designs had before `.tor` (docs/compatibility.md).
const DESIGNS: &[&str] = &["tor", "torno", "sc", "solidcraft"];
/// CAD and mesh files Torno opens from the file manager (never as the default).
const CAD: &[&str] = &["step", "stp", "igs", "iges", "3mf", "stl"];

fn packaging(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/platforms").join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("torno-assoc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

#[test]
fn every_installer_names_every_associated_extension() {
    let mime = packaging("linux/dev.danielmiguelt.Torno.mime.xml");
    let plist = packaging("macos/Info.plist.in");
    let wix = packaging("windows/torno.wxs");
    for ext in DESIGNS {
        assert!(mime.contains(&format!("pattern=\"*.{ext}\"")), "mime.xml: .{ext}");
        assert!(plist.contains(&format!("<string>{ext}</string>")), "Info.plist.in: .{ext}");
        assert!(wix.contains(&format!("SupportedTypes\" Name=\".{ext}")), "torno.wxs: .{ext}");
    }
    for ext in CAD {
        assert!(plist.contains(&format!("<string>{ext}</string>")), "Info.plist.in: .{ext}");
        assert!(wix.contains(&format!("Classes\\.{ext}\\OpenWithProgids")), "torno.wxs: .{ext}");
        assert!(wix.contains(&format!("SupportedTypes\" Name=\".{ext}")), "torno.wxs: SupportedTypes .{ext}");
    }
}

#[test]
fn the_desktop_entry_lists_every_declared_and_cad_mime_type() {
    let mime = packaging("linux/dev.danielmiguelt.Torno.mime.xml");
    let desktop = packaging("linux/dev.danielmiguelt.Torno.desktop");
    let line = desktop.lines().find_map(|l| l.strip_prefix("MimeType=")).expect("MimeType=");
    for part in mime.split("<mime-type type=\"").skip(1) {
        let name = part.split('"').next().unwrap_or_default();
        assert!(line.split(';').any(|m| m == name), "{name}");
    }
    for mime in ["model/step", "model/iges", "model/stl", "model/3mf"] {
        assert!(line.split(';').any(|m| m == mime), "{mime}");
    }
}

#[test]
fn torno_reads_every_cad_extension_its_installers_register_in_any_case() {
    let readable = torno_io::formats::open_extensions(true);
    for ext in CAD {
        assert!(readable.contains(ext), ".{ext} is registered with the installers but Torno does not open it");
        assert!(torno_io::formats::import_for_path(&format!("part.{ext}")).is_some(), ".{ext}");
        assert!(torno_io::formats::import_for_path(&format!("PART.{}", ext.to_uppercase())).is_some(), ".{}", ext.to_uppercase());
    }
}

#[test]
fn a_saved_design_opens_again_under_each_of_its_extensions_and_cases() {
    let dir = temp_dir("designs");
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 10}));
    let source = dir.join("source.tor");
    run(&mut s, "file.save_as", json!({"path": source.to_string_lossy()}));
    for ext in DESIGNS {
        for name in [format!("part.{ext}"), format!("PART.{}", ext.to_uppercase())] {
            let copy = dir.join(&name);
            std::fs::copy(&source, &copy).unwrap();
            let mut again = Session::default();
            let opened = run(&mut again, "doc.open", json!({"path": copy.to_string_lossy()}));
            assert_eq!(opened["features"].as_u64(), Some(1), "{name}: {opened}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_cad_files_torno_writes_open_again_under_each_registered_extension_and_case() {
    let dir = temp_dir("cad");
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 10}));
    let path = |name: &str| dir.join(name).to_string_lossy().to_string();
    run(&mut s, "file.export_step", json!({"path": path("part.step")}));
    run(&mut s, "file.export_stl", json!({"path": path("part.stl")}));
    run(&mut s, "file.export_3mf", json!({"path": path("part.3mf")}));
    for (source, exts) in [("part.step", ["step", "stp"]), ("part.stl", ["stl", "stl"]), ("part.3mf", ["3mf", "3mf"])] {
        for ext in exts {
            for name in [format!("copy.{ext}"), format!("COPY.{}", ext.to_uppercase())] {
                std::fs::copy(dir.join(source), dir.join(&name)).unwrap();
                let mut again = Session::default();
                let opened = run(&mut again, "doc.open", json!({"path": path(&name)}));
                assert!(opened["component"].is_u64(), "{name}: {opened}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_of_any_registered_extension_is_refused_without_a_crash() {
    let dir = temp_dir("junk");
    for ext in DESIGNS.iter().chain(CAD) {
        let path = dir.join(format!("junk.{ext}"));
        std::fs::write(&path, b"this is not a model").unwrap();
        let mut s = Session::default();
        assert!(s.execute("doc.open", &json!({"path": path.to_string_lossy()})).is_err(), ".{ext}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
