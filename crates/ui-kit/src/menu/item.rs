//! What a host puts in a list.
use crate::Icon;
use egui::{Painter, Rect, TextureId};
use serde::{Serialize, Serializer};
use serde_json::Value;
use std::{fmt, ops::Deref, sync::Arc};

/// An item's picture. Unlike [`Icon`] it owns what it needs, so an item can be kept.
///
/// It stands for its name wherever text is wanted, in reports and comparisons; a picture of the
/// host's own has the empty name.
#[derive(Clone)]
pub struct ItemIcon(Picture);

#[derive(Clone)]
enum Picture {
    Named(String),
    Texture(TextureId),
    Painted(Arc<dyn Fn(&Painter, Rect, f32) + Send + Sync>),
}

impl ItemIcon {
    /// An image the host uploaded.
    pub fn texture(texture: TextureId) -> Self {
        Self(Picture::Texture(texture))
    }

    /// A drawing of the host's, made in the rectangle and at the opacity it is given.
    pub fn paint(draw: impl Fn(&Painter, Rect, f32) + Send + Sync + 'static) -> Self {
        Self(Picture::Painted(Arc::new(draw)))
    }

    pub(crate) fn as_icon(&self) -> Icon<'_> {
        match &self.0 {
            Picture::Named(name) => Icon::Kit(name),
            Picture::Texture(texture) => Icon::Texture(*texture),
            Picture::Painted(draw) => Icon::Paint(draw.as_ref()),
        }
    }
}

impl Default for ItemIcon {
    fn default() -> Self {
        Self(Picture::Named(String::new()))
    }
}

impl Deref for ItemIcon {
    type Target = str;

    fn deref(&self) -> &str {
        if let Picture::Named(name) = &self.0 { name } else { "" }
    }
}

impl From<String> for ItemIcon {
    fn from(name: String) -> Self {
        Self(Picture::Named(name))
    }
}

impl From<&str> for ItemIcon {
    fn from(name: &str) -> Self {
        name.to_owned().into()
    }
}

impl PartialEq<&str> for ItemIcon {
    fn eq(&self, name: &&str) -> bool {
        **self == **name
    }
}

impl fmt::Display for ItemIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl fmt::Debug for ItemIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl Serialize for ItemIcon {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self)
    }
}

/// A line of a list. The host reads `id` when it is picked: a command, run with `params` or, when
/// there are none, started as its ribbon button would start it, or one of the `ui.*` actions.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Item {
    /// Also says what the line is: `-` for a rule, `#` and a name for a heading.
    pub id: String,
    pub label: String,
    /// Shown at the right. `current` ticks the line instead, as the choice in use.
    pub shortcut: String,
    pub enabled: bool,
    pub icon: ItemIcon,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    /// The lines of its flyout.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Item>,
    /// A colour in place of the picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swatch: Option<[u8; 3]>,
    /// Said on hover: why the line cannot be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

impl Item {
    /// A line that can be picked.
    pub fn action(id: &str, label: &str, icon: &str) -> Item {
        Item { id: id.to_owned(), label: label.to_owned(), icon: icon.into(), enabled: true, ..Item::default() }
    }

    /// A rule.
    pub fn sep() -> Item {
        Item { id: "-".to_owned(), ..Item::default() }
    }

    pub fn heading(label: &str) -> Item {
        Item { id: format!("#{label}"), label: label.to_owned(), ..Item::default() }
    }

    pub fn is_sep(&self) -> bool {
        self.id == "-"
    }

    pub fn is_heading(&self) -> bool {
        self.id.starts_with('#')
    }

    /// Runs the command with `params`.
    pub fn with(self, params: Value) -> Item {
        Item { params: Some(params), ..self }
    }

    /// Keeps the line usable only while `enabled` holds. It never turns one back on.
    pub fn on(self, enabled: bool) -> Item {
        Item { enabled: self.enabled && enabled, ..self }
    }

    /// Turns the line off when there is a reason to, and says it on hover.
    pub fn off_because(self, reason: Option<String>) -> Item {
        match reason {
            Some(reason) => Item { enabled: false, tip: Some(reason), ..self },
            None => self,
        }
    }

    pub fn key(self, shortcut: &str) -> Item {
        Item { shortcut: shortcut.to_owned(), ..self }
    }
}
