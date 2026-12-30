// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the reader makes of STEP files: `cargo run -p nodalia-step --example step_report -- file.step …`.
#![allow(clippy::unwrap_used)]

use nodalia_brep::mass::solid_properties;
use std::collections::BTreeMap;

fn main() {
    for path in std::env::args().skip(1) {
        let started = std::time::Instant::now();
        println!("== {path}");
        let import = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| nodalia_step::read(&d)) {
            Ok(i) => i,
            Err(e) => {
                println!("   not read: {e}");
                continue;
            }
        };
        println!(
            "   {} parts, {} instances, {} rejected, {:.2} s",
            import.parts.len(),
            import.instances.len(),
            import.rejected.len(),
            started.elapsed().as_secs_f64()
        );
        for p in &import.parts {
            let mass = p.brep.solid_ids().next().map(|s| solid_properties(&p.brep, s));
            let size = match mass {
                Some(Ok(m)) => format!("volume {:.9} area {:.9}", m.volume, m.area),
                Some(Err(e)) => format!("not measured: {e}"),
                None => "no solid".into(),
            };
            let (faces, edges) = (p.brep.face_count(), p.brep.edge_count());
            println!("   part #{} '{}': {faces} faces, {edges} edges, valid within {:e} mm, {size}", p.id, p.name, p.tolerance.linear);
            if let Some((a, b)) = p.brep.vertex_bounds() {
                println!("      vertices from ({:.4}, {:.4}, {:.4}) to ({:.4}, {:.4}, {:.4})", a.x, a.y, a.z, b.x, b.y, b.z);
            }
            for r in &p.repairs {
                println!("      repair: {r}");
            }
        }
        // Bodies of one kind left out for one reason are one line.
        let mut alike = BTreeMap::<(&str, &[String]), Vec<u64>>::new();
        for r in &import.rejected {
            alike.entry((&r.kind, &r.reasons)).or_default().push(r.id);
        }
        for ((kind, reasons), ids) in alike {
            println!("   rejected {} {kind}, first #{}:", ids.len(), ids[0]);
            for reason in reasons.iter().take(12) {
                println!("      {}", reason.chars().take(260).collect::<String>());
            }
        }
        for n in import.notes.iter().take(6) {
            println!("   note: {n}");
        }
        for p in import.problems.iter().take(4) {
            println!("   problem: {p}");
        }
        let unread: usize = import.unread.values().sum();
        println!("   {unread} instances of {} types not read", import.unread.len());
    }
}
