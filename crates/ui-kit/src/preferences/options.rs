//! The options of a theme, as its file has them: two in a row where they fit, one that depends on
//! another beside it, and those that are seldom changed behind "More".
use super::marks::{settings_inline_note, side_by_side};
use crate::preferences_layout::{Entry, Plan, Width, choice_width, layout};
use crate::theme_files::{MAX_OPTIONS, OptionDef, OptionKind, OptionValue};
use crate::{BackingTooltipExt as _, ContentWidth, Segments, Slider, Text, dimension, dropdown_picked, row, section, segmented};
use crate::{settings_form, slider, text, text_button};
use egui::{Align, FontId, Layout, Rect, Role, Sense, Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetInfo, pos2, vec2};
use std::collections::BTreeMap;
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target, rect_of};
use torno_ui_text::tr;

/// The values chosen, by the ids of their options.
type Values = BTreeMap<String, OptionValue>;

/// More choices than these are a list.
const MOST_SIDE_BY_SIDE: usize = 5;
/// The bars of the meter of what a blur costs, and how much blur each stands for.
const BARS: usize = 5;
const BLUR_PER_BAR: f32 = 8.0;

/// What the app says about the options of a theme.
pub struct ThemeOptionsText<'a> {
    /// How many there are.
    pub count: fn(usize) -> String,
    /// The title of "More", with how many are there.
    pub more: fn(usize) -> String,
    /// The button that gives them the values of the theme.
    pub reset: &'a str,
    /// No blur.
    pub blur_off: &'a str,
    /// What the meter beside a blur tells.
    pub blur_cost: &'a str,
}

/// An option with its texts in the language of the app.
pub struct ThemeOptionRow<'a> {
    pub definition: &'a OptionDef,
    pub label: String,
    pub help: String,
    /// The names of its choices.
    pub choices: Vec<String>,
    /// Why it cannot be changed, if it cannot.
    pub reason: Option<String>,
    /// Has the meter of what it costs.
    pub blur: bool,
}

/// How wide the parts of an option are.
#[derive(Clone, Copy, Default)]
struct Needs {
    label: f32,
    readout: f32,
    reason: f32,
    /// The whole of it, as narrow as it can be.
    least: f32,
}

impl Needs {
    fn of(ui: &Ui, option: &ThemeOptionRow<'_>, value: Option<&OptionValue>, says: &ThemeOptionsText<'_>) -> Self {
        let t = Tokens::get();
        let label = ContentWidth::label(ui, &option.label) + t.space_4;
        let mut readout = 0.0;
        let control = match &option.definition.kind {
            OptionKind::Bool { .. } => switch_size().x,
            OptionKind::Range { default, min, max, step, unit } => {
                // One step from an end shows the decimals there can be.
                let now = if let Some(OptionValue::Num(now)) = value { *now } else { *default };
                let shown = [*min, *max, *default, now, (min + step).min(*max), (max - step).max(*min)];
                let off = option.blur.then(|| says.blur_off.to_owned());
                let texts = shown.iter().map(|value| written(*value, unit.as_deref())).chain(off);
                readout = texts.map(|text| ContentWidth::label(ui, &text)).fold(0.0, f32::max);
                shortest_slider() + t.space_8 + readout + meter_room(option)
            }
            OptionKind::Choice { values, .. } if values.len() > MOST_SIDE_BY_SIDE => {
                let names: Vec<&str> = option.choices.iter().map(String::as_str).collect();
                ContentWidth::dropdown(ui, &names).min(t.form_label_width + t.space_24)
            }
            OptionKind::Choice { .. } => side_by_side(ui, &option.choices),
        };
        let words = |text: &String| ui.painter().layout_no_wrap(text.clone(), FontId::proportional(t.font_body), t.form_dim).size().x;
        let reason = option.reason.as_ref().map_or(0.0, |reason| words(reason).ceil() + t.space_8);
        // The form has that much between a label and its control.
        Self { label, readout, reason, least: label + t.space_14 + control + reason }
    }
}

/// The shortest slider that is still easy to use.
fn shortest_slider() -> f32 {
    let t = Tokens::get();
    2.0 * t.space_24 + t.space_8
}

