// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation bar slot catalogue, persisted preferences, lenient migration, and strict validation.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::{NavigationEdge, NavigationIdle, NavigationKind, NavigationSize};

/// Maximum number of slots stored in a navigation bar.
pub const MAX_SLOTS: usize = 16;
/// Maximum number of separator slots allowed in a navigation bar.
pub const MAX_SEPARATORS: usize = 4;
/// Current persisted layout schema version.
pub const LAYOUT: u8 = 3;

const MAX_OPTION_KEY_LEN: usize = 128;

/// Static metadata for a single registered navigation bar slot.
#[derive(Debug, PartialEq)]
pub struct Slot {
    pub id: &'static str,
    pub kind: NavigationKind,
    pub icon: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub command: Option<&'static str>,
    pub needs_orbit: bool,
    pub needs_pick: bool,
    pub value_icons: &'static [&'static str],
}

impl Slot {
    /// Returns the icon corresponding to `value`, falling back to the slot's default icon.
    pub fn current_icon(&self, value: u8) -> &'static str {
        self.value_icons.get(usize::from(value)).copied().unwrap_or(self.icon)
    }

    /// Returns true when the current viewport capabilities satisfy this slot's requirements.
    pub fn available(&self, orbit: bool, pick: bool) -> bool {
        (orbit || !self.needs_orbit) && (pick || !self.needs_pick)
    }
}

/// Host-installed catalogue describing all supported navigation bar slots and defaults.
#[derive(Debug, PartialEq)]
pub struct Catalogue {
    pub slots: &'static [Slot],
    pub default_bar: &'static [&'static str],
    pub value_menus: &'static [&'static str],
    pub icon_menus: &'static [&'static str],
}

static CATALOGUE: OnceLock<&'static Catalogue> = OnceLock::new();

/// Installs the process-wide navigation slot catalogue. Returns true if the installed catalogue matches.
pub fn install_catalogue(catalogue: &'static Catalogue) -> bool {
    *CATALOGUE.get_or_init(|| catalogue) == catalogue
}

/// Returns the installed navigation slot definitions, or an empty slice if uninstalled.
pub fn catalogue() -> &'static [Slot] {
    CATALOGUE.get().map_or(&[], |cat| cat.slots)
}

/// Finds a registered slot by identifier.
pub fn find(id: &str) -> Option<&'static Slot> {
    catalogue().iter().find(|slot| slot.id == id)
}

/// Horizontal alignment of a top or bottom navigation bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    #[default]
    #[serde(alias = "bottom")]
    Centre,
    #[serde(alias = "bottom_left")]
    Left,
    #[serde(alias = "bottom_right")]
    Right,
}

/// Whether non-menu buttons display text labels beside icons when space permits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Labels {
    #[default]
    Icons,
    Labels,
}

/// Presentation mode of a menu slot's trigger button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuDisplay {
    IconAndValue,
    #[default]
    IconOnly,
}

/// Per-slot display configuration stored alongside the bar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SlotOptions {
    pub shows: MenuDisplay,
}

/// User-customizable navigation bar configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NavigationBar {
    pub layout: u8,
    pub slots: Vec<String>,
    pub slot_options: BTreeMap<String, SlotOptions>,
    pub position: Position,
    pub edge: NavigationEdge,
    pub size: NavigationSize,
    pub labels: Labels,
    pub idle: NavigationIdle,
}

impl Default for NavigationBar {
    fn default() -> Self {
        let slots = CATALOGUE.get().map_or_else(Vec::new, |cat| cat.default_bar.iter().map(|id| (*id).to_owned()).collect());
        Self {
            layout: LAYOUT,
            slots,
            slot_options: BTreeMap::new(),
            position: Position::default(),
            edge: NavigationEdge::default(),
            size: NavigationSize::default(),
            labels: Labels::default(),
            idle: NavigationIdle::default(),
        }
    }
}

/// Moves a stored bar that lies where an older version put it by default to today's default,
/// the row at the bottom centre. A place someone chose stays.
pub fn update_stored(saved: &mut Value) {
    let Some(map) = saved.as_object_mut() else {
        return;
    };
    let edge = map.get("edge").and_then(Value::as_str);
    let position = map.get("position").and_then(Value::as_str);
    let untouched = match map.get("layout").and_then(Value::as_u64) {
        // Before layouts had a number the bar lay along the bottom, away from the left corner.
        None => edge == Some("bottom") && !matches!(position, Some("left" | "bottom_left")),
        // Layout 2 was a column at the right.
        Some(2) => matches!(edge, None | Some("right")) && matches!(position, None | Some("right" | "bottom_right")),
        Some(_) => false,
    };
    if untouched {
        map.remove("edge");
        map.remove("position");
    }
}

