// SPDX-License-Identifier: MIT OR Apache-2.0
//! A host's icons: the data, the names that lead to each drawing, and the colours of the roles.

use std::collections::BTreeMap;
use std::sync::{OnceLock, PoisonError, RwLock};

use egui::Color32;
use torno_theme::ColorVision;

use super::svg::{self, Doc};
use super::{Look, audit};

pub const MAX_ROLES: usize = 32;
pub const MAX_ACCENTS: usize = 16;
pub const MAX_ADDED: usize = 1024;
pub const MAX_ADDED_BYTES: usize = 65_536;
pub const PLACEHOLDER: &str = "placeholder";

/// The longest name of an icon added while running.
const MAX_NAME: usize = 256;
/// The most answers kept by `resolve`.
const MAX_REMEMBERED: usize = 4096;

/// `(id, family, source)`.
type Master = (&'static str, &'static str, &'static str);
/// `(name, master, accent or "")`.
type Alias = (&'static str, &'static str, &'static str);
/// `(role, light, dark)`.
type Ramp = &'static [(usize, [u8; 3], [u8; 3])];

#[derive(Clone, Copy)]
pub struct IconData {
    pub role_names: &'static [&'static str],
    pub role_source_hex: &'static [&'static str],
    pub palette: [&'static [[u8; 3]]; 2],
    pub accent_names: &'static [&'static str],
    pub accents: &'static [Ramp],
    pub accent_variants: &'static [(&'static str, usize, usize, [u8; 3], [u8; 3])],
    pub masters: &'static [Master],
    pub aliases: &'static [Alias],
    pub icon_accents: &'static [(&'static str, &'static str)],
    pub danger_accent: &'static str,
}

impl IconData {
    pub const EMPTY: IconData = IconData {
        role_names: &[],
        role_source_hex: &[],
        palette: [&[], &[]],
        accent_names: &[],
        accents: &[],
        accent_variants: &[],
        masters: &[],
        aliases: &[],
        icon_accents: &[],
        danger_accent: "",
    };
}

/// Icons of a second source; its entries win.
#[derive(Clone, Copy)]
pub struct IconExtension {
    pub masters: &'static [Master],
    pub aliases: &'static [Alias],
    pub icon_accents: &'static [(&'static str, &'static str)],
}

impl IconExtension {
    pub const NONE: IconExtension = IconExtension { masters: &[], aliases: &[], icon_accents: &[] };
}

#[derive(Clone, Copy, Debug)]
pub struct Resolved {
    pub master: &'static str,
    pub accent: Option<usize>,
    pub placeholder: bool,
}

pub struct IconSet {
    data: IconData,
    extension: IconExtension,
    added: RwLock<BTreeMap<&'static str, &'static Doc>>,
    resolved: RwLock<BTreeMap<String, Resolved>>,
    /// The parsed masters, by id and whether it is the small drawing. They live as long as the
    /// process; there are no more than the data has masters.
    docs: RwLock<BTreeMap<(&'static str, bool), Option<&'static Doc>>>,
}

static INSTALLED: OnceLock<&'static IconSet> = OnceLock::new();
static EMPTY: IconSet = IconSet::new(IconData::EMPTY);

/// Gives the kit its icons, once per process.
pub fn install(set: &'static IconSet) {
    if !std::ptr::eq(*INSTALLED.get_or_init(|| set), set) {
        log::warn!("a second, different icon set was ignored");
    }
}

/// The installed set; an empty one before [`install`].
pub fn installed() -> &'static IconSet {
    INSTALLED.get().copied().unwrap_or(&EMPTY)
}

impl IconSet {
    pub const fn new(data: IconData) -> Self {
        Self::extended(data, IconExtension::NONE)
    }

    pub const fn extended(data: IconData, extension: IconExtension) -> Self {
        Self { data, extension, added: RwLock::new(BTreeMap::new()), resolved: RwLock::new(BTreeMap::new()), docs: RwLock::new(BTreeMap::new()) }
    }

    pub fn data(&self) -> &IconData {
        &self.data
    }

