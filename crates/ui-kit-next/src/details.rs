// SPDX-License-Identifier: MIT OR Apache-2.0
//! Viewport status details card: live settings, color/pattern legend, findings table, readout, and actions.

use egui::{Align, Color32, FontId, Label, Layout, RichText, ScrollArea, Sense, TextStyle, Ui, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};

use crate::{BackingTooltipExt as _, Button, Column, Segments, actions, checks, details_focus, fields, form, icons, segments, table, type_face};

const FEW: usize = 6;
const AXES: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Typed editable value of a [`DetailSetting`].
#[derive(Clone, Debug, PartialEq)]
pub enum DetailValue {
    Number { value: f64, min: f64, max: f64, suffix: String },
    Length { value: f64, units: String, decimals: u8 },
    Angle(f64),
    Slider { value: f64, min: f64, max: f64 },
    Axis { value: [f64; 3], current: String },
    Check(bool),
    Choice { selected: usize, options: Vec<String> },
}

/// One live setting row in [`Details`].
pub struct DetailSetting {
    pub id: String,
    pub label: String,
    pub value: DetailValue,
    pub enabled: bool,
}

/// One color/pattern legend row in [`Details`].
pub struct DetailKey {
    pub colour: Color32,
    pub pattern: bool,
    pub label: String,
    pub value: String,
    pub numeric: bool,
    pub pattern_colour: Option<Color32>,
}

/// One finding row with optional warning glyph and target-fit button.
pub struct DetailFinding {
    pub id: String,
    pub label: String,
    pub value: String,
    pub warning: bool,
    pub target: bool,
}

/// Plain-data description of a details card's contents.
#[derive(Default)]
pub struct Details {
    pub caption: Option<String>,
    pub settings: Vec<DetailSetting>,
    pub key: Vec<DetailKey>,
    pub findings_title: String,
    pub findings_count: Option<String>,
    pub findings: Vec<DetailFinding>,
    pub readout: Vec<(String, String)>,
    pub actions: Vec<(String, String)>,
}

/// User interaction emitted by [`details`].
#[derive(Debug, PartialEq)]
pub enum DetailEvent {
    Change(String, DetailValue),
    Target(String),
    Action(String),
}

fn heading(ui: &mut Ui, label: &str, value: Option<&str>) {
    let t = Tokens::get();
    form::divider(ui, label);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(type_face::semibold(t.font_small)).color(t.text_dim));
        if let Some(val) = value {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(val).monospace().size(t.font_small).color(t.text_dim));
            });
        }
    });
}