fn deserialize_field<T: for<'de> Deserialize<'de> + Default>(map: &serde_json::Map<String, Value>, key: &str) -> T {
    map.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

impl<'de> Deserialize<'de> for NavigationBar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        let mut out = Self::default();
        let Some(map) = raw.as_object() else {
            return Ok(out);
        };

        if let Some(items) = map.get("slots").and_then(Value::as_array) {
            let mut kept = Vec::new();
            let mut seen = HashSet::new();
            let mut separators = 0usize;
            for item in items {
                if kept.len() >= MAX_SLOTS {
                    break;
                }
                let Some(id) = item.as_str() else {
                    continue;
                };
                if id == "separator" {
                    if separators >= MAX_SEPARATORS {
                        continue;
                    }
                    separators += 1;
                    kept.push(id.to_owned());
                } else if seen.insert(id) {
                    kept.push(id.to_owned());
                }
            }
            out.slots = kept;
        }

        if let Some(options) = map.get("slot_options").and_then(Value::as_object) {
            for (id, entry) in options.iter().take(MAX_SLOTS) {
                if id.len() > MAX_OPTION_KEY_LEN {
                    continue;
                }
                let is_menu = find(id).is_some_and(|slot| slot.kind == NavigationKind::Menu);
                if !is_menu {
                    continue;
                }
                let shows = entry
                    .as_object()
                    .and_then(|obj| obj.get("shows"))
                    .and_then(|v| serde_json::from_value::<MenuDisplay>(v.clone()).ok())
                    .unwrap_or_default();
                out.slot_options.insert(id.clone(), SlotOptions { shows });
            }
        }

        out.position = deserialize_field(map, "position");
        out.edge = deserialize_field(map, "edge");
        out.size = deserialize_field(map, "size");
        out.labels = deserialize_field(map, "labels");
        out.idle = deserialize_field(map, "idle");
        Ok(out)
    }
}

/// Strictly validates a JSON value representing a [`NavigationBar`] configuration.
pub fn validate(value: &Value) -> Result<(), String> {
    let Some(map) = value.as_object() else {
        return Err("`navigation_bar` must be an object".to_owned());
    };
    for (key, entry) in map {
        let valid = match key.as_str() {
            "slots" => entry.as_array().is_some_and(|items| items.iter().all(Value::is_string)),
            "slot_options" => entry.as_object().is_some_and(|options| {
                options.len() <= MAX_SLOTS
                    && options.iter().all(|(id, cfg)| {
                        id.len() <= MAX_OPTION_KEY_LEN
                            && cfg.as_object().is_some_and(|fields| {
                                fields.iter().all(|(field, val)| field == "shows" && serde_json::from_value::<MenuDisplay>(val.clone()).is_ok())
                            })
                    })
            }),
            "layout" => entry.is_u64(),
            "position" => serde_json::from_value::<Position>(entry.clone()).is_ok(),
            "edge" => serde_json::from_value::<NavigationEdge>(entry.clone()).is_ok(),
            "size" => serde_json::from_value::<NavigationSize>(entry.clone()).is_ok(),
            "labels" => serde_json::from_value::<Labels>(entry.clone()).is_ok(),
            "idle" => serde_json::from_value::<NavigationIdle>(entry.clone()).is_ok(),
            _ => return Err(format!("unknown navigation_bar field `{key}`")),
        };
        if !valid {
            return Err(format!("invalid navigation_bar `{key}`"));
        }
    }
    Ok(())
}

impl NavigationBar {
    /// Resolves the effective [`MenuDisplay`] for menu slot `id`.
    pub fn menu_display(&self, id: &str) -> MenuDisplay {
        if let Some(cat) = CATALOGUE.get()
            && cat.icon_menus.contains(&id)
        {
            return MenuDisplay::IconOnly;
        }
        if let Some(opt) = self.slot_options.get(id) {
            return opt.shows;
        }
        if let Some(cat) = CATALOGUE.get()
            && cat.value_menus.contains(&id)
        {
            return MenuDisplay::IconAndValue;
        }
        MenuDisplay::IconOnly
    }

    /// Checks whether slot `id` can be inserted into this bar.
    pub fn can_insert(&self, id: &str) -> Result<(), &'static str> {
        if find(id).is_none() {
            return Err("navbar.custom.unknown");
        }
        if self.slots.len() >= MAX_SLOTS {
            return Err("navbar.custom.full");
        }
        if id == "separator" {
            let sep_count = self.slots.iter().filter(|s| s.as_str() == "separator").count();
            if sep_count >= MAX_SEPARATORS {
                return Err("navbar.custom.separators_full");
            }
        } else if self.slots.iter().any(|s| s == id) {
            return Err("navbar.custom.duplicate");
        }
        Ok(())
    }

    /// Inserts slot `id` at `index`.
    pub fn insert(&mut self, index: usize, id: &str) -> Result<(), &'static str> {
        self.can_insert(id)?;
        if index > self.slots.len() {
            return Err("navbar.custom.stale");
        }
        self.slots.insert(index, id.to_owned());
        Ok(())
    }

    /// Removes the slot at `index`.
    pub fn remove(&mut self, index: usize) -> Result<(), &'static str> {
        if index >= self.slots.len() {
            return Err("navbar.custom.stale");
        }
        self.slots.remove(index);
        Ok(())
    }

    /// Moves the slot at `from` into gap `gap`, returning its final index.
    pub fn move_to(&mut self, from: usize, gap: usize) -> Result<usize, &'static str> {
        if from >= self.slots.len() || gap > self.slots.len() {
            return Err("navbar.custom.stale");
        }
        let target = if gap > from { gap - 1 } else { gap };
        let item = self.slots.remove(from);
        self.slots.insert(target, item);
        Ok(target)
    }

    /// Applies an atomic drag-and-drop edit verified against the drag-start `original` slot list.
    pub fn drop_slot(&mut self, original: &[String], from: Option<usize>, id: &str, gap: Option<usize>) -> Result<Option<usize>, &'static str> {
        if original != self.slots.as_slice() {
            return Err("navbar.custom.stale");
        }
        if let Some(index) = from
            && self.slots.get(index).map(String::as_str) != Some(id)
        {
            return Err("navbar.custom.stale");
        }
        match (from, gap) {
            (Some(src), Some(dst)) => self.move_to(src, dst).map(Some),
            (Some(src), None) => self.remove(src).map(|()| None),
            (None, Some(dst)) => self.insert(dst, id).map(|()| Some(dst)),
            (None, None) => Ok(None),
        }
    }
}