/// The room of the meter beside an option, with the space before it.
fn meter_room(option: &ThemeOptionRow<'_>) -> f32 {
    if option.blur { meter_width() + Tokens::get().space_8 } else { 0.0 }
}

fn written(value: f32, unit: Option<&str>) -> String {
    format!("{value}{}", unit.unwrap_or_default())
}

/// The options of a theme with its name over them, which write in `values`. Returns whether they are
/// to have the values of the theme again.
pub fn theme_options_list(
    ui: &mut Ui,
    theme_id: &str,
    name: &str,
    options: &[ThemeOptionRow<'_>],
    values: &mut Values,
    says: &ThemeOptionsText<'_>,
) -> bool {
    // The texts come from the file, and are not to be looked for in the app's.
    let _as_written = torno_ui_text::resolved_labels();
    if options.is_empty() {
        return false;
    }
    let t = Tokens::get();
    let needs = options.iter().map(|option| Needs::of(ui, option, values.get(&option.definition.id), says)).collect();
    let mut list = List { options, says, needs, cells: families(options), entries: Vec::new(), titled: false, values };
    list.entries = list.cells.iter().map(|cell| list.entry(cell)).collect();
    let Plan { rows, more, more_count, section_labels } = layout(&list.entries, dimension(ui.available_width()) - t.space_16);
    list.titled = section_labels;
    let resets = list.header(ui, name);
    ui.push_id(("theme options", theme_id), |ui| {
        list.rows(ui, &rows);
        if more_count == 0 {
            return;
        }
        let title = (says.more)(more_count);
        section(ui, "more", &title, false, |ui| list.rows(ui, &more));
        if let Some(heading) = rect_of(&format!("dialog:section:{title}")) {
            publish_target("prefs:theme_options_more", heading);
        }
    });
    resets
}

/// The places of the options that go together: one that depends on no other, and after it those that
/// depend on it or on one of them.
fn families(options: &[ThemeOptionRow<'_>]) -> Vec<Vec<usize>> {
    let is_there = |id: &str| options.iter().any(|option| option.definition.id == id);
    let is_first = |option: &ThemeOptionRow<'_>| !option.definition.parent.as_deref().is_some_and(is_there);
    let family = |first: usize| {
        let mut family = vec![first];
        let mut next = 0;
        while let Some(above) = family.get(next).and_then(|index| options.get(*index)) {
            let depends = |option: &ThemeOptionRow<'_>| option.definition.parent.as_deref() == Some(above.definition.id.as_str());
            let below = options.iter().enumerate().filter(|(_, option)| depends(option)).map(|(index, _)| index);
            let below: Vec<usize> = below.filter(|index| !family.contains(index)).collect();
            family.extend(below);
            next += 1;
        }
        family
    };
    options.iter().enumerate().filter(|(_, option)| is_first(option)).map(|(first, _)| family(first)).collect()
}

/// The options while they are drawn. A cell is a family of them.
struct List<'l, 'o> {
    options: &'l [ThemeOptionRow<'o>],
    says: &'l ThemeOptionsText<'l>,
    needs: Vec<Needs>,
    cells: Vec<Vec<usize>>,
    /// What the layout knows of each cell.
    entries: Vec<Entry>,
    /// The titles the theme gives them are shown.
    titled: bool,
    values: &'l mut Values,
}

impl<'l, 'o> List<'l, 'o> {
    fn members(&self, cell: &[usize]) -> Vec<(&'l ThemeOptionRow<'o>, Needs)> {
        cell.iter().filter_map(|index| Some((self.options.get(*index)?, *self.needs.get(*index)?))).collect()
    }

    fn entry(&self, cell: &[usize]) -> Entry {
        let members = self.members(cell);
        let is_wide = |(option, _): &(&ThemeOptionRow<'_>, Needs)| match &option.definition.kind {
            OptionKind::Choice { values, .. } => choice_width(values.len()) == Width::Wide,
            _ => option.blur && cell.len() == 1,
        };
        let width = if members.iter().any(is_wide) {
            Width::Wide
        } else if cell.len() > 1 {
            Width::Composite
        } else {
            Width::Narrow
        };
        let minimum = members.iter().map(|(_, needs)| needs.least).sum::<f32>() + between(cell);
        Entry { width, minimum, advanced: members.iter().any(|(option, _)| option.definition.advanced) }
    }

    /// The name of the theme, how many options it has and, if one was changed, the button that undoes
    /// that.
    fn header(&self, ui: &mut Ui, name: &str) -> bool {
        let is_changed = |option: &ThemeOptionRow<'_>| {
            let value = self.values.get(&option.definition.id);
            value.is_some_and(|value| *value != option.definition.default_value())
        };
        let line = ui.horizontal_wrapped(|ui| {
            text(ui, name, Text::Inline);
            settings_inline_note(ui, &(self.says.count)(self.options.len()));
            self.options.iter().any(is_changed) && {
                let reset = text_button(ui, self.says.reset, true);
                publish_target("prefs:theme_options_reset", reset.rect);
                reset.clicked()
            }
        });
        publish_rect("prefs:theme_options_header", line.response.rect);
        line.inner
    }

    fn rows(&mut self, ui: &mut Ui, rows: &[Vec<usize>]) {
        let gap = Tokens::get().space_16;
        let mut last = None;
        for row in rows {
            let options = row.iter().filter_map(|cell| self.cells.get(*cell)).flatten().filter_map(|index| self.options.get(*index));
            let title = options.into_iter().find_map(|option| option.definition.section.as_deref());
            if self.titled && title != last {
                if let Some(title) = title {
                    text(ui, title, Text::Hint("theme_option_section"));
                }
                last = title;
            }
            let whole = dimension(ui.available_width());
            let half = ((whole - gap) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for cell in row {
                    let alone = self.entries.get(*cell).is_some_and(|entry| entry.width == Width::Wide || entry.minimum > half);
                    self.cell(ui, *cell, if alone { whole } else { half });
                }
            });
        }
    }

    /// Draws a family side by side, or one under the other if there is no room for that.
    fn cell(&mut self, ui: &mut Ui, cell: usize, width: f32) {
        let (Some(indexes), Some(entry)) = (self.cells.get(cell), self.entries.get(cell)) else { return };
        let stacked = entry.minimum > width;
        let shared = (width - between(indexes)).max(0.0);
        let members = self.members(indexes);
        let all: f32 = members.iter().map(|(_, needs)| needs.least).sum();
        let line = Layout::left_to_right(Align::Center);
        let family = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = Tokens::get().space_8;
            for (option, needs) in &members {
                let room = if stacked { width } else { shared * needs.least / all.max(1.0) };
                ui.allocate_ui_with_layout(vec2(room, Tokens::get().control_height), line, |ui| self.option(ui, option, needs, members.len() == 1));
            }
        };
        let column = Layout::top_down(Align::Min);
        ui.allocate_ui_with_layout(vec2(width, Tokens::get().control_height), column, |ui| {
            ui.set_width(width);
            let drawn = ui.with_layout(if stacked { column } else { line }, family).response.rect;
            if let Some((first, _)) = members.first() {
                publish_rect(&format!("prefs:theme_option_cell:{}", first.definition.id), drawn);
            }
        });
    }

    /// Whether an option can be changed: those it depends on are there and on.
    fn is_active(&self, option: &ThemeOptionRow<'_>) -> bool {
        let mut option = option;
        for _ in 0..=MAX_OPTIONS {
            if option.reason.is_some() {
                return false;
            }
            let Some(parent) = option.definition.parent.as_deref() else { return true };
            let above = self.options.iter().find(|above| above.definition.id == parent);
            match above {
                Some(above) if self.values.get(parent) == Some(&OptionValue::Bool(true)) => option = above,
                _ => return false,
            }
        }
        // They go round, and none of them was ever on.
        false
    }

    /// Draws an option. One that is `alone` in its cell fills it.
    fn option(&mut self, ui: &mut Ui, option: &ThemeOptionRow<'_>, needs: &Needs, alone: bool) {
        let t = Tokens::get();
        let id = &option.definition.id;
        let active = self.is_active(option);
        let before = self.values.get(id).cloned().unwrap_or_else(|| option.definition.default_value());
        let mut value = before.clone();
        let control = |ui: &mut Ui| {
            let form =
                |ui: &mut Ui| settings_form(ui, needs.label, |ui| row(ui, &option.label, |ui| self.control(ui, option, needs, alone, &mut value)));
            ui.push_id(id, |ui| ui.add_enabled_ui(active, form)).response
        };
        let room = vec2((ui.available_width() - needs.reason).max(0.0), t.control_height);
        let drawn = ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), control).inner;
        let drawn = drawn.backing_on_hover_text(&option.help);
        publish_target(&format!("prefs:theme_option:{id}"), drawn.rect);
        if let Some(reason) = &option.reason {
            let note = ui.horizontal(|ui| settings_inline_note(ui, reason));
            publish_rect(&format!("prefs:theme_option_reason:{id}"), note.response.rect);
        }
        if active && value != before {
            self.values.insert(id.clone(), value);
        }
    }

    fn control(&self, ui: &mut Ui, option: &ThemeOptionRow<'_>, needs: &Needs, alone: bool, value: &mut OptionValue) {
        match (&option.definition.kind, value) {
            (OptionKind::Bool { .. }, OptionValue::Bool(on)) => switch(ui, &option.label, on),
            (OptionKind::Range { min, max, step, unit, .. }, OptionValue::Num(value)) => {
                let t = Tokens::get();
                let line = Layout::left_to_right(Align::Center);
                let room = dimension(ui.available_width() - needs.readout - t.space_8 - meter_room(option));
                let width = if alone { room } else { room.min(t.form_label_width.max(shortest_slider())) };
                let shape = Slider { step: Some(f64::from(*step)), show_value: false, off_endpoint: option.blur, ..Default::default() };
                ui.allocate_ui_with_layout(vec2(width, t.control_height), line, |ui| slider(ui, value, *min..=*max, shape));
                let is_off = option.blur && *value == 0.0;
                let says = if is_off { self.says.blur_off.to_owned() } else { written(*value, unit.as_deref()) };
                let readout = ui.allocate_ui_with_layout(vec2(needs.readout, t.control_height), line, |ui| text(ui, &says, Text::Inline));
                publish_rect(&format!("prefs:theme_option_readout:{}", option.definition.id), readout.response.rect);
                if option.blur {
                    blur_meter(ui, *value, self.says.blur_cost);
                }
            }
            (OptionKind::Choice { values, .. }, OptionValue::Choice(chosen)) => {
                let names: Vec<&str> = option.choices.iter().map(String::as_str).collect();
                let mut index = values.iter().position(|choice| choice.id == *chosen).unwrap_or(0);
                let picked = if values.len() > MOST_SIDE_BY_SIDE {
                    dropdown_picked(ui, &option.definition.id, &mut index, &names)
                } else {
                    segmented(ui, &mut index, &names, Segments { compact: true, ..Default::default() })
                };
                if let Some(choice) = values.get(index).filter(|_| picked) {
                    chosen.clone_from(&choice.id);
                }
            }
            // A value of another kind is never kept for an option.
            _ => {}
        }
    }
}

