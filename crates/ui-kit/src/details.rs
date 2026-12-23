//! What is known about something that is on over the model: its settings, what its colors mean,
//! what was found and what was measured. The owner describes it and does what is asked.
mod focus;

pub use focus::{details_control_owns_focus, details_field_owned_escape, details_field_owns_focus, dismiss_details_popups};

use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, Button, Column, Segments, icons};
use egui::{Align, Color32, FontId, Label, Layout, Rect, Response, RichText, ScrollArea, Sense, TextStyle, Ui, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};
use torno_ui_text::{format as text, tr};

/// How many rows of a list are shown until all of them are asked for.
const FEW: usize = 6;
const AXES: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The value of a setting, which tells its control.
#[derive(Clone, Debug, PartialEq)]
pub enum DetailValue {
    Number {
        value: f64,
        min: f64,
        max: f64,
        suffix: String,
    },
    Length {
        value: f64,
        units: String,
        decimals: u8,
    },
    /// In degrees.
    Angle(f64),
    Slider {
        value: f64,
        min: f64,
        max: f64,
    },
    /// A direction. One that is not an axis shows as `current`, in words.
    Axis {
        value: [f64; 3],
        current: String,
    },
    Check(bool),
    Choice {
        selected: usize,
        options: Vec<String>,
    },
}

pub struct DetailSetting {
    pub id: String,
    pub label: String,
    pub value: DetailValue,
    pub enabled: bool,
}

/// What a color on the model means.
pub struct DetailKey {
    pub colour: Color32,
    /// Whether the model has stripes over the color, for who does not tell colors apart.
    pub pattern: bool,
    pub label: String,
    pub value: String,
    /// Whether the label is a number.
    pub numeric: bool,
    pub pattern_colour: Option<Color32>,
}

/// Something that was found.
pub struct DetailFinding {
    pub id: String,
    pub label: String,
    pub value: String,
    pub warning: bool,
    /// Whether the view can go to it.
    pub target: bool,
}

/// All there is to show. What is empty is left out.
#[derive(Default)]
pub struct Details {
    pub caption: Option<String>,
    pub settings: Vec<DetailSetting>,
    pub key: Vec<DetailKey>,
    pub findings_title: String,
    pub findings_count: Option<String>,
    pub findings: Vec<DetailFinding>,
    /// Shown when there are no findings.
    pub readout: Vec<(String, String)>,
    /// The id and the label of each button at the foot. There is room for two.
    pub actions: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
pub enum DetailEvent {
    Change(String, DetailValue),
    Target(String),
    Action(String),
}

fn code(words: &str) -> RichText {
    RichText::new(words).monospace()
}

/// The name of a part, under a line, with `value` at its end.
fn heading(ui: &mut Ui, label: &str, value: Option<&str>) {
    let t = Tokens::get();
    crate::divider(ui, label);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semibold(t.font_small)).color(t.text_dim));
        if let Some(value) = value {
            at_end(ui, code(value).size(t.font_small).color(t.text_dim));
        }
    });
}

fn at_end(ui: &mut Ui, words: RichText) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(words));
}

/// The settings, the key and what was found, between a caption and buttons that stay in place.
/// All of it takes at most `max_height`. `focus` is the setting that takes the keyboard.
pub fn details(ui: &mut Ui, id: &str, description: &Details, max_height: f32, focus: Option<&str>) -> Vec<DetailEvent> {
    let t = Tokens::get();
    focus::begin(ui.ctx());
    let extra = if description.findings.is_empty() { 0.0 } else { 2.0 * t.space_24 };
    ui.set_width(ui.available_width().min(t.form_card_width + extra));
    // An area gives as much room as it took in the last frame. What grew since then needs more.
    ui.set_max_height(max_height);
    let mut events = Vec::new();
    crate::scope(ui, |ui| {
        let mut taken = t.space_24;
        if let Some(caption) = &description.caption {
            let words = RichText::new(caption).size(t.font_label).color(t.text_dim);
            let caption = ui.add(Label::new(words).wrap()).rect;
            taken += caption.height() + t.space_8;
            publish_rect("details:caption", caption);
        }
        if !description.actions.is_empty() {
            taken += t.control_height + t.space_16;
        }
        let body = ScrollArea::vertical().id_salt(("details", id)).min_scrolled_height(0.0).auto_shrink([false, true]);
        let body = body.max_height((max_height - taken).max(0.0)).show(ui, |ui| {
            settings(ui, &description.settings, focus, &mut events);
            key(ui, &description.key);
            if !description.findings.is_empty() {
                findings(ui, id, description, &mut events);
            } else if !description.readout.is_empty() {
                readout(ui, id, &description.readout);
            }
        });
        publish_rect("details:body", body.inner_rect);
        actions(ui, &description.actions, &mut events);
    });
    events
}

