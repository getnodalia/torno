//! Measurement for MEASURABLE.md, metric 1. Copy to crates/theme/tests/measure.rs and run
//! `cargo test -p torno-theme --test measure -- --nocapture`. Uses the public API only.
use egui::Color32;
use torno_theme::{ColorVision, Tokens, composite, contrast_ratio};

type Pair = (&'static str, f64, Color32, Color32);

fn text_pairs(t: &Tokens) -> Vec<Pair> {
    let hover = composite(t.hover, t.panel);
    vec![
        ("text/panel", 4.5, t.text, t.panel),
        ("text/dialog_bg", 4.5, t.text, t.dialog_bg),
        ("text/control_fill", 4.5, t.text, t.control_fill),
        ("text/hover", 4.5, t.text, hover),
        ("text_dim/panel", 4.5, t.text_dim, t.panel),
        ("text_dim/field", 4.5, t.text_dim, t.field),
        ("text_dim/hover", 4.5, t.text_dim, hover),
        ("app_bar_text/app_bar", 4.5, t.app_bar_text, t.app_bar),
        ("on_accent/accent", 4.5, t.on_accent, t.accent),
        ("selected_ink/selected_bg", 4.5, t.selected_ink, composite(t.selected_bg, t.dialog_body)),
        ("form_ink/dialog_body", 4.5, t.form_ink, t.dialog_body),
        ("form_dim/dialog_body", 4.5, t.form_dim, t.dialog_body),
        ("form_primary/dialog_body", 4.5, t.form_primary, t.dialog_body),
        ("form_success/fill", 4.5, t.form_success, composite(t.form_success_fill, t.dialog_body)),
        ("form_error/fill", 4.5, t.form_error, composite(t.form_error_fill, t.dialog_body)),
        ("error/panel", 4.5, t.error, t.panel),
        ("warning/panel", 4.5, t.warning, t.panel),
        ("nav_tip_ink/nav_tip", 4.5, t.nav_tip_ink, t.nav_tip),
        ("dimension/viewport", 4.5, t.dimension, t.viewport_top),
    ]
}

fn mark_pairs(t: &Tokens) -> Vec<Pair> {
    let vp = t.viewport_top;
    vec![
        ("agent_ok/app_bar", 3.0, t.agent_ok, t.app_bar),
        ("agent_busy/app_bar", 3.0, t.agent_busy, t.app_bar),
        ("sketch/viewport", 3.0, t.sketch, vp),
        ("sketch_fixed/viewport", 3.0, t.sketch_fixed, vp),
        ("sketch_locked/viewport", 3.0, t.sketch_locked, vp),
        ("sketch_conflict/viewport", 3.0, t.sketch_conflict, vp),
        ("sketch_projected/viewport", 3.0, t.sketch_projected, vp),
        ("sketch_lost/viewport", 3.0, t.sketch_lost, vp),
        ("sketch_construction/viewport", 3.0, t.sketch_construction, vp),
        ("sketch_centerline/viewport", 3.0, t.sketch_centerline, vp),
        ("construction_geom/viewport", 3.0, t.construction_geom, vp),
        ("axis_x/viewport", 3.0, t.axis_x, vp),
        ("axis_y/viewport", 3.0, t.axis_y, vp),
        ("axis_z/viewport", 3.0, t.axis_z, vp),
        ("glyph_text/glyph_bg", 3.0, t.glyph_text, t.glyph_bg),
    ]
}

#[test]
fn measure() {
    for (title, pairs) in [("text", text_pairs as fn(&Tokens) -> Vec<Pair>), ("marks", mark_pairs)] {
        let (mut failing, mut total, mut worst) = (0, 0, f64::MAX);
        let mut per_pair = std::collections::BTreeMap::new();
        for dark in [false, true] {
            for mode in ColorVision::ALL {
                for (name, floor, ink, ground) in pairs(&Tokens::themed(dark, mode)) {
                    let r = contrast_ratio(composite(ink, ground), ground);
                    total += 1;
                    worst = worst.min(r);
                    if r < floor {
                        failing += 1;
                        *per_pair.entry(name).or_insert(0) += 1;
                    }
                }
            }
        }
        println!("{title}: {failing}/{total} below floor, worst ratio {worst:.2}, {per_pair:?}");
    }
}
