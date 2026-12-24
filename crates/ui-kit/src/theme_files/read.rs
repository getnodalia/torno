//! Reading a theme file. One with anything wrong in it is refused whole, and the error names the
//! setting to look at.

use super::colour::colors_of;
use super::inventory::{MOST_RADIUS, OLD_AXES, RADII, renamed, slot};
use super::model::{Base, ThemeFile, ThemeLayer, first_level};
use super::options::{read_options, read_overlays};
use super::shelf::slug;
use super::table::Table;
use super::{FORMAT, MAX_BYTES, MAX_COLORS};
use crate::icons::Palette;
use egui::{Color32, Stroke};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use torno_theme::{Bevel, Borders, InsetBorder, Tokens};

/// The most characters the name of a theme can have.
const LONGEST_NAME: usize = 80;
/// The most wrong settings one error tells.
const MOST_ERRORS: usize = 8;
/// The widest border, and the widest edge of a bevel.
const WIDEST_BORDER: f32 = 4.0;
const WIDEST_BEVEL: f32 = 2.0;
/// The farthest an inner border can be from the outer one.
const WIDEST_GAP: f32 = 12.0;
/// The grounds a ribbon tab can have of its own.
const TAB_GROUNDS: [&str; 3] = ["panel", "viewport_top", "viewport_bottom"];
/// The first level at which an option can have an effect.
const LEVEL_OF_EFFECTS: u64 = 2;

/// The theme a text has.
pub fn parse(text: &str) -> Result<ThemeFile, String> {
    if text.len() > MAX_BYTES {
        return Err(too_big());
    }
    let value = serde_json::from_str(text).map_err(|error| format!("not a theme file: {error}"))?;
    from_value(&value)
}

pub(super) fn too_big() -> String {
    format!("a theme file is at most {} KiB", MAX_BYTES / 1024)
}

/// The theme in a JSON value.
pub fn from_value(value: &Value) -> Result<ThemeFile, String> {
    read(value, StrangeTabs::Refuse)
}

/// What to do with a ribbon tab this app does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StrangeTabs {
    Refuse,
    /// For the themes that come with the app's look, which another app may have with other tabs.
    Skip,
}

pub(super) fn read(value: &Value, strange: StrangeTabs) -> Result<ThemeFile, String> {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    if text("format") != Some(FORMAT) {
        return Err(format!("not a theme file: `format` must be \"{FORMAT}\""));
    }
    let name = text("name").unwrap_or_default().trim();
    if !(1..=LONGEST_NAME).contains(&name.chars().count()) {
        return Err(format!("`name` must be 1 to {LONGEST_NAME} characters"));
    }
    let base = match text("base") {
        Some("light") => Base::Light,
        Some("dark") => Base::Dark,
        _ => return Err("`base` must be \"dark\" or \"light\"".into()),
    };
    let requires = value.get("requires").map_or(Ok(first_level()), |level| level.as_u64().ok_or("`requires` must be a whole number, 0 or more"))?;
    let ThemeLayer { colors, radii, borders, icon_palette } = read_layer(value)?;
    let tabs = read_tabs(value.get("tabs"), strange)?;
    let mut theme =
        ThemeFile { id: slug(name), name: name.to_owned(), base, colors, radii, borders, icon_palette, tabs, requires, ..ThemeFile::default() };
    theme.set_option_tables(value)?;
    Ok(theme)
}

impl ThemeFile {
    /// Takes the tabs of `source`, or none of them if one is wrong.
    pub fn set_tabs(&mut self, source: &Value) -> Result<(), String> {
        self.tabs = read_tabs(source.get("tabs"), StrangeTabs::Refuse)?;
        Ok(())
    }

    /// Takes the options and overlays of `source`, or leaves both as they are if one is wrong.
    pub fn set_option_tables(&mut self, source: &Value) -> Result<(), String> {
        let (options, overlays) = if self.needs_newer() {
            // They may be written in a way this version cannot read.
            Default::default()
        } else {
            let options = read_options(source.get("options"))?;
            let overlays = read_overlays(source.get("overlays"), &options)?;
            (options, overlays)
        };
        if self.requires < LEVEL_OF_EFFECTS && options.iter().any(|option| option.effect.is_some()) {
            return Err(format!("option effects need `requires` to be at least {LEVEL_OF_EFFECTS}"));
        }
        (self.options, self.overlays) = (options, overlays);
        Ok(())
    }