fn settings(ui: &mut Ui, settings: &[DetailSetting], focus: Option<&str>, events: &mut Vec<DetailEvent>) {
    if settings.is_empty() {
        return;
    }
    heading(ui, tr("ui.details_settings"), None);
    crate::settings_form(ui, Tokens::get().form_label_width, |ui| {
        for setting in settings {
            let focused = focus == Some(setting.id.as_str());
            events.extend(ui.push_id(&setting.id, |ui| setting_row(ui, setting, focused)).inner);
        }
    });
}

fn setting_row(ui: &mut Ui, setting: &DetailSetting, focus: bool) -> Option<DetailEvent> {
    let mut value = setting.value.clone();
    crate::row(ui, &setting.label, |ui| {
        ui.add_enabled_ui(setting.enabled, |ui| {
            ui.style_mut().drag_value_text_style = TextStyle::Monospace;
            if let Some(field) = control(ui, &setting.id, &mut value, focus) {
                publish_target(&format!("details:field:{}", setting.id), field.rect);
                focus::field(ui, &field, focus);
            }
        });
    });
    if let DetailValue::Axis { value, current } = &value
        && !AXES.contains(value)
    {
        let current = ui.add(Label::new(code(current)).wrap()).backing_on_hover_text(current);
        publish_target(&format!("details:current:{}", setting.id), current.rect);
    }
    (value != setting.value).then(|| DetailEvent::Change(setting.id.clone(), value))
}

/// The control of `value`. An axis has three and gives none: they take the keyboard themselves.
fn control(ui: &mut Ui, id: &str, value: &mut DetailValue, focus: bool) -> Option<Response> {
    Some(match value {
        DetailValue::Number { value, min, max, suffix } => crate::number_field(ui, value, *min..=*max, 0.01, suffix),
        DetailValue::Length { value, units, decimals } => crate::length_field(ui, value, units, *decimals),
        DetailValue::Angle(value) => crate::angle_field(ui, value),
        DetailValue::Slider { value, min, max } => crate::slider(ui, value, *min..=*max, Default::default()),
        DetailValue::Check(value) => crate::checkbox(ui, "", value),
        DetailValue::Choice { selected, options } => {
            let current = options.get(*selected).cloned().unwrap_or_default();
            let list = crate::dropdown_menu(ui, id, &current, |ui| {
                for (index, option) in options.iter().enumerate() {
                    let option = ui.selectable_value(selected, index, option);
                    focus::control(ui, option.id);
                }
            });
            focus::popup(ui.ctx(), &list);
            list
        }
        DetailValue::Axis { value, .. } => {
            let axis = AXES.iter().position(|axis| axis == value);
            for index in 0..AXES.len() {
                focus::control(ui, ui.make_persistent_id(("segment", index)));
            }
            let segments = Segments { focus: (focus && ui.is_visible()).then_some(axis.unwrap_or(0)), compact: true, ..Default::default() };
            let mut selected = axis.unwrap_or(usize::MAX);
            if crate::segmented(ui, &mut selected, &["X", "Y", "Z"], segments)
                && let Some(axis) = AXES.get(selected)
            {
                *value = *axis;
            }
            return None;
        }
    })
}

fn key(ui: &mut Ui, rows: &[DetailKey]) {
    if rows.is_empty() {
        return;
    }
    heading(ui, tr("ui.details_key"), None);
    for row in rows {
        ui.horizontal(|ui| {
            swatch(ui, row);
            ui.label(if row.numeric { code(&row.label) } else { RichText::new(&row.label) });
            at_end(ui, code(&row.value));
        });
    }
}

