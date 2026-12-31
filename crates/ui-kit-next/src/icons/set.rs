// SPDX-License-Identifier: MIT OR Apache-2.0
//! Static and runtime icon registry: name resolution, SVG document caching, and colour role lookup.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock, PoisonError};

use egui::Color32;
use torno_theme::ColorVision;

use super::audit;
use super::render::Look;
use super::svg::Doc;

/// Maximum number of colour roles supported in a theme palette.
pub const MAX_ROLES: usize = 32;
/// Maximum number of distinct accent ramps supported in a theme palette.
pub const MAX_ACCENTS: usize = 16;
/// Upper bound on runtime-registered custom SVG icons per [`IconSet`].
pub const MAX_ADDED: usize = 1024;
/// Maximum byte length allowed for a runtime-registered SVG source string.
pub const MAX_ADDED_BYTES: usize = 65_536;
/// Reserved master name used when an icon lookup misses or fails to parse.
pub const PLACEHOLDER: &str = "placeholder";

const MAX_NAME_LEN: usize = 256;
const MAX_CACHE_ENTRIES: usize = 4096;
const SMALL_PX_THRESHOLD: u32 = 24;
const SMALL_FAMILY: &str = "small";
const FALLBACK_RGB: [u8; 3] = [255, 0, 255];

static INSTALLED_SET: OnceLock<&'static IconSet> = OnceLock::new();
static EMPTY_SET: IconSet = IconSet::new(IconData::EMPTY);

/// Static artwork, aliases, and colour role tables compiled into an application.
#[derive(Clone, Copy)]
pub struct IconData {
    /// Ordered role names (e.g. `"ink"`, `"active-1"`).
    pub role_names: &'static [&'static str],
    /// Source hex tokens paired with each role name for SVG parsing.
    pub role_source_hex: &'static [&'static str],
    /// Base `[light, dark]` RGB palettes indexed by role.
    pub palette: [&'static [[u8; 3]]; 2],
    /// Accent ramp names indexed by accent ID.
    pub accent_names: &'static [&'static str],
    /// Per-accent overrides as `(role_idx, light_rgb, dark_rgb)`.
    pub accents: &'static [&'static [(usize, [u8; 3], [u8; 3])]],
    /// Colour-vision overrides as `(vision_group, accent_idx, role_idx, light_rgb, dark_rgb)`.
    pub accent_variants: &'static [(&'static str, usize, usize, [u8; 3], [u8; 3])],
    /// Built-in SVG masters as `(id, family, svg_source)`.
    pub masters: &'static [(&'static str, &'static str, &'static str)],
    /// Aliases mapping `(alias_name, master_id, optional_accent_name)`.
    pub aliases: &'static [(&'static str, &'static str, &'static str)],
    /// Default accent assignments as `(icon_or_master_name, accent_name)`.
    pub icon_accents: &'static [(&'static str, &'static str)],
    /// Name of the accent ramp used for destructive actions.
    pub danger_accent: &'static str,
}

impl IconData {
    /// Empty icon table with no masters, aliases, or palette entries.
    pub const EMPTY: Self = Self {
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

/// Optional host-supplied overlay extending a base [`IconData`] set.
#[derive(Clone, Copy)]
pub struct IconExtension {
    /// Additional or overriding SVG masters as `(id, family, svg_source)`.
    pub masters: &'static [(&'static str, &'static str, &'static str)],
    /// Additional aliases checked before base aliases.
    pub aliases: &'static [(&'static str, &'static str, &'static str)],
    /// Additional icon-to-accent assignments checked before base entries.
    pub icon_accents: &'static [(&'static str, &'static str)],
}

impl IconExtension {
    /// Empty extension containing no overrides.
    pub const NONE: Self = Self { masters: &[], aliases: &[], icon_accents: &[] };
}

/// Outcome of resolving an icon name against an [`IconSet`].
#[derive(Clone, Copy, Debug)]
pub struct Resolved {
    /// Canonical master identifier to rasterize.
    pub master: &'static str,
    /// Optional accent ramp index applied to the icon.
    pub accent: Option<usize>,
    /// True when the requested name could not be found and fell back to [`PLACEHOLDER`].
    pub placeholder: bool,
}