    pub fn extension(&self) -> &IconExtension {
        &self.extension
    }

    pub fn parse(&'static self, src: &str) -> Result<Doc, String> {
        svg::parse(self, src)
    }

    /// An icon that arrives while running. Adding a name again keeps the first drawing.
    pub fn add(&'static self, name: &str, src: &str) -> Result<(), String> {
        if src.len() > MAX_ADDED_BYTES {
            return Err("the icon is too large".to_owned());
        }
        if name.is_empty() || name.len() > MAX_NAME || name == PLACEHOLDER {
            return Err(format!("an icon cannot be called {name:?}"));
        }
        let again = self.added.read().unwrap_or_else(PoisonError::into_inner).contains_key(name);
        if !again && !self.resolve(name).placeholder {
            return Err(format!("there is already an icon called {name:?}"));
        }
        let doc = self.parse(src)?;
        if !again {
            let mut added = self.added.write().unwrap_or_else(PoisonError::into_inner);
            if added.len() >= MAX_ADDED {
                return Err("too many added icons".to_owned());
            }
            if !added.contains_key(name) {
                added.insert(Box::leak(name.to_owned().into_boxed_str()), Box::leak(Box::new(doc)));
            }
            drop(added);
            self.resolved.write().unwrap_or_else(PoisonError::into_inner).clear();
        }
        Ok(())
    }

    pub fn accent_index(&self, name: &str) -> Option<usize> {
        self.data.accent_names.iter().position(|a| !name.is_empty() && *a == name)
    }

    fn masters(&self) -> impl Iterator<Item = &Master> {
        self.extension.masters.iter().chain(self.data.masters)
    }