    /// Whether every radius is one a file could have.
    pub fn validate_radii(&self) -> Result<(), String> {
        self.radii.iter().try_for_each(|(name, size)| check_radius(name, Some(u64::from(*size))).map(drop))
    }
}

fn check_radius(name: &str, size: Option<u64>) -> Result<u8, String> {
    if !RADII.contains(&name) {
        return Err(format!("`radii.{name}` is not a theme radius"));
    }
    size.and_then(|size| u8::try_from(size).ok())
        .filter(|size| *size <= MOST_RADIUS)
        .ok_or_else(|| format!("`radii.{name}` must be a whole number from 0 to {MOST_RADIUS}"))
}

/// The object `name` of a file, or an empty one if it has none.
fn object<'a>(source: &'a Value, name: &str) -> Result<Option<&'a Map<String, Value>>, String> {
    source.get(name).map(|value| value.as_object().ok_or_else(|| format!("`{name}` must be an object"))).transpose()
}

fn owned(values: Option<&Map<String, Value>>) -> BTreeMap<String, Value> {
    values.into_iter().flatten().map(|(name, value)| (name.clone(), value.clone())).collect()
}

/// The tables a theme and an overlay both have.
pub(super) fn read_layer(source: &Value) -> Result<ThemeLayer, String> {
    let given = object(source, "colors")?;
    if given.is_some_and(|given| given.len() > MAX_COLORS) {
        return Err(format!("`colors` has more than {MAX_COLORS} entries"));
    }
    let colors = up_to_date(given);
    let mut probe = Tokens::light();
    let mut errors: Vec<String> = colors
        .iter()
        .filter_map(|(name, value)| match colours_for(&mut probe, name, value) {
            None => Some(format!("`{name}` is not a theme colour")),
            Some(Err(error)) => Some(format!("`{name}` {error}")),
            Some(Ok(_)) => None,
        })
        .collect();

    let given = object(source, "radii")?;
    if given.is_some_and(|given| given.len() > RADII.len()) {
        return Err(format!("`radii` has more than {} entries", RADII.len()));
    }
    let mut radii = BTreeMap::new();
    for (name, value) in given.into_iter().flatten() {
        match check_radius(name, value.as_u64()) {
            Ok(size) => _ = radii.insert(name.clone(), size),
            Err(error) => errors.push(error),
        }
    }
    if !errors.is_empty() {
        errors.truncate(MOST_ERRORS);
        return Err(errors.join("; "));
    }

    let borders = owned(object(source, "borders")?);
    parse_borders(&borders)?;
    let icon_palette = owned(object(source, "icon_palette")?);
    parse_icon_palette(&icon_palette)?;
    Ok(ThemeLayer { colors, radii, borders, icon_palette })
}

/// The colours of a file by the names they have now. One it also has by its new name keeps that.
fn up_to_date(given: Option<&Map<String, Value>>) -> BTreeMap<String, Value> {
    let mut colors = BTreeMap::new();
    for (name, value) in given.into_iter().flatten() {
        match renamed(name) {
            Some(now) if now == name => _ = colors.insert(name.clone(), value.clone()),
            Some(now) => _ = colors.entry(now.to_owned()).or_insert_with(|| value.clone()),
            None => {}
        }
    }
    colors
}

/// The colours `value` has for the name `name`: those of its token, or of the three axes. `None`
/// if nothing has that name.
pub(super) fn colours_for(probe: &mut Tokens, name: &str, value: &Value) -> Option<Result<Vec<Color32>, String>> {
    let len = if OLD_AXES.contains(&name) { 3 } else { slot(probe, name)?.len() };
    // The app's mark had an outline once, as a last colour.
    if name == "logo"
        && let Value::Array(items) = value
        && items.len() == len + 1
        && let Some(faces) = items.get(..len)
    {
        return Some(colors_of(&Value::Array(faces.to_vec()), len));
    }
    Some(colors_of(value, len))
}

fn read_tabs(source: Option<&Value>, strange: StrangeTabs) -> Result<BTreeMap<String, BTreeMap<String, Value>>, String> {
    let Some(source) = source else { return Ok(BTreeMap::new()) };
    let given = Table::new("tabs", source)?;
    let ours = torno_theme::installed_tabs();
    if strange == StrangeTabs::Refuse && given.len() > ours.names().len() {
        return Err("`tabs` has too many entries".into());
    }
    let mut tabs = BTreeMap::new();
    for (tab, grounds) in given.iter() {
        let known = ours.contains(tab);
        if !known && strange == StrangeTabs::Refuse {
            return Err(format!("`tabs.{tab}` is not a ribbon tab"));
        }
        let grounds = Table::new(format!("tabs.{tab}"), grounds)?;
        if let Some((name, _)) = grounds.iter().find(|(name, _)| !TAB_GROUNDS.contains(&name.as_str())) {
            return Err(format!("`tabs.{tab}.{name}` is not a tab surface"));
        }
        let mut kept = BTreeMap::new();
        for (name, value) in grounds.iter() {
            grounds.colour(name)?;
            kept.insert(name.clone(), value.clone());
        }
        if known {
            tabs.insert(tab.clone(), kept);
        }
    }
    Ok(tabs)
}