/// The space between the options of a cell.
fn between(cell: &[usize]) -> f32 {
    Tokens::get().space_8 * cell.len().saturating_sub(1) as f32
}

fn switch_size() -> Vec2 {
    let t = Tokens::get();
    vec2(t.space_24 + t.space_8, t.control_height)
}

/// On or off, for the option `label`.
fn switch(ui: &mut Ui, label: &str, on: &mut bool) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(switch_size(), Sense::click());
    *on ^= response.clicked();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), t.space_16 + t.space_2));
    let (ground, knob) = if *on { (t.form_primary_fill, t.on_accent) } else { (t.control_border, t.form_ink) };
    let inset = t.space_8 + t.space_2;
    let x = if *on { track.right() - inset } else { track.left() + inset };
    ui.painter().rect_filled(track, t.radius_xl, ground);
    ui.painter().circle_filled(pos2(x, track.center().y), t.space_6, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, label));
    publish_target(&format!("prefs:theme_option_switch:{label}"), response.rect);
}

/// The bars that are lit for a blur of `radius`: none without blur, all of them from 32 on.
fn blur_bars(radius: f32) -> usize {
    if radius.is_finite() && radius > 0.0 { ((radius / BLUR_PER_BAR).ceil() as usize).clamp(1, BARS) } else { 0 }
}

