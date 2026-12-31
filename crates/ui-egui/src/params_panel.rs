// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Parameters panel: the design's own parameters and favourites under the Browser, each
//! with its value. A click on a value edits its expression in place; the header's button opens
//! Change Parameters with a new row. The panel is there while the design has something to list
//! and Preferences › Layout keeps it on.

use std::sync::Arc;

use egui::{Align2, FontId, Key, Rect, Sense, pos2, vec2};
use serde_json::json;
use torno_theme::Tokens;

use crate::SolveApp;
use crate::params_dialog::{Row, rows, show_value};

/// The longest expression the field takes.
const MAX_EXPRESSION: usize = 512;

/// What the panel keeps between frames.
#[derive(Default)]
pub(crate) struct ParamsPanel {
    /// The rows at one revision of one design: listing evaluates every parameter.
    listed: Option<(String, u64, Arc<Vec<Row>>)>,
    editing: Option<Editing>,
}

struct Editing {
    name: String,
    text: String,
    focused: bool,
    refused: bool,
}

fn listed(app: &mut SolveApp) -> Arc<Vec<Row>> {
    if let Some((document, revision, rows)) = &app.params_panel.listed
        && *document == app.session.document_id
        && *revision == app.session.revision
    {
        return rows.clone();
    }
    let kept = Arc::new(rows(app).into_iter().filter(|row| row.source == "user" || row.favorite).collect::<Vec<_>>());
    app.params_panel.listed = Some((app.session.document_id.clone(), app.session.revision, kept.clone()));
    kept
}

/// Reads the design's parameters for this frame, before the panels are laid out.
pub(crate) fn refresh(app: &mut SolveApp) {
    if app.preferences.parameters_panel {
        listed(app);
    }
}

/// Whether there is something to show.
pub(crate) fn available(app: &SolveApp) -> bool {
    app.preferences.parameters_panel && app.params_panel.listed.as_ref().is_some_and(|(_, _, rows)| !rows.is_empty())
}

/// Opens Change Parameters on a new row.
pub(crate) fn add(app: &mut SolveApp) {
    crate::params_dialog::open(app);
    if let Some(dialog) = app.params.as_mut() {
        dialog.adding = true;
        dialog.focus_new = true;
    }
}

pub(crate) fn contents(app: &mut SolveApp, ui: &mut egui::Ui) {
    let rows = listed(app);
    let top = ui.cursor().top();
    let output = egui::ScrollArea::vertical().id_salt("params_panel").auto_shrink([false, true]).min_scrolled_height(0.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for parameter in rows.iter() {
            row(app, ui, parameter);
        }
        ui.add_space(Tokens::get().space_4);
    });
    crate::panel_runtime::report_content_extent(ui, top, output.content_size.y, true);
}

fn row(app: &mut SolveApp, ui: &mut egui::Ui, parameter: &Row) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), crate::ui_kit::row_height()), Sense::hover());
    let editing = app.params_panel.editing.as_ref().is_some_and(|e| e.name == parameter.name);
    let line = rect.shrink2(vec2(t.space_12, 0.0));
    let middle = line.left() + line.width() * 0.5;
    let mono = FontId::monospace(t.font_body);
    let name_place = Rect::from_min_max(line.min, pos2(middle - t.space_4, line.bottom()));
    let value_place = Rect::from_min_max(pos2(middle, line.top()), line.max);
    if editing {
        let place = value_place.expand2(vec2(t.space_4, -t.space_2));
        editor(app, ui, parameter, place);
    } else {
        let response = ui.interact(rect, ui.scope_id().with(("parameter", &parameter.name)), Sense::click());
        let value = short_value(parameter);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} {value}", parameter.name)));
        if response.hovered() {
            ui.painter().rect_filled(rect.shrink2(vec2(t.space_4, 0.0)), t.control_radius, t.hover);
        }
        let ink = if parameter.error.is_some() { t.error } else { t.text };
        let mut job = egui::text::LayoutJob::simple_singleline(value, mono.clone(), ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(value_place.width());
        let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
        let at = pos2(value_place.right() - galley.size().x, value_place.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, ink);
        torno_ui_registry::publish_target(&format!("parameter:{}", parameter.name), rect);
        let tip = parameter.error.clone().unwrap_or_else(|| parameter.expression.clone());
        use crate::ui_kit::BackingTooltipExt as _;
        if response.backing_on_hover_text(tip).clicked() {
            app.params_panel.editing =
                Some(Editing { name: parameter.name.clone(), text: parameter.expression.clone(), focused: false, refused: false });
        }
    }
    ui.painter().with_clip_rect(name_place).text(name_place.left_center(), Align2::LEFT_CENTER, &parameter.name, mono, t.text_dim);
}

