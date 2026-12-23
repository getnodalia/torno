//! What a person can choose about a theme: reading the options and overlays of a file, and the
//! value each option has.

use super::model::{
    ChoiceValue, Condition, OptionDef, OptionEffect, OptionKind, OptionNotice, OptionNoticeKind, OptionText, OptionValue, Overlay, ThemeFile,
};
use super::read::read_layer;
use super::table::Table;
use super::{MAX_OPTIONS, MAX_OVERLAYS};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

/// The values of the options of a theme, by their ids.
pub(super) type Values = BTreeMap<String, OptionValue>;

/// The most characters of each text of an option.
const LONGEST_LABEL: usize = 40;
const LONGEST_HELP: usize = 160;
const LONGEST_SECTION: usize = 24;
const LONGEST_UNIT: usize = 4;
/// The most languages a text can be in, and the longest code of one.
const MOST_LANGUAGES: usize = 64;
const LONGEST_LANGUAGE: usize = 32;
/// How many values a choice can have.
const CHOICES: RangeInclusive<usize> = 2..=12;
/// How far the grounds can be lit or darkened, in percent.
const BRIGHTNESS: RangeInclusive<f32> = 60.0..=120.0;

/// An option every app knows. The file says how far it goes, and the app the rest.
enum Standard {
    Switch,
    Range { limits: RangeInclusive<f32>, step: f32, unit: &'static str, default: Option<f32>, parent: Option<&'static str> },
}

fn standard(id: &str) -> Option<Standard> {
    let range = |limits, step, unit, default, parent| Standard::Range { limits, step, unit, default, parent };
    Some(match id {
        "tab_colours" => Standard::Switch,
        "opacity" => range(40.0..=100.0, 1.0, "%", Some(100.0), None),
        "blur" => range(0.0..=60.0, 1.0, "px", None, None),
        "tab_fade_ms" => range(0.0..=600.0, 20.0, "ms", None, Some("tab_colours")),
        _ => return None,
    })
}

/// An id is a lower-case word of up to 32 letters, digits and underscores.
fn is_id(id: &str) -> bool {
    id.len() <= 32 && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
}

fn id_in(table: &Table<'_>, name: &str) -> Result<String, String> {
    let id = table.get(name).and_then(Value::as_str).filter(|id| is_id(id));
    id.map(str::to_owned).ok_or_else(|| table.wrong(name, "be a lower-case word of at most 32 letters, digits and underscores"))
}

/// A text of an option, in the languages it is in.
fn words(table: &Table<'_>, name: &str, most: usize) -> Result<OptionText, String> {
    let Some(value) = table.get(name) else { return Ok(OptionText::new()) };
    let languages = Table::new(name, value)?;
    if languages.len() > MOST_LANGUAGES {
        return Err(format!("`{name}` has more than {MOST_LANGUAGES} languages"));
    }
    let is_code = |code: &str| (1..=LONGEST_LANGUAGE).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    let mut words = OptionText::new();
    for (code, _) in languages.iter() {
        if !is_code(code) {
            return Err(format!("`{name}` has a language with a code that is not one"));
        }
        words.extend(languages.text(code, most)?.map(|text| (code.clone(), text)));
    }
    Ok(words)
}

fn read_choice(table: &Table<'_>) -> Result<OptionKind, String> {
    let given = table
        .get("values")
        .and_then(Value::as_array)
        .filter(|given| CHOICES.contains(&given.len()))
        .ok_or_else(|| format!("`values` must be a list of {} to {} choices", CHOICES.start(), CHOICES.end()))?;
    let mut values: Vec<ChoiceValue> = Vec::with_capacity(given.len());
    for value in given {
        let choice = Table::new("values", value)?;
        let id = id_in(&choice, "id")?;
        if values.iter().any(|other| other.id == id) {
            return Err(format!("`values.id` has {id} twice"));
        }
        if !choice.has("label") {
            return Err(choice.wrong("label", "be given"));
        }
        let label = words(&choice, "label", LONGEST_LABEL).map_err(|error| format!("`values`: {error}"))?;
        values.push(ChoiceValue { id, label });
    }
    let default = table.get("default").and_then(Value::as_str).filter(|id| values.iter().any(|value| value.id == *id));
    let default = default.ok_or("`default` must be the id of one of `values`")?.to_owned();
    Ok(OptionKind::Choice { default, values })
}