fn meter_width() -> f32 {
    let t = Tokens::get();
    BARS as f32 * (t.space_4 + t.space_2) - t.space_2
}

/// How much work a blur is for the computer, in bars of growing height. A line without blur.
fn blur_meter(ui: &mut Ui, radius: f32, tip: &str) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(meter_width(), t.control_height), Sense::hover());
    let lit = blur_bars(radius);
    if lit == 0 {
        let line = Rect::from_center_size(rect.center(), vec2(rect.width(), t.space_2));
        ui.painter().rect_filled(line, t.radius_sm, t.form_dim);
    } else {
        let heights: [f32; BARS] = [t.space_4, t.space_6, t.space_8, t.space_8 + t.space_3, t.space_14];
        for (index, height) in heights.into_iter().enumerate() {
            let foot = pos2(rect.left() + index as f32 * (t.space_4 + t.space_2), rect.center().y + t.space_8);
            let bar = Rect::from_min_max(foot - vec2(0.0, height), foot + vec2(t.space_4, 0.0));
            ui.painter().rect_filled(bar, t.radius_sm, if index < lit { t.form_primary } else { t.dialog_rule });
        }
    }
    publish_rect("prefs:blur_cost", rect);
    response.backing_on_hover_text(tip);
}

/// Something that is wrong with the options of a theme. Returns whether to undo what it tells about,
/// which only `can_undo` offers, and whether to hide it.
pub fn theme_option_notice(ui: &mut Ui, id: &str, message: &str, dismiss_label: &str, can_undo: bool) -> (bool, bool) {
    let t = Tokens::get();
    let undo = can_undo.then(|| tr("ui.undo"));
    let button = |ui: &mut Ui, label: &str, target: &str| {
        let button = text_button(ui, label, true);
        publish_target(target, button.rect);
        button.clicked()
    };
    let buttons = |ui: &mut Ui| {
        let undoes = undo.is_some_and(|undo| button(ui, undo, "prefs:theme_notice_undo:guard"));
        (undoes, button(ui, dismiss_label, &format!("prefs:theme_notice_dismiss:{id}")))
    };
    let column = Layout::top_down(Align::Min);
    let notice = ui.push_id(("theme notice", id, message), |ui| {
        let width = dimension(ui.available_width());
        let theirs: f32 = undo.into_iter().chain([dismiss_label]).map(|label| ContentWidth::button(ui, label) + t.space_8).sum();
        let words = ui.painter().layout_no_wrap(message.to_owned(), FontId::proportional(t.font_body), t.form_dim).size().x;
        if width >= theirs + words.min(t.form_label_width) {
            let line = |ui: &mut Ui| {
                let left = dimension(ui.available_width() - theirs);
                ui.allocate_ui_with_layout(vec2(left, 0.0), column, |ui| text(ui, message, Text::Hint(id)));
                buttons(ui)
            };
            return ui.horizontal_top(line).inner;
        }
        let stack = |ui: &mut Ui| {
            ui.set_width(width);
            // In a form they are cut, and in some languages these are long.
            ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
            text(ui, message, Text::Hint(id));
            ui.horizontal_wrapped(buttons).inner
        };
        ui.allocate_ui_with_layout(vec2(width, 0.0), column, stack).inner
    });
    publish_rect(&format!("prefs:theme_notice:{id}"), notice.response.rect);
    notice.inner
}

#[cfg(test)]
mod tests {
    use super::blur_bars;

    #[test]
    fn a_blur_lights_a_bar_for_every_eight_points() {
        for (radius, bars) in [(0.0, 0), (-4.0, 0), (f32::NAN, 0), (f32::INFINITY, 0), (0.5, 1), (8.0, 1), (9.0, 2), (18.0, 3), (33.0, 5), (60.0, 5)]
        {
            assert_eq!(blur_bars(radius), bars, "{radius}");
        }
    }
}
