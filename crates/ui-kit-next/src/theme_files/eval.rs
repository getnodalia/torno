// SPDX-License-Identifier: MIT OR Apache-2.0
//! Option ordering, saved preference sanitization, overlay evaluation, and token resolution.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use torno_theme::Tokens;

use super::MAX_OPTIONS;
use super::color_codec::colors_of;
use super::parser::{options_and_overlays_valid, parse_borders, parse_icon_palette, validate_tabs_in_memory};
use super::schema::{Condition, OptionDef, OptionEffect, OptionKind, OptionNotice, OptionNoticeKind, OptionValue, ThemeFile};
use super::slots::{AXIS_TARGETS, active_key_len, apply_radius, is_retired_key, navigator_alias_target, slot};
use crate::icons::Palette;

/// Canonical ordering of standard top-level options (their children follow immediately).
const STANDARD_TOP_LEVEL: [&str; 3] = ["opacity", "blur", "tab_colours"];

/// Returns declared options in UI display order: standard top-level options first (each followed
/// by its child chain), then remaining custom top-level options in declaration order.
pub fn ordered_options(theme: &ThemeFile) -> Vec<&OptionDef> {
    if !options_and_overlays_valid(theme) {
        return Vec::new();
    }
    let mut child_of: BTreeMap<&str, &OptionDef> = BTreeMap::new();
    for opt in &theme.options {
        if let Some(parent) = opt.parent.as_deref() {
            child_of.insert(parent, opt);
        }
    }

    let mut ordered = Vec::with_capacity(theme.options.len());
    let mut visited = BTreeSet::new();

    for std_id in STANDARD_TOP_LEVEL {
        if let Some(root) = theme.options.iter().find(|o| o.id == std_id && o.parent.is_none()) {
            append_chain(root, &child_of, &mut visited, &mut ordered);
        }
    }
    for opt in &theme.options {
        if visited.insert(opt.id.as_str()) {
            ordered.push(opt);
        }
    }
    ordered
}

fn append_chain<'a>(root: &'a OptionDef, child_of: &BTreeMap<&'a str, &'a OptionDef>, visited: &mut BTreeSet<&'a str>, out: &mut Vec<&'a OptionDef>) {
    let mut current = Some(root);
    while let Some(opt) = current {
        if !visited.insert(opt.id.as_str()) {
            break;
        }
        out.push(opt);
        current = child_of.get(opt.id.as_str()).copied();
    }
}

/// Sanitizes saved option preferences against `theme.options`, returning effective values and notices.
pub fn effective_values(theme: &ThemeFile, saved: &BTreeMap<String, OptionValue>) -> (BTreeMap<String, OptionValue>, Vec<OptionNotice>) {
    if !options_and_overlays_valid(theme) {
        return (BTreeMap::new(), Vec::new());
    }

    let declared: BTreeSet<&str> = theme.options.iter().map(|opt| opt.id.as_str()).collect();
    let mut notices = Vec::new();

    for key in saved.keys() {
        if !declared.contains(key.as_str()) {
            notices.push(OptionNotice { id: key.clone(), kind: OptionNoticeKind::UnknownOption });
        }
    }

    let mut effective = BTreeMap::new();
    for opt in &theme.options {
        let resolved = match saved.get(&opt.id) {
            None => opt.default_value(),
            Some(saved_val) => sanitize_value(opt, saved_val, &mut notices),
        };
        effective.insert(opt.id.clone(), resolved);
    }

    (effective, notices)
}

fn sanitize_value(opt: &OptionDef, saved: &OptionValue, notices: &mut Vec<OptionNotice>) -> OptionValue {
    match (&opt.kind, saved) {
        (OptionKind::Bool { .. }, OptionValue::Bool(b)) => OptionValue::Bool(*b),
        (OptionKind::Bool { default }, _) => {
            notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::WrongType });
            OptionValue::Bool(*default)
        }
        (OptionKind::Choice { default, values }, OptionValue::Choice(choice)) => {
            if values.iter().any(|c| c.id == *choice) {
                OptionValue::Choice(choice.clone())
            } else {
                notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::UnknownChoice });
                OptionValue::Choice(default.clone())
            }
        }
        (OptionKind::Choice { default, .. }, _) => {
            notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::WrongType });
            OptionValue::Choice(default.clone())
        }
        (OptionKind::Range { default, min, max, .. }, OptionValue::Num(n)) => {
            if !n.is_finite() {
                notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::NonFinite });
                OptionValue::Num(*default)
            } else if *n < *min || *n > *max {
                notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::Clamped });
                OptionValue::Num(n.clamp(*min, *max))
            } else {
                OptionValue::Num(*n)
            }
        }
        (OptionKind::Range { default, .. }, _) => {
            notices.push(OptionNotice { id: opt.id.clone(), kind: OptionNoticeKind::WrongType });
            OptionValue::Num(*default)
        }
    }
}

