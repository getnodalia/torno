// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme-declared options list, blur-cost meter, and validation/guard notices.

use std::collections::BTreeMap;

use egui::{Align, FontId, Layout, Rect, Role, Sense, Stroke, StrokeKind, TextWrapMode, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target, rect_of};

use super::marks::{settings_inline_note, side_by_side};
use crate::preferences_layout::{self, Entry, Plan, Width};
use crate::theme_files::{MAX_OPTIONS, OptionDef, OptionKind, OptionValue};
use crate::{
    BackingTooltipExt as _, ContentWidth, Segments, Slider, Text, dimension, dropdown_picked, row, section, segmented, settings_form, slider, text,
    text_button,
};

/// Choices above this count render as a dropdown instead of side-by-side compact segments.
const MOST_SIDE_BY_SIDE: usize = 5;
/// Number of vertical bars in the blur cost meter.
const BARS: usize = 5;
/// Blur radius increment represented by each lit bar.
const BLUR_PER_BAR: f32 = 8.0;

/// Localized strings supplied by the host for [`theme_options_list`].
pub struct ThemeOptionsText<'a> {
    pub count: fn(usize) -> String,
    pub more: fn(usize) -> String,
    pub reset: &'a str,
    pub blur_off: &'a str,
    pub blur_cost: &'a str,
}

/// One resolved theme option entry ready for rendering.
pub struct ThemeOptionRow<'a> {
    pub definition: &'a OptionDef,
    pub label: String,
    pub help: String,
    pub choices: Vec<String>,
    pub reason: Option<String>,
    pub blur: bool,
}

#[derive(Clone, Copy)]
struct Needs {
    label: f32,
    readout: f32,
    reason: f32,
    least: f32,
}

fn shortest_slider(t: &Tokens) -> f32 {
    2.0 * t.space_24 + t.space_8
}

fn switch_size(t: &Tokens) -> egui::Vec2 {
    vec2(t.space_24 + t.space_8, t.control_height)
}

fn meter_width(t: &Tokens) -> f32 {
    BARS as f32 * (t.space_4 + t.space_2) - t.space_2
}

fn meter_room(t: &Tokens, option: &ThemeOptionRow<'_>) -> f32 {
    if option.blur { meter_width(t) + t.space_8 } else { 0.0 }
}

fn between(t: &Tokens, members: &[usize]) -> f32 {
    t.space_8 * members.len().saturating_sub(1) as f32
}

