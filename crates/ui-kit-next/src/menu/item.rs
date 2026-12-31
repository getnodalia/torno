// SPDX-License-Identifier: MIT OR Apache-2.0
//! Data model for menu entries and their icon representations.

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use egui::{Painter, Rect, TextureId};
use serde::{Serialize, Serializer};

use crate::Icon;

type CustomPaintFn = Arc<dyn Fn(&Painter, Rect, f32) + Send + Sync + 'static>;

#[derive(Clone)]
enum IconKind {
    Named(String),
    Texture(TextureId),
    Custom(CustomPaintFn),
}

/// Owned icon payload stored inside a menu [`Item`].
#[derive(Clone)]
pub struct ItemIcon(IconKind);

impl ItemIcon {
    /// Wraps a GPU texture handle as a menu icon.
    pub fn texture(texture: TextureId) -> Self {
        Self(IconKind::Texture(texture))
    }

    /// Wraps a custom painter callback as a menu icon.
    pub fn paint(draw: impl Fn(&Painter, Rect, f32) + Send + Sync + 'static) -> Self {
        Self(IconKind::Custom(Arc::new(draw)))
    }
}

impl Default for ItemIcon {
    fn default() -> Self {
        Self(IconKind::Named(String::new()))
    }
}

impl Deref for ItemIcon {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        match &self.0 {
            IconKind::Named(name) => name.as_str(),
            IconKind::Texture(_) | IconKind::Custom(_) => "",
        }
    }
}

impl From<String> for ItemIcon {
    fn from(name: String) -> Self {
        Self(IconKind::Named(name))
    }
}

impl From<&String> for ItemIcon {
    fn from(name: &String) -> Self {
        Self(IconKind::Named(name.clone()))
    }
}

impl From<&str> for ItemIcon {
    fn from(name: &str) -> Self {
        Self(IconKind::Named(name.to_owned()))
    }
}

impl<'a> From<&'a ItemIcon> for Icon<'a> {
    fn from(icon: &'a ItemIcon) -> Self {
        match &icon.0 {
            IconKind::Named(name) => Self::Kit(name.as_str()),
            IconKind::Texture(tex) => Self::Texture(*tex),
            IconKind::Custom(draw) => Self::Paint(draw.as_ref()),
        }
    }
}

impl PartialEq<&str> for ItemIcon {
    fn eq(&self, other: &&str) -> bool {
        &**self == *other
    }
}

impl fmt::Display for ItemIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl fmt::Debug for ItemIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            IconKind::Named(name) => fmt::Debug::fmt(name, f),
            IconKind::Texture(tex) => f.debug_tuple("Texture").field(tex).finish(),
            IconKind::Custom(_) => f.write_str("Paint(..)"),
        }
    }
}

impl Serialize for ItemIcon {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self)
    }
}

/// Serializable descriptor for a single menu command, separator, heading, or submenu.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Item {
    /// Command identifier returned to the caller on activation (`"-"` marks a separator and a
    /// leading `'#'` a section heading).
    pub id: String,
    /// Display label (empty on a separator).
    pub label: String,
    /// Optional keyboard shortcut hint (or `"current"` to display a selection check mark).
    pub shortcut: String,
    /// Whether the entry can be triggered.
    pub enabled: bool,
    /// Leading icon drawn in the entry's glyph column.
    pub icon: ItemIcon,
    /// Optional structured command arguments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    /// Nested submenu entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Item>,
    /// Optional colour swatch painted beside the item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swatch: Option<[u8; 3]>,
    /// Optional tooltip explaining the item or why it is disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

impl Item {
    /// Constructs an enabled executable menu command.
    pub fn action(id: &str, label: &str, icon: impl Into<ItemIcon>) -> Self {
        Self { id: id.to_owned(), label: label.to_owned(), enabled: true, icon: icon.into(), ..Self::default() }
    }

    /// Constructs a horizontal menu separator.
    pub fn sep() -> Self {
        Self { id: "-".to_owned(), ..Self::default() }
    }

    /// Constructs a non-interactive section heading.
    pub fn heading(label: &str) -> Self {
        Self { id: "#".to_owned(), label: label.to_owned(), ..Self::default() }
    }

    /// Returns true when this entry represents a horizontal separator.
    pub fn is_sep(&self) -> bool {
        self.id == "-"
    }

    /// Returns true when this entry represents a section heading.
    pub fn is_heading(&self) -> bool {
        self.id.starts_with('#')
    }

    /// Attaches JSON command parameters to this entry.
    pub fn with(mut self, params: serde_json::Value) -> Self {
        self.params = Some(params);
        self
    }

    /// Updates enabled state unless the entry has already been disabled with an explanatory tip.
    pub fn on(mut self, enabled: bool) -> Self {
        if self.enabled || self.tip.is_none() {
            self.enabled = enabled;
        }
        self
    }

    /// Disables the entry with `reason` when `Some`; leaves it unchanged when `None`.
    pub fn off_because(mut self, reason: Option<String>) -> Self {
        if let Some(explanation) = reason {
            self.enabled = false;
            self.tip = Some(explanation);
        }
        self
    }

    /// Sets the shortcut text displayed at the trailing edge of the row.
    pub fn key(mut self, shortcut: &str) -> Self {
        self.shortcut = shortcut.to_owned();
        self
    }
}