    fn master(&self, id: &str) -> Option<&'static str> {
        let extension: &'static [Master] = self.extension.masters;
        extension.iter().chain(self.data.masters).find(|m| m.0 == id).map(|m| m.0)
    }

    pub fn has_master(&'static self, id: &str) -> bool {
        self.added.read().unwrap_or_else(PoisonError::into_inner).contains_key(id) || self.master(id).is_some()
    }

    /// Every drawing, sorted by id.
    pub fn master_ids(&'static self) -> Vec<&'static str> {
        let mut ids: Vec<&'static str> = self.masters().map(|m| m.0).collect();
        ids.extend(self.added.read().unwrap_or_else(PoisonError::into_inner).keys());
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    fn icon_accent(&self, name: &str, master: &str) -> Option<usize> {
        let of =
            |key: &str| self.extension.icon_accents.iter().chain(self.data.icon_accents).find(|a| a.0 == key).and_then(|a| self.accent_index(a.1));
        of(name).or_else(|| of(master))
    }

    fn find(&'static self, name: &str) -> Resolved {
        let placeholder = Resolved { master: PLACEHOLDER, accent: None, placeholder: true };
        if name == PLACEHOLDER {
            return placeholder;
        }
        if let Some((added, _)) = self.added.read().unwrap_or_else(PoisonError::into_inner).get_key_value(name) {
            return Resolved { master: added, accent: self.icon_accent(name, name), placeholder: false };
        }
        let alias = |aliases: &'static [Alias]| aliases.iter().find(|a| a.0 == name);
        let shadowed = self.extension.masters.iter().any(|m| m.0 == name);
        let found = alias(self.extension.aliases).or_else(|| alias(self.data.aliases).filter(|_| !shadowed));
        let (target, accent) = match found {
            Some((_, master, accent)) => (*master, self.accent_index(accent)),
            None => (name, None),
        };
        match self.master(target) {
            Some(master) => Resolved { master, accent: accent.or_else(|| self.icon_accent(name, master)), placeholder: false },
            None => placeholder,
        }
    }

    /// The drawing and accent a name stands for.
    pub fn resolve(&'static self, name: &str) -> Resolved {
        let known = self.resolved.read().unwrap_or_else(PoisonError::into_inner).get(name).copied();
        let resolved = known.unwrap_or_else(|| {
            let found = self.find(name);
            if name.len() <= MAX_NAME {
                let mut cache = self.resolved.write().unwrap_or_else(PoisonError::into_inner);
                if cache.len() >= MAX_REMEMBERED {
                    cache.clear();
                }
                cache.insert(name.to_owned(), found);
            }
            found
        });
        audit::record(name, resolved.master, resolved.placeholder);
        resolved
    }

    fn master_doc(&'static self, id: &str, small: bool) -> Option<&'static Doc> {
        let master = self.masters().find(|m| m.0 == id && (m.1 == "small") == small)?;
        let key = (master.0, small);
        if let Some(doc) = self.docs.read().unwrap_or_else(PoisonError::into_inner).get(&key) {
            return *doc;
        }
        let parsed = match self.parse(master.2) {
            Ok(doc) => Some(Box::new(doc)),
            Err(error) => {
                log::warn!("icon {id}: {error}");
                None
            }
        };
        *self.docs.write().unwrap_or_else(PoisonError::into_inner).entry(key).or_insert_with(|| parsed.map(|d| &*Box::leak(d)))
    }

    /// The drawing for a slot of `px` pixels: the small one up to 24 if there is one. The
    /// placeholder stands in for a drawing that is not there.
    pub fn doc_for(&'static self, master: &str, px: u32) -> Option<&'static Doc> {
        let one = |id: &str| {
            let added = self.added.read().unwrap_or_else(PoisonError::into_inner).get(id).copied();
            added.or_else(|| if px <= 24 { self.master_doc(id, true) } else { None }).or_else(|| self.master_doc(id, false))
        };
        one(master).or_else(|| one(PLACEHOLDER))
    }

    fn ramp(&self, accent: Option<usize>, role: usize) -> Option<&(usize, [u8; 3], [u8; 3])> {
        self.data.accents.get(accent?)?.iter().find(|r| r.0 == role)
    }

    /// The colour of a role; magenta for one the set does not have.
    pub fn role_rgb(&self, look: Look, role: usize) -> [u8; 3] {
        const MAGENTA: [u8; 3] = [255, 0, 255];
        let Some(&name) = self.data.role_names.get(role) else { return MAGENTA };
        let base = || self.data.palette[usize::from(look.dark)].get(role).copied().unwrap_or(MAGENTA);
        if let Some(accent) = look.accent {
            let group = match look.vision {
                ColorVision::Off => None,
                ColorVision::Protan | ColorVision::Deutan => Some("red-green"),
                ColorVision::Tritan => Some("blue-yellow"),
            };
            let variant = group.and_then(|g| self.data.accent_variants.iter().find(|v| v.0 == g && v.1 == accent && v.2 == role));
            if let Some(v) = variant {
                return if look.dark { v.4 } else { v.3 };
            }
        }
        if let Some(palette) = look.palette {
            let shade = name.strip_prefix("active-").and_then(|n| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(1));
            // Slot 0 is "no accent".
            let slot = look.accent.map_or(0, |a| a.saturating_add(1));
            if let Some(colour) = shade.and_then(|s| palette.accents.get(slot)?.as_ref()?.get(s).copied()) {
                return colour;
            }
            if self.ramp(look.accent, role).is_none()
                && let Some(colour) = palette.roles.get(role).copied().flatten()
            {
                return colour;
            }
        }
        if name != "guide"
            && let Some(ramp) = self.ramp(look.accent, role)
        {
            return if look.dark { ramp.2 } else { ramp.1 };
        }
        base()
    }

    pub(super) fn role_index(&self, name: &str) -> Option<usize> {
        self.data.role_names.iter().position(|n| *n == name)
    }

    pub fn role_colour(&self, name: &str, look: Look) -> Color32 {
        if name == "gap" {
            return Color32::TRANSPARENT;
        }
        match self.role_index(name) {
            Some(role) => rgb(self.role_rgb(look, role)),
            None => Color32::from_rgb(255, 0, 255),
        }
    }

    /// The main colour of an icon.
    pub fn primary(&'static self, name: &str, dark: bool, vision: ColorVision) -> Color32 {
        let look = Look::themed(dark, self.resolve(name).accent, vision);
        self.role_colour("active-3", look)
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