fn families(options: &[ThemeOptionRow<'_>]) -> Vec<Vec<usize>> {
    let mut groups = Vec::new();
    for (root_idx, option) in options.iter().enumerate() {
        let is_root = option.definition.parent.as_deref().is_none_or(|parent_id| !options.iter().any(|o| o.definition.id == parent_id));
        if !is_root {
            continue;
        }
        let mut group = vec![root_idx];
        let mut cursor = 0;
        while let Some(&member_idx) = group.get(cursor) {
            if let Some(member) = options.get(member_idx) {
                let member_id = member.definition.id.as_str();
                for (candidate_idx, candidate) in options.iter().enumerate() {
                    if candidate.definition.parent.as_deref() == Some(member_id) && !group.contains(&candidate_idx) {
                        group.push(candidate_idx);
                    }
                }
            }
            cursor += 1;
        }
        groups.push(group);
    }
    groups
}

fn measure_option(ui: &Ui, option: &ThemeOptionRow<'_>, value: Option<&OptionValue>, says: &ThemeOptionsText<'_>) -> Needs {
    let t = Tokens::get();
    let label = ContentWidth::label(ui, &option.label) + t.space_4;
    let readout = match &option.definition.kind {
        OptionKind::Range { default, min, max, step, unit } => {
            let now = match value {
                Some(OptionValue::Num(v)) => *v,
                _ => *default,
            };
            let suffix = unit.as_deref().unwrap_or_default();
            let candidates = [*min, *max, *default, now, (*min + *step).min(*max), (*max - *step).max(*min)];
            let mut widest = candidates.into_iter().map(|v| ContentWidth::label(ui, &format!("{v}{suffix}"))).fold(0.0_f32, f32::max);
            if option.blur {
                widest = widest.max(ContentWidth::label(ui, says.blur_off));
            }
            widest
        }
        OptionKind::Bool { .. } | OptionKind::Choice { .. } => 0.0,
    };
    let control = match &option.definition.kind {
        OptionKind::Bool { .. } => switch_size(&t).x,
        OptionKind::Range { .. } => shortest_slider(&t) + t.space_8 + readout + meter_room(&t, option),
        OptionKind::Choice { values, .. } => {
            if values.len() > MOST_SIDE_BY_SIDE {
                let names: Vec<&str> = option.choices.iter().map(String::as_str).collect();
                ContentWidth::dropdown(ui, &names).min(t.form_label_width + t.space_24)
            } else {
                side_by_side(ui, &option.choices)
            }
        }
    };
    let reason = option
        .reason
        .as_deref()
        .map_or(0.0, |r| ui.painter().layout_no_wrap(r.to_owned(), FontId::proportional(t.font_body), t.form_dim).size().x.ceil() + t.space_8);
    let least = label + t.space_14 + control + reason;
    Needs { label, readout, reason, least }
}

fn is_active(options: &[ThemeOptionRow<'_>], values: &BTreeMap<String, OptionValue>, option: &ThemeOptionRow<'_>) -> bool {
    let mut current = option;
    for _ in 0..=MAX_OPTIONS {
        if current.reason.is_some() {
            return false;
        }
        let Some(parent_id) = current.definition.parent.as_deref() else {
            return true;
        };
        let Some(parent) = options.iter().find(|o| o.definition.id == parent_id) else {
            return false;
        };
        if values.get(parent_id) != Some(&OptionValue::Bool(true)) {
            return false;
        }
        current = parent;
    }
    false
}

/// Converts a blur radius into `0..=5` lit bars; hostile/non-positive values return `0`.
pub(crate) fn blur_bars(radius: f32) -> usize {
    if radius.is_finite() && radius > 0.0 { ((radius / BLUR_PER_BAR).ceil() as usize).clamp(1, BARS) } else { 0 }
}

fn blur_meter(ui: &mut Ui, radius: f32, tip: &str) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(meter_width(&t), t.control_height), Sense::hover());
    let lit = blur_bars(radius);
    if lit == 0 {
        let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), t.space_2));
        ui.painter().rect_filled(bar, t.radius_sm, t.form_dim);
    } else {
        let heights = [t.space_4, t.space_6, t.space_8, t.space_8 + t.space_3, t.space_14];
        let stride = t.space_4 + t.space_2;
        let bottom = rect.center().y + t.space_8;
        for (index, height) in heights.into_iter().enumerate() {
            let x = rect.left() + index as f32 * stride;
            let bar = Rect::from_min_max(pos2(x, bottom - height), pos2(x + t.space_4, bottom));
            let fill = if index < lit { t.form_primary } else { t.dialog_rule };
            ui.painter().rect_filled(bar, t.radius_sm, fill);
        }
    }
    publish_rect("prefs:blur_cost", rect);
    response.backing_on_hover_text(tip);
}

fn switch(ui: &mut Ui, label: &str, on: &mut bool) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(switch_size(&t), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), t.space_16 + t.space_2));
    let track_fill = if *on { t.form_primary_fill } else { t.control_border };
    ui.painter().rect_filled(track, t.radius_xl, track_fill);

    let knob_x = if *on { track.right() - (t.space_8 + t.space_2) } else { track.left() + (t.space_8 + t.space_2) };
    let knob_fill = if *on { t.on_accent } else { t.form_ink };
    ui.painter().circle_filled(pos2(knob_x, track.center().y), t.space_6, knob_fill);

    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
    }

    let enabled = ui.is_enabled();
    let state = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, state, label));
    publish_target(&format!("prefs:theme_option_switch:{label}"), rect);
}

