// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests for `torno-look`: built-in themes, icon SVG parsing, alias integrity, and stroke parity.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use egui::Context;
use torno_theme::{ColorVision, contrast_ratio, icon_strokes};
use torno_ui_kit::icons::Look;
use torno_ui_kit::theme_files;

use crate::{fonts, icons, install, themes};

#[test]
fn all_icon_masters_parse_and_all_aliases_resolve() {
    let master_ids: BTreeSet<&str> = icons::MASTERS.iter().map(|&(id, _, _)| id).collect();
    assert!(!master_ids.is_empty());

    for &(id, family, src) in icons::MASTERS {
        let parsed = icons::SET.parse(src);
        assert!(parsed.is_ok(), "master {family}/{id} failed to parse: {:?}", parsed.err());
    }

    for &(alias, master, _) in icons::ALIASES {
        assert!(master_ids.contains(master), "alias {alias:?} points to missing master {master:?}");
        let resolved = icons::SET.resolve(alias);
        assert!(!resolved.placeholder, "alias {alias:?} resolved to placeholder");
        assert_eq!(resolved.master, master);
    }
}

#[test]
fn palette_active_strokes_match_theme_constants() {
    let active3 = icons::ROLE_NAMES.iter().position(|&name| name == "active-3").expect("active-3 role present");

    let check = |accent_name: &str, vision: ColorVision, expected: [[u8; 3]; 2]| {
        let accent = icons::SET.accent_index(accent_name).expect("accent exists");
        for (idx, dark) in [false, true].into_iter().enumerate() {
            let look = Look { dark, accent: Some(accent), vision, palette: None };
            assert_eq!(icons::SET.role_rgb(look, active3), expected[idx], "mismatch for accent={accent_name} vision={vision:?} dark={dark}");
        }
    };

    check("sketch", ColorVision::Off, icon_strokes::SKETCH_PRIMARY);
    check("sketch", ColorVision::Protan, icon_strokes::SKETCH_RED_GREEN);
    check("sketch", ColorVision::Deutan, icon_strokes::SKETCH_RED_GREEN);
    check("constraint", ColorVision::Off, icon_strokes::CONSTRAINT_PRIMARY);
    check("constraint", ColorVision::Protan, icon_strokes::CONSTRAINT_RED_GREEN);
    check("constraint", ColorVision::Tritan, icon_strokes::CONSTRAINT_BLUE_YELLOW);
    check("construction", ColorVision::Off, icon_strokes::CONSTRUCTION_PRIMARY);
    check("construction", ColorVision::Protan, icon_strokes::CONSTRUCTION_RED_GREEN);
    check("construction", ColorVision::Tritan, icon_strokes::CONSTRUCTION_BLUE_YELLOW);
}

#[test]
fn builtin_themes_are_sorted_load_cleanly_and_keep_readable_contrast() {
    crate::install_tables();
    assert!(!themes::BUILTIN.is_empty());
    let ids: Vec<&str> = themes::BUILTIN.iter().map(|&(id, _)| id).collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "builtin theme IDs must be strictly sorted");

    let parsed = theme_files::read_builtin(themes::BUILTIN).expect("all builtin themes parse");
    assert_eq!(parsed.len(), themes::BUILTIN.len());

    for def in &parsed {
        let tokens = theme_files::resolve(def);
        assert!(contrast_ratio(tokens.form_ink, tokens.panel) >= 4.5, "theme {} form_ink on panel contrast too low", def.id);
        assert!(contrast_ratio(tokens.form_ink, tokens.dialog_body) >= 4.5, "theme {} form_ink on dialog_body contrast too low", def.id);
        assert!(contrast_ratio(tokens.dialog_label, tokens.dialog_body) >= 3.0, "theme {} dialog_label on dialog_body contrast too low", def.id);
    }
}

#[test]
fn install_registers_icons_themes_and_fonts() {
    let ctx = Context::default();
    install(&ctx);
    assert!(std::ptr::eq(torno_ui_kit::icons::installed(), &icons::SET));

    let defs = fonts::definitions();
    for &(key, _) in &fonts::WEIGHTS {
        assert!(defs.font_data.contains_key(key), "missing font weight key {key}");
    }
    assert!(defs.font_data.contains_key("arco-mono"));
}
