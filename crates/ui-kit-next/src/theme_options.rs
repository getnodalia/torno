// SPDX-License-Identifier: MIT OR Apache-2.0
//! Standard theme option providers, availability resolution, and token application.

use std::collections::BTreeMap;

use torno_theme::Tokens;

use crate::theme_files::{MAX_OPTIONS, OptionDef, OptionValue, ThemeFile, ordered_options};

/// Maximum nodes visited when walking an option's parent chain before classifying it as cyclic.
const DEEPEST: usize = MAX_OPTIONS + 1;
/// Upper bound of accepted blur radii in points.
const MAX_BLUR_RADIUS: f32 = 60.0;
/// Upper bound of accepted tab-fade durations in milliseconds.
const MAX_TAB_FADE_MS: f32 = 600.0;

/// Runtime availability of a theme option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    /// Present in the app, but unavailable on this runtime; carries a host reason key.
    Unavailable(&'static str),
    /// Unknown standard option or cyclic parent hierarchy.
    Unsupported,
}

/// Built-in capability provider for a standard theme option.
pub struct Provider {
    pub id: &'static str,
    pub availability: fn() -> Availability,
    pub apply: fn(&mut Tokens, &OptionValue),
}

fn always_available() -> Availability {
    Availability::Available
}

fn noop_apply(_tokens: &mut Tokens, _value: &OptionValue) {}

fn apply_opacity(tokens: &mut Tokens, value: &OptionValue) {
    if let OptionValue::Num(percent) = value {
        tokens.apply_panel_opacity(*percent);
    }
}

/// Standard option providers in canonical order.
pub const PROVIDERS: &[Provider] = &[
    Provider { id: "blur", availability: always_available, apply: noop_apply },
    Provider { id: "opacity", availability: always_available, apply: apply_opacity },
    Provider { id: "tab_colours", availability: always_available, apply: noop_apply },
    Provider { id: "tab_fade_ms", availability: always_available, apply: noop_apply },
];

/// Returns true if `id` is one of the four reserved standard theme option IDs.
pub fn standard(id: &str) -> bool {
    matches!(id, "blur" | "opacity" | "tab_colours" | "tab_fade_ms")
}

/// Finds the first provider in `providers` matching `id`.
pub fn provider<'a>(id: &str, providers: &'a [Provider]) -> Option<&'a Provider> {
    providers.iter().find(|entry| entry.id == id)
}

/// Walks `id` and its declared parent chain from child to root.
/// Returns `None` if the chain exceeds `DEEPEST` (cyclic ancestry).
fn ancestry<'a>(file: &'a ThemeFile, id: &'a str) -> Option<Vec<&'a str>> {
    let mut chain = Vec::new();
    let mut current = Some(id);
    while let Some(node) = current {
        if chain.len() >= DEEPEST {
            return None;
        }
        chain.push(node);
        current = file.options.iter().find(|opt| opt.id == node).and_then(|opt| opt.parent.as_deref());
    }
    Some(chain)
}

/// Returns whether all proper ancestors of `chain[0]` are enabled (`Bool(true)`) in `values`.
fn ancestors_active(chain: &[&str], values: &BTreeMap<String, OptionValue>) -> bool {
    chain.iter().skip(1).all(|ancestor| values.get(*ancestor) == Some(&OptionValue::Bool(true)))
}

/// Resolves availability for `id` across itself and its entire parent chain.
pub fn availability(file: &ThemeFile, id: &str, providers: &[Provider], blur: Availability) -> Availability {
    let Some(chain) = ancestry(file, id) else {
        return Availability::Unsupported;
    };
    for node in chain {
        let status = match provider(node, providers) {
            Some(found) => match (found.availability)() {
                Availability::Available if node == "blur" => blur,
                other => other,
            },
            None if standard(node) => Availability::Unsupported,
            None => Availability::Available,
        };
        if status != Availability::Available {
            return status;
        }
    }
    Availability::Available
}

/// Returns ordered options that are non-circular and supported by `providers` across their ancestry.
pub fn offered<'a>(file: &'a ThemeFile, providers: &[Provider]) -> Vec<&'a OptionDef> {
    ordered_options(file)
        .into_iter()
        .filter(|option| {
            ancestry(file, &option.id).is_some_and(|chain| chain.into_iter().all(|node| !standard(node) || provider(node, providers).is_some()))
        })
        .collect()
}

/// Returns true when the theme is compatible and declares the standard `blur` option.
pub fn declares_blur(file: &ThemeFile) -> bool {
    !file.needs_newer() && file.options.iter().any(|option| option.id == "blur")
}

/// Returns the effective blur radius when offered, active, available, and within `0.0..=60.0`.
pub fn blur_radius(file: &ThemeFile, values: &BTreeMap<String, OptionValue>, blur: Availability) -> f32 {
    if !offered(file, PROVIDERS).iter().any(|option| option.id == "blur") {
        return 0.0;
    }
    let Some(chain) = ancestry(file, "blur") else {
        return 0.0;
    };
    if !ancestors_active(&chain, values) || availability(file, "blur", PROVIDERS, blur) != Availability::Available {
        return 0.0;
    }
    match values.get("blur") {
        Some(OptionValue::Num(radius)) if (0.0..=MAX_BLUR_RADIUS).contains(radius) => *radius,
        _ => 0.0,
    }
}

/// Returns `(tab_colours_enabled, tab_fade_ms)` clamped to `0.0..=600.0`.
pub fn tab_settings(file: &ThemeFile, values: &BTreeMap<String, OptionValue>) -> (bool, f32) {
    let available = offered(file, PROVIDERS);
    let on = available.iter().any(|option| option.id == "tab_colours") && values.get("tab_colours") == Some(&OptionValue::Bool(true));
    let fade = if on && available.iter().any(|option| option.id == "tab_fade_ms") {
        match values.get("tab_fade_ms") {
            Some(OptionValue::Num(ms)) if ms.is_finite() => ms.clamp(0.0, MAX_TAB_FADE_MS),
            _ => 0.0,
        }
    } else {
        0.0
    };
    (on, fade)
}

/// Applies all active, available standard option providers to `tokens`.
pub fn apply(file: &ThemeFile, values: &BTreeMap<String, OptionValue>, tokens: &mut Tokens) {
    for option in offered(file, PROVIDERS) {
        let Some(chain) = ancestry(file, &option.id) else {
            continue;
        };
        if !ancestors_active(&chain, values) {
            continue;
        }
        let all_available = chain.iter().all(|node| provider(node, PROVIDERS).is_none_or(|p| (p.availability)() == Availability::Available));
        if all_available
            && let Some(found) = provider(&option.id, PROVIDERS)
            && let Some(value) = values.get(&option.id)
        {
            (found.apply)(tokens, value);
        }
    }
}
