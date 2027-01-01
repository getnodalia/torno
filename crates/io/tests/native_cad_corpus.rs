// SPDX-License-Identifier: MIT OR Apache-2.0
//! What FreeCAD and Rhino files import as, one JSON line a file, to compare readers on real files.
//! Run with `NODALIA_CAD_CORPUS=<folder>` and `--ignored --nocapture`.

use std::fmt::Write as _;

fn esc(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '"' || c == '\\' {
                format!("\\{c}")
            } else if c.is_control() {
                " ".into()
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn line(path: &std::path::Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut out = format!("{{\"file\":\"{}\"", esc(&name));
    let started = std::time::Instant::now();
    let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| torno_io::step_import_feature(&b, &name).map_err(|e| e.to_string()));
    let _ = write!(out, ",\"seconds\":{:.2}", started.elapsed().as_secs_f64());
    match read {
        Err(e) => {
            let _ = write!(out, ",\"error\":\"{}\"}}", esc(&e));
        }
        Ok(f) => {
            let _ = write!(out, ",\"warnings\":{},\"bodies\":[", f.warnings.len());
            for (i, body) in f.import.bodies.iter().enumerate() {
                let sep = if i == 0 { "" } else { "," };
                let body_name = esc(f.body_names.get(i).map_or("", String::as_str));
                let hidden = f.invisible.get(i).copied().unwrap_or(false);
                let _ = write!(out, "{sep}{{\"name\":\"{body_name}\",\"hidden\":{hidden}");
                match torno_kernel::measure(&body.body) {
                    Ok(m) => {
                        let (lo, hi) = (m.bbox.min, m.bbox.max);
                        let _ = write!(out, ",\"volume\":{:.4},\"area\":{:.4},\"faces\":{}", m.volume, m.area, m.merged.faces);
                        let _ = write!(out, ",\"bbox\":[{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}]}}", lo.x, lo.y, lo.z, hi.x, hi.y, hi.z);
                    }
                    Err(e) => {
                        let _ = write!(out, ",\"error\":\"{}\"}}", esc(&e.to_string()));
                    }
                }
            }
            out.push_str("]}");
        }
    }
    out
}

#[test]
#[ignore = "needs a folder of files: NODALIA_CAD_CORPUS"]
fn report_native_cad_corpus() {
    let Ok(dir) = std::env::var("NODALIA_CAD_CORPUS") else { return };
    let mut files: Vec<_> =
        std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| torno_io::is_native_cad_path(&p.to_string_lossy())).collect();
    files.sort();
    for f in files {
        println!("{}", line(&f));
    }
}
