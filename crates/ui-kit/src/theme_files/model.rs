//! What a theme file holds. The same types are what the preferences keep an imported theme as.

use super::REQUIREMENTS_LEVEL;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The `requires` of a file that does not say.
const FIRST_LEVEL: u64 = 1;

/// The built-in palette a theme starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Base {
    #[default]
    Dark,
    Light,
}

impl Base {
    pub fn is_dark(self) -> bool {
        matches!(self, Base::Dark)
    }
}

/// A theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeFile {
    pub id: String,
    pub name: String,
    pub base: Base,
    /// Colours by the name of their token: `#rrggbb`, `#rrggbbaa`, or a list of them.
    pub colors: BTreeMap<String, Value>,
    /// Corner radii, in points.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub radii: BTreeMap<String, u8>,
    /// Borders by the part that has them. The rest are drawn as the app draws them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub borders: BTreeMap<String, Value>,
    /// Colours of the icons.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icon_palette: BTreeMap<String, Value>,
    /// Grounds of the panels and of the view on a ribbon tab.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tabs: BTreeMap<String, BTreeMap<String, Value>>,
    /// What a person can choose about the theme.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionDef>,
    /// Tables an option puts over those above. The last one wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<Overlay>,
    /// The level of the format its options and overlays need. Above [`REQUIREMENTS_LEVEL`], the
    /// theme works without them.
    #[serde(default = "first_level", skip_serializing_if = "is_first_level")]
    pub requires: u64,
}

pub(super) fn first_level() -> u64 {
    FIRST_LEVEL
}

pub(super) fn is_first_level(level: &u64) -> bool {
    *level == FIRST_LEVEL
}

impl ThemeFile {
    /// Whether its options and overlays are for a newer version of the app.
    pub fn needs_newer(&self) -> bool {
        self.requires > REQUIREMENTS_LEVEL
    }
}

impl Default for ThemeFile {
    fn default() -> Self {
        Self {
            requires: FIRST_LEVEL,
            id: String::default(),
            name: String::default(),
            base: Base::default(),
            colors: BTreeMap::default(),
            radii: BTreeMap::default(),
            borders: BTreeMap::default(),
            icon_palette: BTreeMap::default(),
            tabs: BTreeMap::default(),
            options: Vec::default(),
            overlays: Vec::default(),
        }
    }
}

/// The value of an option, as a file or the preferences write it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OptionValue {
    Bool(bool),
    Choice(String),
    Num(f32),
}

/// A text of the theme in each language it has it in.
pub type OptionText = BTreeMap<String, String>;

/// One of the values of a [`OptionKind::Choice`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoiceValue {
    pub id: String,
    pub label: OptionText,
}

/// What an option can be.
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

/// What a range does by itself, besides choosing overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionEffect {
    /// Lights or darkens the grounds.
    SurfaceBrightness,
}

/// An option of a theme.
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
    /// The switch this option does nothing without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub advanced: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl OptionDef {
    /// Its value until somebody chooses another.
    pub fn default_value(&self) -> OptionValue {
        match &self.kind {
            OptionKind::Bool { default } => OptionValue::Bool(*default),
            OptionKind::Choice { default, .. } => OptionValue::Choice(default.to_owned()),
            OptionKind::Range { default, .. } => OptionValue::Num(*default),
        }
    }
}

/// When an overlay is on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Condition {
    /// The option has this value.
    Eq { opt: String, eq: OptionValue },
    /// The number of the option is between these.
    Range {
        opt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gte: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lte: Option<f32>,
    },
}

/// The tables both a theme and an overlay have.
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

/// Tables that go over those of the theme while an option has some value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub when: Condition,
    #[serde(flatten)]
    pub values: ThemeLayer,
}

/// What was wrong with the saved value of an option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionNoticeKind {
    UnknownOption,
    WrongType,
    UnknownChoice,
    NonFinite,
    Clamped,
}

/// A saved value that could not be used as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionNotice {
    pub id: String,
    pub kind: OptionNoticeKind,
}
