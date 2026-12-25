// SPDX-License-Identifier: MIT OR Apache-2.0
//! The data of a menu: items with their pictures.

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use egui::{Painter, Rect, TextureId};
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::Icon;

type Draw = dyn Fn(&Painter, Rect, f32) + Send + Sync;

#[derive(Clone)]
enum Picture {
    Name(String),
    Texture(TextureId),
    Paint(Arc<Draw>),
}

/// The picture of an item: a kit icon name, a texture or a painting of the caller's.
#[derive(Clone)]
pub struct ItemIcon(Picture);

impl ItemIcon {
    pub fn texture(texture: TextureId) -> Self {
        Self(Picture::Texture(texture))
    }

    /// Painted by `draw`: painter, rect, opacity.
    pub fn paint(draw: impl Fn(&Painter, Rect, f32) + Send + Sync + 'static) -> Self {
        Self(Picture::Paint(Arc::new(draw)))
    }
}

impl<'a> From<&'a ItemIcon> for Icon<'a> {
    fn from(icon: &'a ItemIcon) -> Self {
        match &icon.0 {
            Picture::Name(name) => Icon::Kit(name),
            Picture::Texture(texture) => Icon::Texture(*texture),
            Picture::Paint(draw) => Icon::Paint(draw.as_ref()),
        }
    }
}

impl Default for ItemIcon {
    fn default() -> Self {
        Self(Picture::Name(String::new()))
    }
}

impl Deref for ItemIcon {
    type Target = str;

    /// The name; empty for textures and paintings.
    fn deref(&self) -> &str {
        match &self.0 {
            Picture::Name(name) => name,
            Picture::Texture(_) | Picture::Paint(_) => "",
        }
    }
}

impl From<String> for ItemIcon {
    fn from(name: String) -> Self {
        Self(Picture::Name(name))
    }
}

impl From<&str> for ItemIcon {
    fn from(name: &str) -> Self {
        Self(Picture::Name(name.to_owned()))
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
            Picture::Name(name) => fmt::Debug::fmt(name, f),
            Picture::Texture(texture) => write!(f, "{texture:?}"),
            Picture::Paint(_) => f.write_str("Paint"),
        }
    }
}

impl Serialize for ItemIcon {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self)
    }
}

/// One entry of a menu. A `shortcut` of `"current"` means the item is the chosen one.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    pub icon: ItemIcon,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swatch: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

impl Item {
    pub fn action(id: &str, label: &str, icon: &str) -> Item {
        Item { id: id.to_owned(), label: label.to_owned(), enabled: true, icon: icon.into(), ..Item::default() }
    }

    pub fn sep() -> Item {
        Item { label: "-".to_owned(), ..Item::default() }
    }

    pub fn heading(label: &str) -> Item {
        Item { label: format!("#{label}"), ..Item::default() }
    }

    pub fn is_sep(&self) -> bool {
        self.label == "-"
    }

    pub fn is_heading(&self) -> bool {
        self.label.starts_with('#')
    }

    pub fn with(mut self, params: Value) -> Item {
        self.params = Some(params);
        self
    }

    /// Enables or disables. An item disabled for a reason stays disabled.
    pub fn on(mut self, enabled: bool) -> Item {
        if self.enabled || self.tip.is_none() {
            self.enabled = enabled;
        }
        self
    }

    /// Disables the item and says why; `None` changes nothing.
    pub fn off_because(mut self, reason: Option<String>) -> Item {
        if let Some(reason) = reason {
            self.enabled = false;
            self.tip = Some(reason);
        }
        self
    }

    pub fn key(mut self, shortcut: &str) -> Item {
        self.shortcut = shortcut.to_owned();
        self
    }
}
