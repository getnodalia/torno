// SPDX-License-Identifier: MIT OR Apache-2.0
//! Public data model for parsed theme documents, options, conditions, overlays, and validation notices.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::REQUIREMENTS_LEVEL;
use super::parser::{parse_option_tables, parse_tabs_strict, validate_radii_map};

/// Base polarity a theme extends (`Tokens::dark()` or `Tokens::light()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Base {
    #[default]
    Dark,
    Light,
}

impl Base {
    /// Returns `true` for [`Base::Dark`].
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

fn first_level() -> u64 {
    1
}

fn is_first_level(level: &u64) -> bool {
    *level == 1
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

/// A parsed, serializable theme document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeFile {
    pub id: String,
    pub name: String,
    pub base: Base,
    pub colors: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub radii: BTreeMap<String, u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub borders: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icon_palette: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tabs: BTreeMap<String, BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<Overlay>,
    #[serde(default = "first_level", skip_serializing_if = "is_first_level")]
    pub requires: u64,
}

impl Default for ThemeFile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            base: Base::Dark,
            colors: BTreeMap::new(),
            radii: BTreeMap::new(),
            borders: BTreeMap::new(),
            icon_palette: BTreeMap::new(),
            tabs: BTreeMap::new(),
            options: Vec::new(),
            overlays: Vec::new(),
            requires: 1,
        }
    }
}

impl ThemeFile {
    /// Returns `true` when the document targets a requirements level newer than [`REQUIREMENTS_LEVEL`].
    pub fn needs_newer(&self) -> bool {
        self.requires > REQUIREMENTS_LEVEL
    }

    /// Validates and replaces `self.tabs` atomically from a JSON theme object.
    pub fn set_tabs(&mut self, source: &Value) -> Result<(), String> {
        let parsed = parse_tabs_strict(source)?;
        self.tabs = parsed;
        Ok(())
    }

    /// Validates and replaces `self.requires`, `self.options`, and `self.overlays` atomically from a JSON theme object.
    pub fn set_option_tables(&mut self, source: &Value) -> Result<(), String> {
        let (requires, options, overlays) = parse_option_tables(source)?;
        self.requires = requires;
        self.options = options;
        self.overlays = overlays;
        Ok(())
    }

    /// Validates that every key in `self.radii` is a known radius slot with value `<= 32`.
    pub fn validate_radii(&self) -> Result<(), String> {
        validate_radii_map(&self.radii)
    }
}

/// Runtime value of a declared theme option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OptionValue {
    Bool(bool),
    Choice(String),
    Num(f32),
}

/// Localised display text keyed by language tag.
pub type OptionText = BTreeMap<String, String>;

/// One selectable entry of an [`OptionKind::Choice`] option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoiceValue {
    pub id: String,
    pub label: OptionText,
}

/// Typed schema and defaults of a declared theme option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum OptionKind {
    Bool {
        default: bool,
    },
    Choice {
        default: String,
        values: Vec<ChoiceValue>,
    },
    Range {
        default: f32,
        min: f32,
        max: f32,
        step: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
}

/// Built-in effect triggered directly by a custom option value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionEffect {
    SurfaceBrightness,
}

/// Declaration of a single standard or custom theme option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OptionDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<OptionEffect>,
    #[serde(flatten)]
    pub kind: OptionKind,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub label: OptionText,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub help: OptionText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub advanced: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

impl OptionDef {
    /// Returns this option's declared default value.
    pub fn default_value(&self) -> OptionValue {
        match &self.kind {
            OptionKind::Bool { default } => OptionValue::Bool(*default),
            OptionKind::Choice { default, .. } => OptionValue::Choice(default.clone()),
            OptionKind::Range { default, .. } => OptionValue::Num(*default),
        }
    }
}

/// Predicate governing when an [`Overlay`] applies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Condition {
    Eq {
        opt: String,
        eq: OptionValue,
    },
    Range {
        opt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gte: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lte: Option<f32>,
    },
}

/// Partial overrides carried by a conditional [`Overlay`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThemeLayer {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub radii: BTreeMap<String, u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub borders: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icon_palette: BTreeMap<String, Value>,
}

/// Conditional layer applied on top of a theme's base tables when `when` matches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub when: Condition,
    #[serde(flatten)]
    pub values: ThemeLayer,
}

/// Reason a saved option preference was adjusted or discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionNoticeKind {
    UnknownOption,
    WrongType,
    UnknownChoice,
    NonFinite,
    Clamped,
}

/// Diagnostic emitted by [`super::effective_values`] when sanitizing saved preferences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionNotice {
    pub id: String,
    pub kind: OptionNoticeKind,
}