#[derive(Default)]
struct RuntimeState {
    added: HashMap<&'static str, &'static Doc>,
    resolutions: HashMap<String, Resolved>,
    parsed_docs: HashMap<(&'static str, bool), Option<&'static Doc>>,
}

/// Process-lifetime icon catalogue combining static data, an optional extension, and cached parsed SVGs.
pub struct IconSet {
    data: IconData,
    extension: IconExtension,
    runtime: OnceLock<Mutex<RuntimeState>>,
}

/// Registers the process-wide default [`IconSet`].
///
/// Re-installing the exact same static reference is a no-op; attempting to install a different
/// set logs a warning and preserves the first installed set.
pub fn install(set: &'static IconSet) {
    if let Err(other) = INSTALLED_SET.set(set)
        && let Some(existing) = INSTALLED_SET.get()
        && !std::ptr::eq(*existing, other)
    {
        log::warn!("ignoring duplicate icon set installation");
    }
}

/// Returns the installed [`IconSet`], or an empty fallback before [`install`] has been called.
pub fn installed() -> &'static IconSet {
    INSTALLED_SET.get().copied().unwrap_or(&EMPTY_SET)
}

impl IconSet {
    /// Creates an [`IconSet`] backed solely by static `data`.
    pub const fn new(data: IconData) -> Self {
        Self::extended(data, IconExtension::NONE)
    }

    /// Creates an [`IconSet`] layering `extension` above `data`.
    pub const fn extended(data: IconData, extension: IconExtension) -> Self {
        Self { data, extension, runtime: OnceLock::new() }
    }

    /// Underlying base icon table.
    pub fn data(&self) -> &IconData {
        &self.data
    }

    /// Extension overlay layered above [`Self::data`].
    pub fn extension(&self) -> &IconExtension {
        &self.extension
    }

    fn state(&self) -> &Mutex<RuntimeState> {
        self.runtime.get_or_init(|| Mutex::new(RuntimeState::default()))
    }

    /// Parses an SVG string using this set's colour role definitions.
    pub fn parse(&'static self, src: &str) -> Result<Doc, String> {
        super::svg::parse(self, src)
    }

    /// Registers a runtime SVG icon under `name`.
    ///
    /// Re-adding an already registered runtime name validates `src` and retains the original drawing.
    pub fn add(&'static self, name: &str, src: &str) -> Result<(), String> {
        if src.len() > MAX_ADDED_BYTES {
            return Err(format!("icon source exceeds {MAX_ADDED_BYTES} bytes"));
        }
        if name.is_empty() || name.len() > MAX_NAME_LEN || name == PLACEHOLDER {
            return Err(format!("invalid runtime icon name {name:?}"));
        }

        let already_runtime = {
            let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.added.contains_key(name)
        };
        if already_runtime {
            let _ = self.parse(src)?;
            return Ok(());
        }

        let existing = self.resolve_static(name);
        if !existing.placeholder {
            return Err(format!("icon {name:?} is already defined in the static set"));
        }

        let parsed = self.parse(src)?;
        let mut guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
        if guard.added.contains_key(name) {
            return Ok(());
        }
        if guard.added.len() >= MAX_ADDED {
            return Err(format!("runtime icon limit ({MAX_ADDED}) reached"));
        }

        let leaked_name: &'static str = Box::leak(name.to_owned().into_boxed_str());
        let leaked_doc: &'static Doc = Box::leak(Box::new(parsed));
        guard.added.insert(leaked_name, leaked_doc);
        guard.resolutions.clear();
        Ok(())
    }

    /// Looks up the index of an accent ramp by name.
    pub fn accent_index(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.data.accent_names.iter().position(|&candidate| candidate == name)
    }

    /// Returns true if `id` matches any static, extension, or runtime master.
    pub fn has_master(&'static self, id: &str) -> bool {
        if self.extension.masters.iter().any(|&(m, _, _)| m == id) || self.data.masters.iter().any(|&(m, _, _)| m == id) {
            return true;
        }
        let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.added.contains_key(id)
    }