fn show_settings(ui: &mut Ui, settings: &[DetailSetting], focus: Option<&str>, events: &mut Vec<DetailEvent>) {
    if settings.is_empty() {
        return;
    }
    let t = Tokens::get();
    heading(ui, torno_ui_text::tr("ui.details_settings"), None);
    form::settings_form(ui, t.form_label_width, |ui| {
        for setting in settings {
            ui.push_id(&setting.id, |ui| {
                let focused = focus == Some(setting.id.as_str());
                let mut value = setting.value.clone();
                form::row(ui, &setting.label, |ui| {
                    ui.add_enabled_ui(setting.enabled, |ui| {
                        ui.style_mut().drag_value_text_style = TextStyle::Monospace;
                        let field_resp = match &mut value {
                            DetailValue::Number { value, min, max, suffix } => Some(fields::number_field(ui, value, *min..=*max, 0.01, suffix)),
                            DetailValue::Length { value, units, decimals } => Some(fields::length_field(ui, value, units, *decimals)),
                            DetailValue::Angle(value) => Some(fields::angle_field(ui, value)),
                            DetailValue::Slider { value, min, max } => Some(fields::slider(ui, value, *min..=*max, Default::default())),
                            DetailValue::Check(value) => Some(checks::checkbox(ui, "", value)),
                            DetailValue::Choice { selected, options } => {
                                let current = options.get(*selected).cloned().unwrap_or_default();
                                let list = fields::dropdown_menu(ui, &setting.id, &current, |ui| {
                                    for (index, option) in options.iter().enumerate() {
                                        let resp = ui.selectable_value(selected, index, option);
                                        details_focus::control(ui, resp.id);
                                    }
                                });
                                details_focus::popup(ui.ctx(), &list);
                                Some(list)
                            }
                            DetailValue::Axis { value, .. } => {
                                let axis = AXES.iter().position(|a| a == value);
                                for index in 0..3 {
                                    details_focus::control(ui, ui.make_persistent_id(("segment", index)));
                                }
                                let mut selected = axis.unwrap_or(usize::MAX);
                                let changed = segments::segmented(
                                    ui,
                                    &mut selected,
                                    &["X", "Y", "Z"],
                                    Segments {
                                        focus: (focused && ui.is_visible()).then_some(axis.unwrap_or(0)),
                                        compact: true,
                                        ..Default::default()
                                    },
                                );
                                if changed && let Some(chosen) = AXES.get(selected) {
                                    *value = *chosen;
                                }
                                None
                            }
                        };
                        if let Some(field) = field_resp {
                            publish_target(&format!("details:field:{}", setting.id), field.rect);
                            details_focus::field(ui, &field, focused);
                        }
                    });
                });
                if let DetailValue::Axis { value: axis_val, current } = &value
                    && !AXES.contains(axis_val)
                {
                    let resp = ui.add(Label::new(RichText::new(current).monospace()).wrap()).backing_on_hover_text(current);
                    publish_target(&format!("details:current:{}", setting.id), resp.rect);
                }
                if value != setting.value {
                    events.push(DetailEvent::Change(setting.id.clone(), value));
                }
            });
        }
    });
}

fn show_key(ui: &mut Ui, rows: &[DetailKey]) {
    if rows.is_empty() {
        return;
    }
    let t = Tokens::get();
    heading(ui, torno_ui_text::tr("ui.details_key"), None);
    for row in rows {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(t.space_12, t.space_12), Sense::hover());
            ui.painter().rect_filled(rect, t.radius_sm, row.colour);
            if row.pattern {
                let clipped = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let stroke = t.primary_border(row.pattern_colour.unwrap_or(t.text));
                let side = rect.height();
                for stripe in -2_i8..=2 {
                    let x = rect.left() + f32::from(stripe) * t.space_4;
                    clipped.line_segment([pos2(x, rect.bottom()), pos2(x + side, rect.top())], stroke);
                }
            }
            let label = if row.numeric { RichText::new(&row.label).monospace() } else { RichText::new(&row.label) };
            ui.label(label);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&row.value).monospace());
            });
        });
    }
}

fn few_rows(ui: &mut Ui, salt: (&str, &str), published: &str, count: usize, add: impl FnOnce(&mut Ui, usize)) {
    let key = ui.make_persistent_id(salt);
    let all = count <= FEW || ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let shown = if all { count } else { FEW };
    add(ui, shown);
    publish_count(published, shown as f64);
    if !all {
        let more = actions::button(ui, torno_ui_text::format("ui.details_show_all", &[("count", &count.to_string())]), Button::Ghost);
        details_focus::control(ui, more.id);
        publish_target("details:show_all", more.rect);
        if more.clicked() {
            ui.data_mut(|d| d.insert_temp(key, true));
        }
    }
}