fn read_range(table: &Table<'_>) -> Result<OptionKind, String> {
    let (min, max) = (table.number("min")?, table.number("max")?);
    if min > max {
        return Err("`min` must not be above `max`".into());
    }
    let step = table.number("step")?;
    if step <= 0.0 {
        return Err("`step` must be more than 0".into());
    }
    let default = table.number_in("default", min..=max)?;
    Ok(OptionKind::Range { default, min, max, step, unit: table.text("unit", LONGEST_UNIT)? })
}

/// A standard option. Its texts, step and unit are the app's, whatever the file says of them.
fn read_standard(id: String, table: &Table<'_>, standard: Standard) -> Result<OptionDef, String> {
    let mut plain = OptionDef {
        id,
        effect: None,
        kind: OptionKind::Bool { default: false },
        label: OptionText::new(),
        help: OptionText::new(),
        parent: None,
        advanced: false,
        section: None,
    };
    let kind = table.get("type").and_then(Value::as_str);
    match standard {
        Standard::Switch => {
            if kind != Some("bool") {
                return Err(table.wrong("type", "be bool"));
            }
            plain.kind = OptionKind::Bool { default: table.switch("default")? };
        }
        Standard::Range { limits, step, unit, default, parent } => {
            if kind != Some("range") {
                return Err(table.wrong("type", "be range"));
            }
            let end = |name: &str, otherwise: f32| if table.has(name) { table.number_in(name, limits.clone()) } else { Ok(otherwise) };
            let (min, max) = (end("min", *limits.start())?, end("max", *limits.end())?);
            if min > max {
                return Err("`min` must not be above `max`".into());
            }
            let default = match default {
                Some(default) if !table.has("default") => default,
                _ => table.number("default")?,
            };
            plain.kind = OptionKind::Range { default: default.clamp(min, max), min, max, step, unit: Some(unit.into()) };
            plain.parent = parent.map(str::to_owned);
        }
    }
    Ok(plain)
}

/// Whether a range can light and darken the grounds: whole percents, around how they are.
fn can_light(kind: &OptionKind) -> bool {
    let OptionKind::Range { default, min, max, step, unit } = kind else { return false };
    *default == 100.0 && *step == 1.0 && unit.as_deref() == Some("%") && BRIGHTNESS.contains(min) && BRIGHTNESS.contains(max)
}

fn read_effect(table: &Table<'_>, kind: &OptionKind) -> Result<Option<OptionEffect>, String> {
    let Some(effect) = table.get("effect") else { return Ok(None) };
    if effect.as_str() != Some("surface_brightness") {
        return Err(table.wrong("effect", "be surface_brightness"));
    }
    if !can_light(kind) {
        let must = format!(
            "be on a range from {} to {} at the most, with 100 as its default, 1 as its step and % as its unit",
            BRIGHTNESS.start(),
            BRIGHTNESS.end()
        );
        return Err(table.wrong("effect", must));
    }
    Ok(Some(OptionEffect::SurfaceBrightness))
}

fn read_option(value: &Value) -> Result<OptionDef, String> {
    let table = Table::new("", value)?;
    let id = id_in(&table, "id")?;
    if let Some(standard) = standard(&id) {
        if table.has("effect") {
            return Err(table.wrong("effect", "not be on a standard option"));
        }
        return read_standard(id, &table, standard);
    }
    let kind = match table.get("type").and_then(Value::as_str) {
        Some("bool") => OptionKind::Bool { default: table.switch("default")? },
        Some("choice") => read_choice(&table)?,
        Some("range") => read_range(&table)?,
        _ => return Err(table.wrong("type", "be bool, choice or range")),
    };
    Ok(OptionDef {
        id,
        effect: read_effect(&table, &kind)?,
        kind,
        label: words(&table, "label", LONGEST_LABEL)?,
        help: words(&table, "help", LONGEST_HELP)?,
        parent: if table.has("parent") { Some(id_in(&table, "parent")?) } else { None },
        advanced: table.has("advanced") && table.switch("advanced")?,
        section: table.text("section", LONGEST_SECTION)?,
    })
}