/// The value without the zeros a fixed number of decimals leaves: `6 mm`, not `6.0000 mm`.
fn short_value(parameter: &Row) -> String {
    let Some(value) = parameter.value else { return show_value(parameter) };
    let digits = format!("{value:.4}");
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let digits = if digits == "-0" { "0" } else { digits };
    match parameter.unit.as_str() {
        "" => digits.to_owned(),
        "deg" => format!("{digits}°"),
        unit => format!("{digits} {unit}"),
    }
}

/// The value's expression in a field: Enter or a click elsewhere applies it, Escape gives it up,
/// and a refused one stays marked so it can be corrected.
fn editor(app: &mut SolveApp, ui: &mut egui::Ui, parameter: &Row, place: Rect) {
    let Some(mut editing) = app.params_panel.editing.take() else { return };
    let id = ui.scope_id().with(("parameter_editor", &parameter.name));
    let refused = editing.refused;
    let out = ui.put(place, |ui: &mut egui::Ui| crate::ui_kit::bounded_cell_editor(ui, id, &mut editing.text, "", refused, MAX_EXPRESSION));
    torno_ui_registry::publish_rect("parameter:editor", out.rect);
    if out.changed() {
        editing.refused = false;
    }
    if !editing.focused {
        out.request_focus();
        editing.focused = true;
        app.params_panel.editing = Some(editing);
        return;
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if escape {
        app.esc_handled = true;
        return;
    }
    if !enter && !out.lost_focus() {
        app.params_panel.editing = Some(editing);
        return;
    }
    let text = editing.text.trim();
    if text.is_empty() || text == parameter.expression.trim() {
        return;
    }
    if let Err(reason) = app.run_heavy("parameters.change", json!({"name": parameter.name, "expression": text})) {
        app.set_status(reason, true);
        // A click elsewhere has already left the field: only Enter keeps it open to correct.
        if enter {
            editing.refused = true;
            editing.focused = false;
            app.params_panel.editing = Some(editing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parameter(value: f64, unit: &str) -> Row {
        Row { value: Some(value), unit: unit.into(), ..Default::default() }
    }

    #[test]
    fn values_drop_the_zeros_a_fixed_number_of_decimals_leaves() {
        assert_eq!(short_value(&parameter(6.0, "mm")), "6 mm");
        assert_eq!(short_value(&parameter(12.5, "mm")), "12.5 mm");
        assert_eq!(short_value(&parameter(45.0, "deg")), "45°");
        assert_eq!(short_value(&parameter(-0.00001, "")), "0");
        assert_eq!(short_value(&parameter(100.0, "")), "100");
    }

    #[test]
    fn the_panel_lists_the_designs_own_parameters_and_leaves_with_them() {
        let mut h = crate::scenario::Harness::new();
        h.frames(2);
        assert!(!available(&h.app), "a blank design has none");
        h.app.run("parameters.add", json!({"name": "wall", "expression": "3 mm", "unit": "mm"})).unwrap();
        h.frames(3);
        assert!(available(&h.app));
        h.app.preferences.parameters_panel = false;
        h.frames(2);
        assert!(!available(&h.app), "turned off in Preferences");
    }
}
