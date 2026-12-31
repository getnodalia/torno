// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Extrude form: what is extruded, how far, and what it makes, each under its own heading.
use super::*;

/// The picks whose label passes `shown`, in the form's order.
fn picks(app: &SolveApp, d: &mut Dialog, ui: &mut egui::Ui, shown: impl Fn(&str) -> bool) {
    let rows: Vec<usize> = d.inputs.iter().enumerate().filter(|(_, input)| shown(input.label)).map(|(i, _)| i).collect();
    for i in rows {
        input_rows_range(d, ui, &app.session, app.preferences.origin_plane_names, i..i + 1);
    }
}

pub(super) fn rows(app: &SolveApp, d: &mut Dialog, ui: &mut egui::Ui) -> bool {
    let mut enter = false;
    ui_kit::section_heading(ui, "ui.profile");
    picks(app, d, ui, |label| !matches!(label, TO_OBJECT | EXTRUDE_TARGETS));
    ui_kit::section_heading(ui, "ui.extent");
    extent_type(d, ui);
    picks(app, d, ui, |label| label == TO_OBJECT);
    enter |= extent(d, ui);
    ui_kit::section_heading(ui, "Result");
    operation(d, ui);
    picks(app, d, ui, |label| label == EXTRUDE_TARGETS);
    enter |= options(app, d, ui);
    enter
}

fn extent_type(d: &mut Dialog, ui: &mut egui::Ui) {
    let Kind::Extrude { all, .. } = &mut d.kind else { return };
    let mut ext = if to_object_on(&d.inputs) { 1 } else { usize::from(*all) * 2 };
    form_row(ui, "Extent Type", |ui| {
        combo(ui, "ex_ext", &["Distance", "To Object", "All"], &mut ext);
        *all = ext == 2;
        set_to_object(&mut d.inputs, &mut d.active, ext == 1);
    });
}

fn extent(d: &mut Dialog, ui: &mut egui::Ui) -> bool {
    let Kind::Extrude { distance, direction, auto_op, smart, distance2, to_offset, all, .. } = &mut d.kind else { return false };
    let mut enter = false;
    if to_object_on(&d.inputs) {
        enter |= expr_row(ui, "To Offset", to_offset);
    } else if !*all {
        enter |= expr_row(ui, "Distance", distance);
    }
    // One Side, Two Sides, Symmetric (a flip is a negative distance), across the form so that the
    // three stay in words.
    let order = [0usize, TWO_SIDES, 2];
    let reversed = *direction == 1 || *direction == TWO_SIDES_REVERSED;
    let shown = match *direction {
        1 => 0,
        TWO_SIDES_REVERSED => TWO_SIDES,
        d => d,
    };
    let was = order.iter().position(|o| *o == shown).unwrap_or(0);
    let mut pos = was;
    ui_kit::named_control(ui, "Direction", |ui| {
        ui_kit::segmented(ui, &mut pos, &["One Side", "Two Sides", "Symmetric"], ui_kit::Segments::default());
    });
    if pos != was {
        *direction = match (order.get(pos).copied().unwrap_or(0), reversed) {
            (0, true) => 1,
            (TWO_SIDES, true) => TWO_SIDES_REVERSED,
            (d, _) => d,
        };
        // Selecting Symmetric applies the current total-distance semantics.
        d.extra.insert("convention".into(), json!(torno_engine::doc::ExtrudeConvention::TotalDistance));
        // An explicit direction ends the automatic choices (#1257).
        smart.manual_dir = true;
        *auto_op = false;
    }
    if two_sided(*direction) {
        enter |= expr_row(ui, "Distance 2", distance2);
    }
    enter
}

fn operation(d: &mut Dialog, ui: &mut egui::Ui) {
    let Kind::Extrude { operation, auto_op, smart, .. } = &mut d.kind else { return };
    // A choice made by hand sticks, the shown one included (#6901): Extrude's own choice
    // stops before the next frame makes it.
    if crate::op_auto::op_row(ui, "ex_op", operation) {
        *auto_op = false;
        // Cutting air does nothing: Cut points into the body unless the direction was set (#18243).
        smart.point_cut = crate::dialogs::OPS.get(*operation) == Some(&"cut") && !smart.manual_dir;
    }
    // Join and Cut take their bodies in Target Bodies. A body picked there is a
    // choice by hand, so Extrude's automatic operation stops changing it.
    set_extrude_targets(&mut d.inputs, &mut d.active, &mut d.extra, *operation);
    if d.inputs.iter().any(|i| i.label == EXTRUDE_TARGETS && !i.items.is_empty()) {
        *auto_op = false;
    }
}

fn options(app: &SolveApp, d: &mut Dialog, ui: &mut egui::Ui) -> bool {
    let Kind::Extrude { direction, auto_op, smart, taper, taper_present, start, offset_start, thin, wall, wall_side, wall2, .. } = &mut d.kind else {
        return false;
    };
    let mut enter = false;
    ui_kit::section(ui, "extrude_options", "Options", true, |ui| {
        let was_thin = *thin;
        let was_direction = *direction;
        let mut reverse = *direction == 1 || *direction == TWO_SIDES_REVERSED;
        if *direction < 2 || two_sided(*direction) {
            ui_kit::checkbox_grid(ui, &mut [("Thin Extrude", thin), ("Reverse Direction", &mut reverse)], 2);
            *direction = match (two_sided(*direction), reverse) {
                (true, true) => TWO_SIDES_REVERSED,
                (true, false) => TWO_SIDES,
                (false, r) => usize::from(r),
            };
            if *direction != was_direction {
                smart.manual_dir = true;
                *auto_op = false;
            }
        } else {
            ui_kit::checkbox_grid(ui, &mut [("Thin Extrude", thin)], 2);
        }
        if *thin != was_thin {
            set_thin(&mut d.inputs, *thin);
        }
        if *thin {
            choice_row(ui, "Wall Location", "ex_wall", wall_side, &WALL_LABELS);
            enter |= expr_row_positive(ui, "Wall Thickness", wall);
            if *wall_side == 3 {
                enter |= expr_row_positive(ui, "Thickness Outside", wall2);
            }
        }
    });
    let advanced = *offset_start || object_on(&d.inputs, FROM_OBJECT) || *taper_present;
    ui_kit::section(ui, "extrude_advanced", "Advanced", advanced, |ui| {
        let old = if object_on(&d.inputs, FROM_OBJECT) { 2 } else { usize::from(*offset_start) };
        let mut st = old;
        form_row(ui, "Start", |ui| {
            combo(ui, "ex_start", &["Profile Plane", "Offset", "From Object"], &mut st);
            if st != old {
                *offset_start = st == 1;
                set_object(&mut d.inputs, &mut d.active, FROM_OBJECT, st == 2);
                if st == 1 && start.is_empty() {
                    *start = length_default(&app.session, "5");
                }
                if st == 0 {
                    start.clear();
                }
            }
        });
        if st != 0 {
            enter |= expr_row(ui, "Offset", start);
        }
        if *direction < 2 {
            form_row(ui, "Taper Angle", |ui| {
                let before = taper.clone();
                enter |= field(ui, taper);
                if *taper != before {
                    *taper_present = !taper.trim().is_empty();
                }
            });
        }
    });
    enter
}