    /// Returns all unique master identifiers (extension, base, and runtime) in sorted order.
    pub fn master_ids(&'static self) -> Vec<&'static str> {
        let mut ids = BTreeSet::new();
        for &(id, _, _) in self.extension.masters.iter().chain(self.data.masters.iter()) {
            ids.insert(id);
        }
        let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
        for &id in guard.added.keys() {
            ids.insert(id);
        }
        ids.into_iter().collect()
    }

    /// Resolves `name` to a master identifier, optional accent index, and placeholder status.
    pub fn resolve(&'static self, name: &str) -> Resolved {
        let resolved = if name.len() <= MAX_NAME_LEN {
            let cached = {
                let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
                guard.resolutions.get(name).copied()
            };
            match cached {
                Some(hit) => hit,
                None => {
                    let computed = self.resolve_uncached(name);
                    let mut guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
                    if guard.resolutions.len() >= MAX_CACHE_ENTRIES {
                        guard.resolutions.clear();
                    }
                    guard.resolutions.insert(name.to_owned(), computed);
                    computed
                }
            }
        } else {
            self.resolve_uncached(name)
        };

        audit::record(name, resolved.master, resolved.placeholder);
        resolved
    }

    fn resolve_uncached(&'static self, name: &str) -> Resolved {
        if name == PLACEHOLDER {
            return Resolved { master: PLACEHOLDER, accent: None, placeholder: true };
        }
        let runtime_key = {
            let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.added.get_key_value(name).map(|(&key, _)| key)
        };
        if let Some(master) = runtime_key {
            return Resolved { master, accent: self.lookup_icon_accent(name, master), placeholder: false };
        }
        self.resolve_static(name)
    }

    fn resolve_static(&self, name: &str) -> Resolved {
        let shadowed_by_ext_master = self.extension.masters.iter().any(|&(m, _, _)| m == name);
        let alias_match = self
            .extension
            .aliases
            .iter()
            .find(|&&(alias, _, _)| alias == name)
            .or_else(|| if shadowed_by_ext_master { None } else { self.data.aliases.iter().find(|&&(alias, _, _)| alias == name) });

        let (target_name, alias_accent) = match alias_match {
            Some(&(_, target, accent_name)) => (target, self.accent_index(accent_name)),
            None => (name, None),
        };

        let found_master = self.extension.masters.iter().chain(self.data.masters.iter()).find(|&&(id, _, _)| id == target_name).map(|&(id, _, _)| id);

        match found_master {
            Some(master) => {
                // An alias that names no accent is the same drawing in the base colours, whatever
                // its master wears.
                let accent = alias_accent.or_else(|| self.lookup_icon_accent(name, if alias_match.is_some() { name } else { master }));
                Resolved { master, accent, placeholder: false }
            }
            None => Resolved { master: PLACEHOLDER, accent: None, placeholder: true },
        }
    }

    fn lookup_icon_accent(&self, name: &str, master: &str) -> Option<usize> {
        let find_for = |key: &str| {
            self.extension
                .icon_accents
                .iter()
                .chain(self.data.icon_accents.iter())
                .find(|&&(entry, _)| entry == key)
                .and_then(|&(_, accent_name)| self.accent_index(accent_name))
        };
        find_for(name).or_else(|| if master == name { None } else { find_for(master) })
    }

    /// Returns the parsed SVG [`Doc`] for `master` at pixel size `px`, falling back to [`PLACEHOLDER`].
    pub fn doc_for(&'static self, master: &str, px: u32) -> Option<&'static Doc> {
        {
            let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(&doc) = guard.added.get(master) {
                return Some(doc);
            }
        }
        let prefer_small = px <= SMALL_PX_THRESHOLD;
        if let Some(doc) = self.cached_master_doc(master, prefer_small) {
            return Some(doc);
        }
        if master != PLACEHOLDER {
            return self.cached_master_doc(PLACEHOLDER, prefer_small);
        }
        None
    }

    fn cached_master_doc(&'static self, master: &str, prefer_small: bool) -> Option<&'static Doc> {
        let static_id = self.find_master_entry(master, prefer_small).map(|(id, _)| id)?;
        {
            let guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(&cached) = guard.parsed_docs.get(&(static_id, prefer_small)) {
                return cached;
            }
        }

        let source = self.find_master_entry(master, prefer_small).map(|(_, src)| src)?;
        let parsed = match self.parse(source) {
            Ok(doc) => Some(&*Box::leak(Box::new(doc))),
            Err(err) => {
                log::warn!("failed to parse icon master {static_id:?}: {err}");
                None
            }
        };

        let mut guard = self.state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.parsed_docs.insert((static_id, prefer_small), parsed);
        parsed
    }

    fn find_master_entry(&self, master: &str, prefer_small: bool) -> Option<(&'static str, &'static str)> {
        let all = || self.extension.masters.iter().chain(self.data.masters.iter());
        if prefer_small && let Some(&(id, _, src)) = all().find(|&&(id, fam, _)| id == master && fam == SMALL_FAMILY) {
            return Some((id, src));
        }
        all()
            .find(|&&(id, fam, _)| id == master && fam != SMALL_FAMILY)
            .or_else(|| all().find(|&&(id, _, _)| id == master))
            .map(|&(id, _, src)| (id, src))
    }

    /// Resolves the RGB colour for `role` under `look` (dark mode, accent, vision deficiency, and theme palette).
    pub fn role_rgb(&self, look: Look, role: usize) -> [u8; 3] {
        let Some(&role_name) = self.data.role_names.get(role) else {
            return FALLBACK_RGB;
        };

        if let Some(accent) = look.accent
            && let Some(group) = vision_group_name(look.vision)
            && let Some(&(_, _, _, light_rgb, dark_rgb)) =
                self.data.accent_variants.iter().find(|&&(grp, acc, r, _, _)| grp == group && acc == accent && r == role)
        {
            return if look.dark { dark_rgb } else { light_rgb };
        }

        let accent_override = if role_name == "guide" {
            None
        } else {
            look.accent
                .and_then(|acc| self.data.accents.get(acc))
                .and_then(|entries| entries.iter().find(|&&(r, _, _)| r == role))
                .map(|&(_, light_rgb, dark_rgb)| if look.dark { dark_rgb } else { light_rgb })
        };

        if let Some(palette) = look.palette {
            if let Some(shade_idx) = active_shade_index(role_name) {
                let slot = look.accent.map_or(0, |acc| acc + 1);
                if let Some(Some(shades)) = palette.accents.get(slot)
                    && let Some(&rgb) = shades.get(shade_idx)
                {
                    return rgb;
                }
            } else if accent_override.is_none()
                && let Some(Some(rgb)) = palette.roles.get(role)
            {
                return *rgb;
            }
        }

        if let Some(rgb) = accent_override {
            return rgb;
        }

        let table = self.data.palette[usize::from(look.dark)];
        table.get(role).copied().unwrap_or(FALLBACK_RGB)
    }

    pub(super) fn role_index(&self, name: &str) -> Option<usize> {
        self.data.role_names.iter().position(|&candidate| candidate == name)
    }

    /// Resolves a named role into an egui [`Color32`].
    ///
    /// `"gap"` maps to [`Color32::TRANSPARENT`]; unknown names produce magenta.
    pub fn role_colour(&self, name: &str, look: Look) -> Color32 {
        if name == "gap" {
            return Color32::TRANSPARENT;
        }
        let Some(idx) = self.role_index(name) else {
            return Color32::from_rgb(FALLBACK_RGB[0], FALLBACK_RGB[1], FALLBACK_RGB[2]);
        };
        let [r, g, b] = self.role_rgb(look, idx);
        Color32::from_rgb(r, g, b)
    }

    /// Returns the primary (`"active-3"`) accent colour for icon `name` under the requested theme look.
    pub fn primary(&'static self, name: &str, dark: bool, vision: ColorVision) -> Color32 {
        let resolved = self.resolve(name);
        let look = Look::themed(dark, resolved.accent, vision);
        self.role_colour("active-3", look)
    }
}

fn vision_group_name(vision: ColorVision) -> Option<&'static str> {
    match vision {
        ColorVision::Off => None,
        ColorVision::Protan | ColorVision::Deutan => Some("red-green"),
        ColorVision::Tritan => Some("blue-yellow"),
    }
}

fn active_shade_index(role_name: &str) -> Option<usize> {
    let suffix = role_name.strip_prefix("active-")?;
    let one_based: usize = suffix.parse().ok()?;
    one_based.checked_sub(1)
}