/// The list `name` of a file, each of its items read with `read`. An error tells which one it is,
/// counting from 1.
fn list<T>(name: &str, value: Option<&Value>, most: usize, read: impl Fn(&Value) -> Result<T, String>) -> Result<Vec<T>, String> {
    let Some(value) = value else { return Ok(Vec::new()) };
    let items = value.as_array().filter(|items| items.len() <= most).ok_or_else(|| format!("`{name}` must be a list of at most {most}"))?;
    items.iter().zip(1..).map(|(item, position)| read(item).map_err(|error| format!("`{name}[{position}]`: {error}"))).collect()
}

pub(super) fn read_options(value: Option<&Value>) -> Result<Vec<OptionDef>, String> {
    let options = list("options", value, MAX_OPTIONS, read_option)?;
    let mut ids = BTreeSet::new();
    let mut parents = BTreeSet::new();
    for option in &options {
        if !ids.insert(&option.id) {
            return Err(format!("`options.id` has {} twice", option.id));
        }
        let Some(parent) = &option.parent else { continue };
        if !options.iter().any(|other| other.id == *parent && matches!(other.kind, OptionKind::Bool { .. })) {
            return Err(format!("`options.{}.parent` must be the id of a bool option", option.id));
        }
        if !parents.insert(parent) {
            return Err(format!("`options.parent`: {parent} can only be the parent of one option"));
        }
        if chain(&options, &option.id).count() > MAX_OPTIONS {
            return Err(format!("`options.{}.parent` goes round in a circle", option.id));
        }
    }
    if options.iter().filter(|option| option.effect.is_some()).count() > 1 {
        return Err("`options.effect`: only one option can be surface_brightness".into());
    }
    Ok(options)
}

/// The option `id`, the one it is under, the one that is under, and so on. One that goes round in
/// a circle ends when it is longer than any other can be.
fn chain<'a>(options: &'a [OptionDef], id: &str) -> impl Iterator<Item = &'a OptionDef> {
    let find = |id: &str| options.iter().find(|option| option.id == id);
    std::iter::successors(find(id), move |option| option.parent.as_deref().and_then(find)).take(MAX_OPTIONS + 1)
}

fn read_condition(table: &Table<'_>, options: &[OptionDef]) -> Result<Condition, String> {
    let id = table.get("opt").and_then(Value::as_str).ok_or_else(|| table.wrong("opt", "be the id of an option"))?;
    let option = options.iter().find(|option| option.id == id).ok_or_else(|| format!("`when.opt`: there is no option {id}"))?;
    let opt = id.to_owned();
    if table.has("eq") {
        if table.len() > 2 {
            return Err(table.wrong("eq", "be the only comparison"));
        }
        let eq = match &option.kind {
            OptionKind::Bool { .. } => OptionValue::Bool(table.switch("eq")?),
            OptionKind::Range { .. } => OptionValue::Num(table.number("eq")?),
            OptionKind::Choice { values, .. } => {
                let choice = table.get("eq").and_then(Value::as_str).filter(|id| values.iter().any(|value| value.id == *id));
                OptionValue::Choice(choice.ok_or_else(|| table.wrong("eq", format_args!("be one of the values of {id}")))?.to_owned())
            }
        };
        return Ok(Condition::Eq { opt, eq });
    }
    table.only(&["opt", "gte", "lte"])?;
    let end = |name: &str| if table.has(name) { table.number(name).map(Some) } else { Ok(None) };
    if !matches!(option.kind, OptionKind::Range { .. }) {
        return Err(format!("`when.gte` and `when.lte` are for a range, and {id} is not one"));
    }
    match (end("gte")?, end("lte")?) {
        (None, None) => Err("`when` must have eq, gte or lte".into()),
        (Some(gte), Some(lte)) if gte > lte => Err(table.wrong("gte", "not be above `when.lte`")),
        (gte, lte) => Ok(Condition::Range { opt, gte, lte }),
    }
}

pub(super) fn read_overlays(value: Option<&Value>, options: &[OptionDef]) -> Result<Vec<Overlay>, String> {
    list("overlays", value, MAX_OVERLAYS, |overlay| {
        let when = overlay.get("when").ok_or("`when` must be given")?;
        Ok(Overlay { when: read_condition(&Table::new("when", when)?, options)?, values: read_layer(overlay)? })
    })
}