struct OptionsView<'a> {
    options: &'a [ThemeOptionRow<'a>],
    values: &'a mut BTreeMap<String, OptionValue>,
    says: &'a ThemeOptionsText<'a>,
    needs: Vec<Needs>,
    groups: Vec<Vec<usize>>,
    entries: Vec<Entry>,
    section_labels: bool,
}

impl OptionsView<'_> {
    fn rows(&mut self, ui: &mut Ui, plan_rows: &[Vec<usize>]) {
        let t = Tokens::get();
        let gap = t.space_16;
        let mut last: Option<&str> = None;

        for row_cells in plan_rows {
            let section_title = row_cells.iter().find_map(|&cell_idx| {
                self.groups
                    .get(cell_idx)
                    .and_then(|members| members.iter().find_map(|&opt_idx| self.options.get(opt_idx)?.definition.section.as_deref()))
            });
            if self.section_labels && section_title != last {
                if let Some(title) = section_title {
                    text(ui, title, Text::Hint("theme_option_section"));
                }
                last = section_title;
            }

            let whole = dimension(ui.available_width());
            let half = ((whole - gap) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &cell_idx in row_cells {
                    let Some(entry) = self.entries.get(cell_idx) else {
                        continue;
                    };
                    let alone = entry.width == Width::Wide || entry.minimum > half;
                    self.cell(ui, cell_idx, if alone { whole } else { half });
                }
            });
        }
    }

    fn cell(&mut self, ui: &mut Ui, cell_idx: usize, width: f32) {
        let t = Tokens::get();
        let Some(entry) = self.entries.get(cell_idx) else {
            return;
        };
        let Some(members) = self.groups.get(cell_idx) else {
            return;
        };
        let stacked = entry.minimum > width;
        let shared = (width - between(&t, members)).max(0.0);
        let total_least: f32 = members.iter().filter_map(|&idx| self.needs.get(idx).map(|n| n.least)).sum();
        let alone = members.len() == 1;
        let members_copy = members.clone();

        let drawn = ui.allocate_ui_with_layout(vec2(width, t.control_height), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            let inner_layout = if stacked { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Center) };
            ui.with_layout(inner_layout, |ui| {
                ui.spacing_mut().item_spacing.x = t.space_8;
                for opt_idx in &members_copy {
                    let Some(needs) = self.needs.get(*opt_idx).copied() else {
                        continue;
                    };
                    let room = if stacked { width } else { shared * needs.least / total_least.max(1.0) };
                    ui.allocate_ui_with_layout(vec2(room, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                        self.option(ui, *opt_idx, needs, alone);
                    });
                }
            });
        });

        if let Some(&first_idx) = members_copy.first()
            && let Some(first) = self.options.get(first_idx)
        {
            publish_rect(&format!("prefs:theme_option_cell:{}", first.definition.id), drawn.response.rect);
        }
    }

    fn option(&mut self, ui: &mut Ui, opt_idx: usize, needs: Needs, alone: bool) {
        let t = Tokens::get();
        let Some(option) = self.options.get(opt_idx) else {
            return;
        };
        let active = is_active(self.options, self.values, option);
        let id = option.definition.id.as_str();
        let before = self.values.get(id).cloned().unwrap_or_else(|| option.definition.default_value());
        let mut value = before.clone();

        let slot_width = (ui.available_width() - needs.reason).max(0.0);
        let drawn = ui
            .allocate_ui_with_layout(vec2(slot_width, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                ui.push_id(id, |ui| {
                    ui.add_enabled_ui(active, |ui| {
                        settings_form(ui, needs.label, |ui| {
                            row(ui, &option.label, |ui| {
                                render_control(ui, option, needs, alone, &mut value, self.says);
                            });
                        });
                    });
                });
            })
            .response;

        drawn.clone().backing_on_hover_text(&option.help);
        publish_target(&format!("prefs:theme_option:{id}"), drawn.rect);

        if let Some(reason) = &option.reason {
            let note = ui.horizontal(|ui| settings_inline_note(ui, reason));
            publish_rect(&format!("prefs:theme_option_reason:{id}"), note.response.rect);
        }

        if active && value != before {
            self.values.insert(id.to_owned(), value);
        }
    }
}