fn show_findings(ui: &mut Ui, id: &str, title: &str, count: Option<&str>, findings: &[DetailFinding], events: &mut Vec<DetailEvent>) {
    let t = Tokens::get();
    heading(ui, title, count);
    let columns = [Column::new("", 1.0).flex(), Column::new("", 1.0).flex(), Column::new("", 0.0).icon_only()];
    few_rows(ui, (id, "findings"), "details:findings_visible", findings.len(), |ui, shown| {
        table::table_custom(ui, id, &columns, "", |ui, tbl| {
            for finding in findings.iter().take(shown) {
                tbl.row(ui, &finding.id, false, |row| {
                    row.cell(|ui| {
                        if finding.warning {
                            let (icon, _) = ui.allocate_exact_size(vec2(t.space_16, t.space_16), Sense::hover());
                            icons::paint_icon(ui.painter(), icon, "warning", 1.0);
                        }
                        ui.label(&finding.label).backing_on_hover_text(&finding.label);
                    });
                    row.cell(|ui| {
                        ui.label(RichText::new(&finding.value).monospace().size(t.font_small)).backing_on_hover_text(&finding.value);
                    });
                    row.cell(|ui| {
                        if finding.target {
                            let (rect, _) = ui.allocate_exact_size(vec2(t.control_height, t.control_height), Sense::hover());
                            let btn =
                                ui.push_id(&finding.id, |ui| actions::icon_button_at(ui, rect, "fit", torno_ui_text::tr("ui.details_target"))).inner;
                            details_focus::control(ui, btn.id);
                            publish_target(&format!("details:target:{}", finding.id), btn.rect);
                            if btn.clicked() {
                                events.push(DetailEvent::Target(finding.id.clone()));
                            }
                        }
                    });
                });
            }
        });
    });
}

fn show_readout(ui: &mut Ui, id: &str, values: &[(String, String)]) {
    let t = Tokens::get();
    heading(ui, torno_ui_text::tr("ui.details_readout"), None);
    let columns = [Column::new("", 1.0).flex(), Column::new("", 1.0).flex()];
    few_rows(ui, (id, "readout"), "details:readout_visible", values.len(), |ui, shown| {
        table::table_custom(ui, id, &columns, "", |ui, tbl| {
            for (index, (label, value)) in values.iter().take(shown).enumerate() {
                tbl.row(ui, &index.to_string(), false, |row| {
                    row.cell(|ui| {
                        ui.label(label);
                    });
                    row.cell(|ui| {
                        ui.label(RichText::new(value).font(FontId::monospace(t.font_label)));
                    });
                });
            }
        });
    });
}

fn show_actions(ui: &mut Ui, items: &[(String, String)], events: &mut Vec<DetailEvent>) {
    if items.is_empty() {
        return;
    }
    form::divider(ui, "details_actions");
    let row = ui.horizontal(|ui| {
        for (id, label) in items.iter().take(2) {
            let btn = actions::text_button(ui, label, true);
            details_focus::control(ui, btn.id);
            publish_target(&format!("details:action:{id}"), btn.rect);
            if btn.clicked() {
                events.push(DetailEvent::Action(id.clone()));
            }
        }
    });
    publish_rect("details:actions", row.response.rect);
}

/// Renders a bounded, scrollable viewport details card and returns any emitted user events.
pub fn details(ui: &mut Ui, id: &str, description: &Details, max_height: f32, focus: Option<&str>) -> Vec<DetailEvent> {
    details_focus::begin(ui.ctx());
    let t = Tokens::get();
    let extra = if description.findings.is_empty() { 0.0 } else { 2.0 * t.space_24 };
    ui.set_width(ui.available_width().min(t.form_card_width + extra));
    ui.set_max_height(max_height);

    let mut events = Vec::new();
    form::scope(ui, |ui| {
        let mut taken = t.space_24;
        if let Some(caption) = &description.caption {
            let cap = ui.add(Label::new(RichText::new(caption).size(t.font_label).color(t.text_dim)).wrap());
            taken += cap.rect.height() + t.space_8;
            publish_rect("details:caption", cap.rect);
        }
        if !description.actions.is_empty() {
            taken += t.control_height + t.space_16;
        }

        let body = ScrollArea::vertical()
            .id_salt(("details", id))
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .max_height((max_height - taken).max(0.0))
            .show(ui, |ui| {
                show_settings(ui, &description.settings, focus, &mut events);
                show_key(ui, &description.key);
                if !description.findings.is_empty() {
                    show_findings(ui, id, &description.findings_title, description.findings_count.as_deref(), &description.findings, &mut events);
                } else if !description.readout.is_empty() {
                    show_readout(ui, id, &description.readout);
                }
            });
        publish_rect("details:body", body.inner_rect);
        show_actions(ui, &description.actions, &mut events);
    });
    events
}
