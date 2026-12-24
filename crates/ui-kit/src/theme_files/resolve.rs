//! From a theme and the values of its options to the tokens the app draws with.

use super::inventory::{AXES, MOST_RADIUS, OLD_AXES, radius, slot};
use super::model::{OptionEffect, OptionValue, ThemeFile, ThemeLayer};
use super::options::{Values, checked, effective_values, is_active};
use super::read::{colours_for, parse_borders, parse_icon_palette};
use crate::icons::Palette;
use egui::Color32;
use serde_json::Value;
use std::collections::BTreeMap;
use torno_theme::Tokens;

/// The tables of a theme with those of its overlays over them.
///
/// The preferences keep themes as text, where a person can change them, so what cannot be read is
/// passed over here instead of refused.
struct Tables {
    dark: bool,
    colours: BTreeMap<String, Vec<Color32>>,
    radii: BTreeMap<String, u8>,
    borders: BTreeMap<String, Value>,
    icons: BTreeMap<String, Value>,
}

impl Tables {
    fn of(theme: &ThemeFile) -> Self {
        Self {
            dark: theme.base.is_dark(),
            colours: readable(&theme.colors),
            radii: theme.radii.clone(),
            borders: theme.borders.clone(),
            icons: theme.icon_palette.clone(),
        }
    }

    fn cover(&mut self, over: ThemeLayer) {
        self.colours.extend(readable(&over.colors));
        self.radii.extend(over.radii);
        self.borders.extend(over.borders);
        self.icons.extend(over.icon_palette);
    }

    fn tokens(&self) -> Tokens {
        let mut tokens = if self.dark { Tokens::dark() } else { Tokens::light() };
        for (name, colours) in &self.colours {
            set(&mut tokens, name, colours);
        }
        for (name, size) in self.radii.iter().filter(|(_, size)| **size <= MOST_RADIUS) {
            if let Some(corner) = radius(&mut tokens, name) {
                *corner = *size;
            }
        }
        tokens.borders = parse_borders(&self.borders).unwrap_or_default();
        self.follow(&mut tokens);
        tokens
    }

    /// Some colours are those of another token until the theme sets them.
    fn follow(&self, tokens: &mut Tokens) {
        let own = |name: &str| self.colours.contains_key(name);
        if !own("form_primary_fill") {
            tokens.form_primary_fill = tokens.form_primary;
        }
        if !own("sketch_conflict") {
            tokens.sketch_conflict = tokens.error;
        }
        // Lines on a surface are fainter than its edges, half way to the surface.
        if !own("isoparm") && (own("body") || own("body_edge")) {
            tokens.isoparm = tokens.body_edge.lerp_to_gamma(tokens.body, 0.5);
        }
        if !own("file_background") && !self.colours.is_empty() {
            tokens.file_background = tokens.panel;
        }
    }
}

/// The colours of a table that can be read. A list for the three axes is put in each of them,
/// unless the table also sets it alone.
fn readable(table: &BTreeMap<String, Value>) -> BTreeMap<String, Vec<Color32>> {
    let mut probe = Tokens::light();
    let mut read = |name: &str| colours_for(&mut probe, name, table.get(name)?)?.ok();
    let mut colours = BTreeMap::new();
    for list in OLD_AXES {
        for (axis, colour) in AXES.into_iter().zip(read(list).into_iter().flatten()) {
            colours.insert(axis.to_owned(), vec![colour]);
        }
    }
    for name in table.keys().filter(|name| !OLD_AXES.contains(&name.as_str())) {
        if let Some(own) = read(name) {
            colours.insert(name.clone(), own);
        }
    }
    colours
}

fn set(tokens: &mut Tokens, name: &str, colours: &[Color32]) {
    if let Some(token) = slot(tokens, name)
        && token.len() == colours.len()
    {
        token.copy_from_slice(colours);
    }
}

/// The tables of a theme with the overlays that are on for `values`.
fn tables(theme: &ThemeFile, values: &Values) -> Tables {
    let mut tables = Tables::of(theme);
    let (options, overlays) = checked(theme);
    for overlay in overlays {
        if is_active(overlay.when.option(), &options, values) && overlay.when.is_met(values) {
            tables.cover(overlay.values);
        }
    }
    tables
}

/// The tokens of a theme without its options.
pub fn resolve_base(theme: &ThemeFile) -> Tokens {
    Tables::of(theme).tokens()
}

/// The tokens of a theme whose options nobody has changed.
pub fn resolve(theme: &ThemeFile) -> Tokens {
    resolve_with(theme, &Values::new())
}

/// The tokens of a theme with the saved values of its options.
pub fn resolve_with(theme: &ThemeFile, saved: &Values) -> Tokens {
    resolve_for_tab(theme, saved, None)
}

/// The tokens of a theme while the ribbon tab `tab` is chosen. The brightness and the opacity come
/// last, so that they are also those of the grounds of the tab.
pub fn resolve_for_tab(theme: &ThemeFile, saved: &Values, tab: Option<&str>) -> Tokens {
    let (values, _) = effective_values(theme, saved);
    let mut tokens = tables(theme, &values).tokens();

    let grounds = tab.filter(|_| crate::theme_options::tab_settings(theme, &values).0).and_then(|tab| grounds(theme, tab)).unwrap_or_default();
    for (name, colours) in &grounds {
        set(&mut tokens, name, colours);
    }

    let (options, _) = checked(theme);
    for option in options.iter().filter(|option| option.effect == Some(OptionEffect::SurfaceBrightness)) {
        if let Some(OptionValue::Num(percent)) = values.get(&option.id)
            && is_active(&option.id, &options, &values)
        {
            tokens.apply_surface_brightness(*percent);
        }
    }
    crate::theme_options::apply(theme, &values, &mut tokens);
    if grounds.contains_key("panel") {
        tokens.protect_tab_panel();
    }
    tokens
}

/// The grounds of a tab, if those of every tab can be read.
fn grounds(theme: &ThemeFile, tab: &str) -> Option<BTreeMap<String, Vec<Color32>>> {
    let mut fresh = ThemeFile::default();
    fresh.set_tabs(&serde_json::json!({"tabs": theme.tabs})).ok()?;
    fresh.tabs.get(tab).map(readable)
}

/// The colours a theme gives the icons. `None`: they keep their own.
pub fn resolve_icon_palette(theme: &ThemeFile, saved: &Values) -> Option<Palette> {
    parse_icon_palette(&tables(theme, &effective_values(theme, saved).0).icons).unwrap_or_default()
}