fn render_control(ui: &mut Ui, option: &ThemeOptionRow<'_>, needs: Needs, alone: bool, value: &mut OptionValue, says: &ThemeOptionsText<'_>) {
    let t = Tokens::get();
    match (&option.definition.kind, value) {
        (OptionKind::Bool { .. }, OptionValue::Bool(on)) => {
            switch(ui, &option.label, on);
        }
        (OptionKind::Range { min, max, step, unit, .. }, OptionValue::Num(num)) => {
            let room = dimension(ui.available_width() - needs.readout - t.space_8 - meter_room(&t, option));
            let width = if alone { room } else { room.min(t.form_label_width.max(shortest_slider(&t))) };
            ui.allocate_ui_with_layout(vec2(width, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                slider(
                    ui,
                    num,
                    *min..=*max,
                    Slider { step: Some(f64::from(*step)), show_value: false, off_endpoint: option.blur, ..Default::default() },
                );
            });
            let readout_text =
                if option.blur && *num == 0.0 { says.blur_off.to_owned() } else { format!("{num}{}", unit.as_deref().unwrap_or_default()) };
            let readout = ui.allocate_ui_with_layout(vec2(needs.readout, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                text(ui, &readout_text, Text::Inline);
            });
            publish_rect(&format!("prefs:theme_option_readout:{}", option.definition.id), readout.response.rect);
            if option.blur {
                blur_meter(ui, *num, says.blur_cost);
            }
        }
        (OptionKind::Choice { values, .. }, OptionValue::Choice(chosen)) => {
            let mut index = values.iter().position(|c| c.id == *chosen).unwrap_or(0);
            let names: Vec<&str> = option.choices.iter().map(String::as_str).collect();
            let picked = if values.len() > MOST_SIDE_BY_SIDE {
                dropdown_picked(ui, &option.definition.id, &mut index, &names)
            } else {
                segmented(ui, &mut index, &names, Segments { compact: true, ..Default::default() })
            };
            if picked && let Some(choice) = values.get(index) {
                choice.id.clone_into(chosen);
            }
        }
        _ => {}
    }
}

