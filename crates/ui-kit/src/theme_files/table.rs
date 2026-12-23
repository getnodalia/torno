//! A JSON object being read, which tells the person who wrote it which of its settings is wrong.

use super::colour::parse_color;
use egui::Color32;
use serde_json::{Map, Value};
use std::ops::RangeInclusive;

/// An object of a theme file, and where in the file it is.
pub(super) struct Table<'a> {
    place: String,
    settings: &'a Map<String, Value>,
}

impl<'a> Table<'a> {
    pub fn new(place: impl Into<String>, value: &'a Value) -> Result<Self, String> {
        let place = place.into();
        match value {
            Value::Object(settings) => Ok(Self { place, settings }),
            _ if place.is_empty() => Err("must be an object".into()),
            _ => Err(format!("`{place}` must be an object")),
        }
    }

    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.settings.get(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.settings.contains_key(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'a String, &'a Value)> {
        self.settings.iter()
    }

    pub fn len(&self) -> usize {
        self.settings.len()
    }

    /// The error that `name` is not what it `must` be.
    pub fn wrong(&self, name: &str, must: impl std::fmt::Display) -> String {
        if self.place.is_empty() { format!("`{name}` must {must}") } else { format!("`{}.{name}` must {must}", self.place) }
    }

    /// Refuses a setting that is none of `known`.
    pub fn only(&self, known: &[&str]) -> Result<(), String> {
        match self.settings.keys().find(|name| !known.contains(&name.as_str())) {
            Some(name) => Err(format!("`{}.{name}` is not a setting of `{}`", self.place, self.place)),
            None => Ok(()),
        }
    }

    /// A number that is also one when it is kept in 32 bits.
    pub fn number(&self, name: &str) -> Result<f32, String> {
        self.get(name)
            .and_then(Value::as_f64)
            .map(|number| number as f32)
            .filter(|number| number.is_finite())
            .ok_or_else(|| self.wrong(name, "be a finite number that fits in 32 bits"))
    }

    pub fn number_in(&self, name: &str, range: RangeInclusive<f32>) -> Result<f32, String> {
        let must = || self.wrong(name, format_args!("be a finite number from {} to {}", range.start(), range.end()));
        self.number(name).ok().filter(|number| range.contains(number)).ok_or_else(must)
    }

    pub fn colour(&self, name: &str) -> Result<Color32, String> {
        self.get(name).and_then(Value::as_str).and_then(parse_color).ok_or_else(|| self.wrong(name, "be #rrggbb or #rrggbbaa"))
    }

    pub fn switch(&self, name: &str) -> Result<bool, String> {
        self.get(name).and_then(Value::as_bool).ok_or_else(|| self.wrong(name, "be true or false"))
    }

    /// A text of at most `most` characters, if there is one.
    pub fn text(&self, name: &str, most: usize) -> Result<Option<String>, String> {
        let Some(value) = self.get(name) else { return Ok(None) };
        match value.as_str() {
            Some(text) if text.chars().count() <= most => Ok(Some(text.to_owned())),
            _ => Err(self.wrong(name, format_args!("be a text of at most {most} characters"))),
        }
    }
}