/// The options and overlays of a theme that may have been changed by hand since it was read. They
/// are read again, and there are none if they could not be those of a file.
pub(super) fn checked(theme: &ThemeFile) -> (Vec<OptionDef>, Vec<Overlay>) {
    let mut fresh = ThemeFile { requires: theme.requires, ..ThemeFile::default() };
    let written = |list: serde_json::Result<Value>| list.unwrap_or_default();
    let mut source = serde_json::json!({"options": written(serde_json::to_value(&theme.options))});
    if fresh.set_option_tables(&source).is_err() {
        return Default::default();
    }
    let options = fresh.options.clone();
    source["overlays"] = written(serde_json::to_value(&theme.overlays));
    // Options with no overlays that can be read still have the effects of their own.
    _ = fresh.set_option_tables(&source);
    (options, fresh.overlays)
}

/// The value of each option of a theme: the saved one if it can be, or its default. What was
/// wrong with a saved one is told apart. A number past the ends of its range is moved to the
/// nearer one, but not to a step.
pub fn effective_values(theme: &ThemeFile, saved: &Values) -> (Values, Vec<OptionNotice>) {
    let (options, _) = checked(theme);
    let notices = saved.iter().filter_map(|(id, value)| {
        let kind = match options.iter().find(|option| option.id == *id) {
            Some(option) => fitted(option, value).1?,
            None => OptionNoticeKind::UnknownOption,
        };
        Some(OptionNotice { id: id.clone(), kind })
    });
    let notices = notices.collect();
    let value = |option: &OptionDef| saved.get(&option.id).map_or_else(|| option.default_value(), |value| fitted(option, value).0);
    (options.iter().map(|option| (option.id.clone(), value(option))).collect(), notices)
}

/// `value` as one `option` can have, and what was wrong with it.
fn fitted(option: &OptionDef, value: &OptionValue) -> (OptionValue, Option<OptionNoticeKind>) {
    let wrong = match (&option.kind, value) {
        (OptionKind::Bool { .. }, OptionValue::Bool(_)) => return (value.clone(), None),
        (OptionKind::Choice { values, .. }, OptionValue::Choice(id)) => {
            if values.iter().any(|value| value.id == *id) {
                return (value.clone(), None);
            }
            OptionNoticeKind::UnknownChoice
        }
        (OptionKind::Range { min, max, .. }, OptionValue::Num(number)) if number.is_finite() => {
            let inside = number.max(*min).min(*max);
            return (OptionValue::Num(inside), (inside != *number).then_some(OptionNoticeKind::Clamped));
        }
        (OptionKind::Range { .. }, OptionValue::Num(_)) => OptionNoticeKind::NonFinite,
        _ => OptionNoticeKind::WrongType,
    };
    (option.default_value(), Some(wrong))
}

/// The options of a theme in the order they are shown: those every app knows first, each with
/// what is under it, and then the theme's own as it has them.
pub fn ordered_options(theme: &ThemeFile) -> Vec<&OptionDef> {
    let options = if theme.needs_newer() { &[] } else { theme.options.get(..MAX_OPTIONS).unwrap_or(&theme.options) };
    let mut order: Vec<&OptionDef> = Vec::with_capacity(options.len());
    let new = |order: &[&OptionDef], option: &OptionDef| !order.iter().any(|other| other.id == option.id);
    for known in ["opacity", "blur", "tab_colours"] {
        let mut next = options.iter().find(|option| option.id == known);
        while let Some(option) = next.filter(|option| new(&order, option)) {
            order.push(option);
            next = options.iter().find(|child| child.parent.as_deref() == Some(&option.id));
        }
    }
    for option in options {
        if new(&order, option) {
            order.push(option);
        }
    }
    order
}

/// Whether every option `id` is under is on.
pub(super) fn is_active(id: &str, options: &[OptionDef], values: &Values) -> bool {
    options.iter().any(|option| option.id == id) && chain(options, id).skip(1).all(|above| values.get(&above.id) == Some(&OptionValue::Bool(true)))
}

impl Condition {
    pub(super) fn option(&self) -> &str {
        let (Self::Eq { opt, .. } | Self::Range { opt, .. }) = self;
        opt
    }

    pub(super) fn is_met(&self, values: &Values) -> bool {
        let value = values.get(self.option());
        match self {
            Self::Eq { eq, .. } => value == Some(eq),
            Self::Range { gte, lte, .. } => {
                let Some(OptionValue::Num(number)) = value else { return false };
                gte.is_none_or(|least| *number >= least) && lte.is_none_or(|most| *number <= most)
            }
        }
    }
}