/// Renders a theme's declared options (with family grouping, responsive packing, "More" fold, and reset).
/// Returns `true` if the reset button was clicked.
pub fn theme_options_list(
    ui: &mut Ui,
    theme_id: &str,
    name: &str,
    options: &[ThemeOptionRow<'_>],
    values: &mut BTreeMap<String, OptionValue>,
    says: &ThemeOptionsText<'_>,
) -> bool {
    let _as_written = torno_ui_text::resolved_labels();
    if options.is_empty() {
        return false;
    }

    let t = Tokens::get();
    let needs: Vec<Needs> = options.iter().map(|opt| measure_option(ui, opt, values.get(&opt.definition.id), says)).collect();
    let groups = families(options);
    let entries: Vec<Entry> = groups
        .iter()
        .map(|members| {
            let is_wide = members.iter().any(|&idx| {
                let Some(opt) = options.get(idx) else {
                    return false;
                };
                match &opt.definition.kind {
                    OptionKind::Choice { values, .. } => preferences_layout::choice_width(values.len()) == Width::Wide,
                    OptionKind::Bool { .. } | OptionKind::Range { .. } => opt.blur && members.len() == 1,
                }
            });
            let width = if is_wide {
                Width::Wide
            } else if members.len() > 1 {
                Width::Composite
            } else {
                Width::Narrow
            };
            let minimum = members.iter().filter_map(|&idx| needs.get(idx).map(|n| n.least)).sum::<f32>() + between(&t, members);
            let advanced = members.iter().any(|&idx| options.get(idx).is_some_and(|o| o.definition.advanced));
            Entry { width, advanced, minimum }
        })
        .collect();
    let plan: Plan = preferences_layout::layout(&entries, dimension(ui.available_width()) - t.space_16);

    let has_overrides = options.iter().any(|opt| values.get(&opt.definition.id).is_some_and(|v| *v != opt.definition.default_value()));
    let line = ui.horizontal_wrapped(|ui| {
        text(ui, name, Text::Inline);
        settings_inline_note(ui, &(says.count)(options.len()));
        if has_overrides {
            let reset = text_button(ui, says.reset, true);
            publish_target("prefs:theme_options_reset", reset.rect);
            reset.clicked()
        } else {
            false
        }
    });
    publish_rect("prefs:theme_options_header", line.response.rect);

    let mut view = OptionsView { options, values, says, needs, groups, entries, section_labels: plan.section_labels };
    ui.push_id(("theme options", theme_id), |ui| {
        view.rows(ui, &plan.rows);
        if plan.more_count > 0 {
            let title = (says.more)(plan.more_count);
            section(ui, "more", &title, false, |ui| {
                view.rows(ui, &plan.more);
            });
            if let Some(heading) = rect_of(&format!("dialog:section:{title}")) {
                publish_target("prefs:theme_options_more", heading);
            }
        }
    });

    line.inner
}

/// Renders an inline/stacked validation or guard notice with optional Undo and Dismiss actions.
/// Returns `(undo_clicked, dismiss_clicked)`.
pub fn theme_option_notice(ui: &mut Ui, id: &str, message: &str, dismiss_label: &str, can_undo: bool) -> (bool, bool) {
    let t = Tokens::get();
    let undo = can_undo.then(|| torno_ui_text::tr("ui.undo"));
    let notice = ui.push_id(("theme notice", id, message), |ui| {
        let width = dimension(ui.available_width());
        let theirs = undo.map_or(0.0, |label| ContentWidth::button(ui, label) + t.space_8) + ContentWidth::button(ui, dismiss_label) + t.space_8;
        let words = ui.painter().layout_no_wrap(message.to_owned(), FontId::proportional(t.font_body), t.form_dim).size().x;

        let draw_actions = |ui: &mut Ui| -> (bool, bool) {
            let undo_clicked = if let Some(label) = undo {
                let btn = text_button(ui, label, true);
                publish_target("prefs:theme_notice_undo:guard", btn.rect);
                btn.clicked()
            } else {
                false
            };
            let dismiss = text_button(ui, dismiss_label, true);
            publish_target(&format!("prefs:theme_notice_dismiss:{id}"), dismiss.rect);
            (undo_clicked, dismiss.clicked())
        };

        if width >= theirs + words.min(t.form_label_width) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = t.space_8;
                let left = dimension(width - theirs);
                ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down_justified(Align::Min), |ui| {
                    ui.set_width(left);
                    text(ui, message, Text::Hint(id));
                });
                draw_actions(ui)
            })
            .inner
        } else {
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                text(ui, message, Text::Hint(id));
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_max_width(width);
                    ui.horizontal_wrapped(draw_actions).inner
                })
                .inner
            })
            .inner
        }
    });
    publish_rect(&format!("prefs:theme_notice:{id}"), notice.response.rect);
    notice.inner
}

#[cfg(test)]
mod tests {
    use super::blur_bars;

    #[test]
    fn blur_bars_handles_boundaries_and_hostile_values() {
        for (radius, expected) in
            [(0.0, 0), (-4.0, 0), (f32::NAN, 0), (f32::INFINITY, 0), (0.5, 1), (8.0, 1), (9.0, 2), (18.0, 3), (33.0, 5), (60.0, 5)]
        {
            assert_eq!(blur_bars(radius), expected, "radius={radius}");
        }
    }
}