/// Resolves only the theme's base tables (no overlays, tab overrides, brightness, or opacity).
pub fn resolve_base(theme: &ThemeFile) -> Tokens {
    let mut canonical_colors = BTreeMap::new();
    merge_color_layer(&mut canonical_colors, &theme.colors);
    build_tokens(theme.base.is_dark(), &canonical_colors, &theme.radii, &theme.borders)
}

/// Resolves `theme` with all options at their declared defaults and no active tab override.
pub fn resolve(theme: &ThemeFile) -> Tokens {
    resolve_for_tab(theme, &BTreeMap::new(), None)
}

/// Resolves `theme` with `saved` option preferences and no active tab override.
pub fn resolve_with(theme: &ThemeFile, saved: &BTreeMap<String, OptionValue>) -> Tokens {
    resolve_for_tab(theme, saved, None)
}

/// Resolves `theme` with `saved` option preferences and an optional active ribbon `tab`.
pub fn resolve_for_tab(theme: &ThemeFile, saved: &BTreeMap<String, OptionValue>, tab: Option<&str>) -> Tokens {
    if !options_and_overlays_valid(theme) {
        return resolve_base(theme);
    }

    let (values, _) = effective_values(theme, saved);
    let by_id: BTreeMap<&str, &OptionDef> = theme.options.iter().map(|opt| (opt.id.as_str(), opt)).collect();

    let mut colors = BTreeMap::new();
    merge_color_layer(&mut colors, &theme.colors);
    let mut radii = theme.radii.clone();
    let mut borders = theme.borders.clone();

    for overlay in &theme.overlays {
        if condition_active(&overlay.when, &by_id, &values) {
            merge_color_layer(&mut colors, &overlay.values.colors);
            for (k, &v) in &overlay.values.radii {
                radii.insert(k.clone(), v);
            }
            for (k, v) in &overlay.values.borders {
                borders.insert(k.clone(), v.clone());
            }
        }
    }

    let mut tokens = build_tokens(theme.base.is_dark(), &colors, &radii, &borders);

    // Tab surface overrides (applied before surface brightness and opacity).
    if let Some(tab_name) = tab
        && by_id.contains_key("tab_colours")
        && option_active("tab_colours", &by_id, &values)
        && values.get("tab_colours") == Some(&OptionValue::Bool(true))
        && validate_tabs_in_memory(&theme.tabs)
        && let Some(surfaces) = theme.tabs.get(tab_name)
    {
        for (surface_key, val) in surfaces {
            if let Ok(parsed) = colors_of(val, 1)
                && let Some(&colour) = parsed.first()
                && let Some(target) = slot(&mut tokens, surface_key)
                && let Some(cell) = target.first_mut()
            {
                *cell = colour;
            }
        }
    }

    // Surface brightness (applied after overlays and tabs, before opacity).
    if theme.requires >= 2
        && let Some(bright_opt) = theme.options.iter().find(|opt| opt.effect == Some(OptionEffect::SurfaceBrightness))
        && option_active(&bright_opt.id, &by_id, &values)
        && let Some(&OptionValue::Num(percent)) = values.get(&bright_opt.id)
    {
        tokens.apply_surface_brightness(percent);
    }

    // Panel opacity and contrast protection (applied last).
    if by_id.contains_key("opacity")
        && option_active("opacity", &by_id, &values)
        && let Some(&OptionValue::Num(percent)) = values.get("opacity")
    {
        tokens.apply_panel_opacity(percent);
    }

    tokens
}

/// Resolves the effective icon palette after merging any matching active overlays.
pub fn resolve_icon_palette(theme: &ThemeFile, saved: &BTreeMap<String, OptionValue>) -> Option<Palette> {
    if !options_and_overlays_valid(theme) {
        return parse_icon_palette(&theme.icon_palette).ok().flatten();
    }

    let (values, _) = effective_values(theme, saved);
    let by_id: BTreeMap<&str, &OptionDef> = theme.options.iter().map(|opt| (opt.id.as_str(), opt)).collect();

    let mut merged = theme.icon_palette.clone();
    for overlay in &theme.overlays {
        if condition_active(&overlay.when, &by_id, &values) {
            for (k, v) in &overlay.values.icon_palette {
                merged.insert(k.clone(), v.clone());
            }
        }
    }

    parse_icon_palette(&merged).ok().flatten()
}