/// The borders a table describes.
pub fn parse_borders(values: &BTreeMap<String, Value>) -> Result<Borders, String> {
    let mut borders = Borders::default();
    for (role, value) in values {
        let border = Table::new(format!("borders.{role}"), value)?;
        if role == "bevel" {
            borders.bevel = Some(read_bevel(&border)?);
            continue;
        }
        let stroke = || -> Result<Stroke, String> { Ok(Stroke::new(border.number_in("width", 0.0..=WIDEST_BORDER)?, border.colour("color")?)) };
        let plain = || border.only(&["width", "color"]).and_then(|()| stroke());
        match role.as_str() {
            "primary" => borders.primary = Some(plain()?),
            "tertiary" => borders.tertiary = Some(plain()?),
            "container" => borders.container = Some(plain()?),
            "control" => borders.control = Some(plain()?),
            "secondary" => {
                border.only(&["width", "color", "pattern"])?;
                borders.secondary_dotted = match border.get("pattern").map(Value::as_str) {
                    None | Some(Some("solid")) => false,
                    Some(Some("dotted")) => true,
                    Some(_) => return Err(border.wrong("pattern", "be solid or dotted")),
                };
                borders.secondary = Some(stroke()?);
            }
            "primary_inset" => {
                border.only(&["width", "color", "gap"])?;
                borders.primary_inset = Some(InsetBorder { stroke: stroke()?, gap: border.number_in("gap", 0.0..=WIDEST_GAP)? });
            }
            _ => return Err(format!("`borders.{role}` is not a border role")),
        }
    }
    Ok(borders)
}

fn read_bevel(border: &Table<'_>) -> Result<Bevel, String> {
    border.only(&["width", "highlight", "light", "shadow", "dark_shadow"])?;
    let width = border.number_in("width", 0.0..=WIDEST_BEVEL)?;
    if width == 0.0 {
        return Err(border.wrong("width", "be more than 0"));
    }
    Ok(Bevel {
        width,
        highlight: border.colour("highlight")?,
        light: border.colour("light")?,
        shadow: border.colour("shadow")?,
        dark_shadow: border.colour("dark_shadow")?,
    })
}

/// The colours a table gives the icons: one for a role, three for an accent. They are opaque, as
/// the parts of an icon are drawn over one another. `None`: they keep their own.
pub fn parse_icon_palette(values: &BTreeMap<String, Value>) -> Result<Option<Palette>, String> {
    if values.is_empty() {
        return Ok(None);
    }
    let icons = crate::icons::installed().data();
    let mut palette = Palette::default();
    for (name, value) in values {
        let wrong = |what: String| format!("`icon_palette.{name}` {what}");
        let read = |len: usize| -> Result<Vec<[u8; 3]>, String> {
            let colours = colors_of(value, len).map_err(wrong)?;
            if colours.iter().any(|colour| !colour.is_opaque()) {
                return Err(wrong("must be opaque".into()));
            }
            Ok(colours.iter().map(|colour| [colour.r(), colour.g(), colour.b()]).collect())
        };
        let accent = accents().position(|accent| accent == name);
        // The gap between two parts is where nothing is drawn.
        let role = icons.role_names.iter().position(|role| role == name && *role != "gap");
        if let Some(accent) = accent.and_then(|at| palette.accents.get_mut(at)) {
            *accent = <[_; 3]>::try_from(read(3)?).ok();
        } else if let Some(role) = role.and_then(|at| palette.roles.get_mut(at)) {
            *role = read(1)?.pop();
        } else {
            return Err(wrong("is not a part of an icon".into()));
        }
    }
    Ok(Some(palette))
}

/// The accents of the icons, by the name a file has for each.
pub(super) fn accents() -> impl Iterator<Item = &'static str> {
    std::iter::once("solid").chain(crate::icons::installed().data().accent_names.iter().copied())
}