/// The color of a row, with the stripes it has on the model.
fn swatch(ui: &mut Ui, row: &DetailKey) {
    let t = Tokens::get();
    let side = t.space_12;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_sm, row.colour);
    if !row.pattern {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let line = t.primary_border(row.pattern_colour.unwrap_or(t.text));
    for stripe in -2_i8..=2 {
        let x = rect.left() + f32::from(stripe) * t.space_4;
        painter.line_segment([pos2(x, rect.bottom()), pos2(x + side, rect.top())], line);
    }
}

/// The rows of a list of `count`, few of them until all are asked for. `rows` gets how many to
/// draw. `name` tells the list from others and `published` is the name of its count.
fn few_rows(ui: &mut Ui, name: impl egui::AsIdSalt, published: &str, count: usize, rows: impl FnOnce(&mut Ui, usize)) {
    let key = ui.make_persistent_id(name);
    let all = count <= FEW || ui.data(|data| data.get_temp::<bool>(key)).unwrap_or(false);
    let shown = if all { count } else { FEW };
    rows(ui, shown);
    publish_count(published, shown as f64);
    if all {
        return;
    }
    let more = crate::button(ui, text("ui.details_show_all", &[("count", &count.to_string())]), Button::Ghost);
    focus::control(ui, more.id);
    publish_target("details:show_all", more.rect);
    if more.clicked() {
        ui.data_mut(|data| data.insert_temp(key, true));
    }
}

fn findings(ui: &mut Ui, id: &str, description: &Details, events: &mut Vec<DetailEvent>) {
    let t = Tokens::get();
    heading(ui, &description.findings_title, description.findings_count.as_deref());
    let columns = [Column::new("", 1.0).flex(), Column::new("", 1.0).flex(), Column::new("", 0.0).icon_only()];
    few_rows(ui, (id, "findings"), "details:findings_visible", description.findings.len(), |ui, shown| {
        crate::table_custom(ui, id, &columns, "", |ui, table| {
            for finding in description.findings.iter().take(shown) {
                table.row(ui, &finding.id, false, |row| {
                    row.cell(|ui| {
                        if finding.warning {
                            let (icon, _) = ui.allocate_exact_size(vec2(t.space_16, t.space_16), Sense::hover());
                            icons::paint_icon(ui.painter(), icon, "warning", 1.0);
                        }
                        ui.label(&finding.label).backing_on_hover_text(&finding.label);
                    });
                    row.cell(|ui| ui.label(code(&finding.value).size(t.font_small)).backing_on_hover_text(&finding.value));
                    row.cell(|ui| {
                        if finding.target && target_button(ui, &finding.id) {
                            events.push(DetailEvent::Target(finding.id.clone()));
                        }
                    });
                });
            }
        });
    });
}

/// The button that takes the view to a finding.
fn target_button(ui: &mut Ui, id: &str) -> bool {
    let side = Tokens::get().control_height;
    let (rect, _): (Rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let button = ui.push_id(id, |ui| crate::icon_button_at(ui, rect, "fit", tr("ui.details_target"))).inner;
    focus::control(ui, button.id);
    publish_target(&format!("details:target:{id}"), button.rect);
    button.clicked()
}

fn readout(ui: &mut Ui, id: &str, values: &[(String, String)]) {
    heading(ui, tr("ui.details_readout"), None);
    let columns = [Column::new("", 1.0).flex(), Column::new("", 1.0).flex()];
    few_rows(ui, (id, "readout"), "details:readout_visible", values.len(), |ui, shown| {
        crate::table_custom(ui, id, &columns, "", |ui, table| {
            for (index, (label, value)) in values.iter().take(shown).enumerate() {
                table.row(ui, &index.to_string(), false, |row| {
                    row.cell(|ui| ui.label(label));
                    row.cell(|ui| ui.label(RichText::new(value).font(FontId::monospace(Tokens::get().font_label))));
                });
            }
        });
    });
}

fn actions(ui: &mut Ui, actions: &[(String, String)], events: &mut Vec<DetailEvent>) {
    if actions.is_empty() {
        return;
    }
    crate::divider(ui, "details_actions");
    let row = ui.horizontal(|ui| {
        for (id, label) in actions.iter().take(2) {
            let button = crate::text_button(ui, label, true);
            focus::control(ui, button.id);
            publish_target(&format!("details:action:{id}"), button.rect);
            if button.clicked() {
                events.push(DetailEvent::Action(id.clone()));
            }
        }
    });
    publish_rect("details:actions", row.response.rect);
}