fn option_active(opt_id: &str, by_id: &BTreeMap<&str, &OptionDef>, values: &BTreeMap<String, OptionValue>) -> bool {
    let mut cursor = by_id.get(opt_id).and_then(|opt| opt.parent.as_deref());
    let mut steps = 0usize;
    while let Some(parent_id) = cursor {
        if steps > MAX_OPTIONS {
            return false;
        }
        if values.get(parent_id) != Some(&OptionValue::Bool(true)) {
            return false;
        }
        steps += 1;
        cursor = by_id.get(parent_id).and_then(|opt| opt.parent.as_deref());
    }
    true
}

fn condition_active(cond: &Condition, by_id: &BTreeMap<&str, &OptionDef>, values: &BTreeMap<String, OptionValue>) -> bool {
    match cond {
        Condition::Eq { opt, eq } => option_active(opt, by_id, values) && values.get(opt) == Some(eq),
        Condition::Range { opt, gte, lte } => {
            if !option_active(opt, by_id, values) || (gte.is_none() && lte.is_none()) {
                return false;
            }
            let Some(&OptionValue::Num(v)) = values.get(opt) else {
                return false;
            };
            if !v.is_finite() {
                return false;
            }
            gte.is_none_or(|lo| lo.is_finite() && v >= lo) && lte.is_none_or(|hi| hi.is_finite() && v <= hi)
        }
    }
}

/// Normalizes one colour layer (handling legacy `gizmo` < `triad` < `axis_*`, `cube_*` < `navigator_*`,
/// retired keys, and 4-element `logo`) and merges it into `dest`.
fn merge_color_layer(dest: &mut BTreeMap<String, Value>, layer: &BTreeMap<String, Value>) {
    if let Some(val) = layer.get("gizmo")
        && colors_of(val, 3).is_ok()
        && let Some([x, y, z]) = val.as_array().map(Vec::as_slice)
    {
        dest.insert(AXIS_TARGETS[0].to_owned(), x.clone());
        dest.insert(AXIS_TARGETS[1].to_owned(), y.clone());
        dest.insert(AXIS_TARGETS[2].to_owned(), z.clone());
    }
    if let Some(val) = layer.get("triad")
        && colors_of(val, 3).is_ok()
        && let Some([x, y, z]) = val.as_array().map(Vec::as_slice)
    {
        dest.insert(AXIS_TARGETS[0].to_owned(), x.clone());
        dest.insert(AXIS_TARGETS[1].to_owned(), y.clone());
        dest.insert(AXIS_TARGETS[2].to_owned(), z.clone());
    }
    for (key, val) in layer {
        if let Some(target) = navigator_alias_target(key)
            && colors_of(val, 1).is_ok()
        {
            dest.insert(target.to_owned(), val.clone());
        }
    }
    for (key, val) in layer {
        if is_retired_key(key) || key == "gizmo" || key == "triad" || navigator_alias_target(key).is_some() {
            continue;
        }
        if key == "logo" {
            if (colors_of(val, 3).is_ok() || colors_of(val, 4).is_ok())
                && let Some(items) = val.as_array()
            {
                let trimmed: Vec<Value> = items.iter().take(3).cloned().collect();
                dest.insert(key.clone(), Value::Array(trimmed));
            }
            continue;
        }
        if let Some(len) = active_key_len(key)
            && colors_of(val, len).is_ok()
        {
            dest.insert(key.clone(), val.clone());
        }
    }
}

fn build_tokens(is_dark: bool, colors: &BTreeMap<String, Value>, radii: &BTreeMap<String, u8>, borders: &BTreeMap<String, Value>) -> Tokens {
    let mut tokens = if is_dark { Tokens::dark() } else { Tokens::light() };
    let mut set_keys = BTreeSet::new();

    for (key, val) in colors {
        let Some(target) = slot(&mut tokens, key) else {
            continue;
        };
        if let Ok(parsed) = colors_of(val, target.len()) {
            for (dst, src) in target.iter_mut().zip(parsed) {
                *dst = src;
            }
            set_keys.insert(key.as_str());
        }
    }

    // Derived colour defaults when the derived token was not explicitly authored.
    if set_keys.contains("form_primary") && !set_keys.contains("form_primary_fill") {
        tokens.form_primary_fill = tokens.form_primary;
    }
    if set_keys.contains("panel") && !set_keys.contains("file_background") {
        tokens.file_background = tokens.panel;
    }
    if set_keys.contains("error") && !set_keys.contains("sketch_conflict") {
        tokens.sketch_conflict = tokens.error;
    }
    if (set_keys.contains("body") || set_keys.contains("body_edge")) && !set_keys.contains("isoparm") {
        tokens.isoparm = tokens.body.lerp_to_gamma(tokens.body_edge, 0.5);
    }

    for (key, &val) in radii {
        let _ = apply_radius(&mut tokens, key, val);
    }

    tokens.borders = parse_borders(borders).unwrap_or_default();
    tokens
}
