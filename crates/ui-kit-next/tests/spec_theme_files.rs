// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room behavioural tests for `torno_ui_kit_next::theme_files`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::Once;

use egui::Color32;
use serde_json::json;
use torno_theme::{AccentRamp, Borders, TabStyle, TabTable, Tokens};
use torno_ui_kit_next::icons::{IconData, IconSet, Palette};
use torno_ui_kit_next::theme_files::{self, Base, FORMAT, Follow, FollowChange, OptionNoticeKind, OptionValue, ThemeFile};

static TEST_TABS: [TabStyle; 2] = [
    TabStyle { name: "Solid", ramp: AccentRamp::Main, icon_accent: None },
    TabStyle { name: "Surface", ramp: AccentRamp::Surface, icon_accent: Some("surface") },
];

static TEST_ICONS: IconSet = IconSet::new(IconData {
    role_names: &["ink", "line", "gap", "active-1", "active-2", "active-3"],
    role_source_hex: &["#000000", "#111111", "#222222", "#333333", "#444444", "#555555"],
    palette: [&[[0, 0, 0]; 6], &[[255, 255, 255]; 6]],
    accent_names: &["surface", "mesh"],
    accents: &[&[], &[]],
    accent_variants: &[],
    masters: &[],
    aliases: &[],
    icon_accents: &[],
    danger_accent: "",
});

fn init_host() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = torno_theme::install_tabs(TabTable::new(&TEST_TABS));
        torno_ui_kit_next::icons::install(&TEST_ICONS);
    });
}

#[test]
fn color_parsing_and_inventory_contracts() {
    assert_eq!(theme_files::parse_color("#12aBcD"), Some(Color32::from_rgb(0x12, 0xab, 0xcd)));
    assert_eq!(theme_files::parse_color("#12345680"), Some(Color32::from_rgba_unmultiplied(0x12, 0x34, 0x56, 0x80)));
    assert_eq!(theme_files::parse_color("123456"), None);
    assert_eq!(theme_files::parse_color("#12345"), None);
    assert_eq!(theme_files::parse_color("#gggggg"), None);
    assert_eq!(theme_files::parse_color(" #123456"), None);

    let keys = theme_files::keys();
    assert_eq!(keys.len(), 160);
    let mut tokens = Tokens::dark();
    for key in &keys {
        assert!(theme_files::slot(&mut tokens, key).is_some(), "missing slot for {key}");
    }
    assert!(theme_files::slot(&mut tokens, "pref_well").is_none());
    assert!(theme_files::slot(&mut tokens, "figure_ground").is_none());
    assert_ne!(theme_files::color_key(&Tokens::dark()), theme_files::color_key(&Tokens::light()));
}

#[test]
fn parse_aliases_retired_keys_logo_and_derived_defaults() {
    let raw = json!({
        "format": FORMAT,
        "name": "Alias Test",
        "base": "dark",
        "colors": {
            "panel": "#101010",
            "error": "#cc2222",
            "body": "#404040",
            "body_edge": "#808080",
            "gizmo": ["#110000", "#001100", "#000011"],
            "triad": ["#220000", "#002200", "#000022"],
            "axis_x": "#330000",
            "cube_face": "#aaaaaa",
            "cube_border": "#bbbbbb",
            "navigator_border": "#cccccc",
            "logo": ["#010101", "#020202", "#030303", "#040404"],
            "app_bar_icon": 12345,
            "icons.sky": ["ignored"]
        }
    });
    let theme = theme_files::from_value(&raw).unwrap();
    assert_eq!(theme.id, "alias-test");
    assert!(!theme.colors.contains_key("app_bar_icon"));
    assert!(!theme.colors.contains_key("icons.sky"));
    assert_eq!(theme.colors.get("logo").unwrap().as_array().unwrap().len(), 3);

    let tokens = theme_files::resolve_base(&theme);
    assert_eq!(tokens.axis_x, Color32::from_rgb(0x33, 0, 0));
    assert_eq!(tokens.axis_y, Color32::from_rgb(0, 0x22, 0));
    assert_eq!(tokens.axis_z, Color32::from_rgb(0, 0, 0x22));
    assert_eq!(tokens.navigator_face, Color32::from_rgb(0xaa, 0xaa, 0xaa));
    assert_eq!(tokens.navigator_border, Color32::from_rgb(0xcc, 0xcc, 0xcc));
    assert_eq!(tokens.file_background, tokens.panel);
    assert_eq!(tokens.sketch_conflict, tokens.error);
    assert_eq!(tokens.isoparm, tokens.body.lerp_to_gamma(tokens.body_edge, 0.5));
}

#[test]
fn borders_and_icon_palette_round_trip() {
    init_host();
    let raw = json!({
        "format": FORMAT,
        "name": "Chrome",
        "base": "light",
        "colors": {},
        "radii": { "radius_sm": 2, "control_radius": 6 },
        "borders": {
            "primary": { "width": 1.5, "color": "#112233" },
            "secondary": { "width": 1.0, "color": "#445566", "pattern": "dotted" },
            "primary_inset": { "width": 1.0, "color": "#778899", "gap": 2.0 },
            "bevel": {
                "width": 1.0,
                "highlight": "#ffffff",
                "light": "#dddddd",
                "shadow": "#666666",
                "dark_shadow": "#222222"
            }
        },
        "icon_palette": {
            "ink": "#123456",
            "solid": ["#111111", "#222222", "#333333"],
            "surface": ["#aa0000", "#bb0000", "#cc0000"]
        }
    });
    let theme = theme_files::from_value(&raw).unwrap();
    let tokens = theme_files::resolve(&theme);
    assert_eq!(tokens.radius_sm, 2);
    assert_eq!(tokens.control_radius, 6);
    assert!(tokens.borders.secondary_dotted);
    assert_eq!(tokens.borders.primary_inset.unwrap().gap, 2.0);
    assert_eq!(tokens.borders.bevel.unwrap().width, 1.0);

    let pal = theme_files::resolve_icon_palette(&theme, &BTreeMap::new()).unwrap();
    assert_eq!(pal.roles[0], Some([0x12, 0x34, 0x56]));
    assert_eq!(pal.accents[0], Some([[0x11, 0x11, 0x11], [0x22, 0x22, 0x22], [0x33, 0x33, 0x33]]));
    assert_eq!(pal.accents[1], Some([[0xaa, 0, 0], [0xbb, 0, 0], [0xcc, 0, 0]]));

    let exported = theme_files::export("Chrome Snapshot", Base::Light, &tokens, Some(pal));
    let keys: Vec<&str> = exported.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["base", "borders", "colors", "format", "icon_palette", "name", "radii"]);
    let reparsed = theme_files::from_value(&exported).unwrap();
    assert_eq!(theme_files::resolve(&reparsed).borders, tokens.borders);

    // Reject gap and translucent icon palette entries.
    let mut bad = BTreeMap::new();
    bad.insert("gap".to_owned(), json!("#000000"));
    assert!(theme_files::parse_icon_palette(&bad).unwrap_err().contains("icon_palette.gap"));

    let mut translucent = BTreeMap::new();
    translucent.insert("ink".to_owned(), json!("#12345680"));
    assert!(theme_files::parse_icon_palette(&translucent).unwrap_err().contains("icon_palette.ink"));
    assert_eq!(theme_files::parse_borders(&BTreeMap::new()).unwrap(), Borders::LEGACY);
    assert!(theme_files::export_icon_palette(Option::<Palette>::None).is_empty());
}

#[test]
fn options_ordering_effective_values_overlays_tabs_and_brightness() {
    init_host();
    let theme_val = json!({
        "format": FORMAT,
        "name": "Option Test",
        "base": "dark",
        "colors": {},
        "options": [
            { "id": "enabled", "type": "bool", "default": true, "label": { "en": "Enabled" } },
            {
                "id": "style",
                "type": "choice",
                "default": "warm",
                "parent": "enabled",
                "label": { "en": "Style" },
                "values": [
                    { "id": "warm", "label": { "en": "Warm" } },
                    { "id": "cool", "label": { "en": "Cool" } }
                ]
            },
            { "id": "amount", "type": "range", "default": 5, "min": 0, "max": 10, "step": 1, "label": { "en": "Amount" } }
        ],
        "overlays": [
            {
                "when": { "opt": "style", "eq": "cool" },
                "colors": { "accent": "#0088ff" },
                "radii": { "radius_sm": 0 }
            },
            {
                "when": { "opt": "amount", "gte": 8 },
                "colors": { "panel": "#222222" }
            }
        ]
    });
    let theme = theme_files::from_value(&theme_val).unwrap();
    let order: Vec<&str> = theme_files::ordered_options(&theme).into_iter().map(|o| o.id.as_str()).collect();
    assert_eq!(order, vec!["enabled", "style", "amount"]);

    let mut saved = BTreeMap::new();
    saved.insert("enabled".to_owned(), OptionValue::Bool(false));
    saved.insert("style".to_owned(), OptionValue::Choice("cool".to_owned()));
    saved.insert("amount".to_owned(), OptionValue::Num(99.0));
    saved.insert("ghost".to_owned(), OptionValue::Bool(true));

    let (eff, notices) = theme_files::effective_values(&theme, &saved);
    // Child keeps its valid saved value even when parent is false.
    assert_eq!(eff.get("style"), Some(&OptionValue::Choice("cool".to_owned())));
    assert_eq!(eff.get("amount"), Some(&OptionValue::Num(10.0)));
    assert!(notices.iter().any(|n| n.id == "ghost" && n.kind == OptionNoticeKind::UnknownOption));
    assert!(notices.iter().any(|n| n.id == "amount" && n.kind == OptionNoticeKind::Clamped));

    // Parent disabled -> child overlay does not fire, but range overlay does.
    let resolved_off = theme_files::resolve_with(&theme, &saved);
    assert_ne!(resolved_off.accent, Color32::from_rgb(0x00, 0x88, 0xff));
    assert_eq!(resolved_off.panel, Color32::from_rgb(0x22, 0x22, 0x22));

    // Enable parent -> child overlay fires.
    saved.insert("enabled".to_owned(), OptionValue::Bool(true));
    let resolved_on = theme_files::resolve_with(&theme, &saved);
    assert_eq!(resolved_on.accent, Color32::from_rgb(0x00, 0x88, 0xff));
    assert_eq!(resolved_on.radius_sm, 0);

    // Brightness scaling.
    let bright_val = json!({
        "format": FORMAT,
        "name": "Brightness Test",
        "base": "dark",
        "requires": 2,
        "colors": { "viewport_top": "#646464" },
        "options": [
            { "id": "exposure", "type": "range", "effect": "surface_brightness", "default": 100, "min": 60, "max": 120, "step": 1, "unit": "%" }
        ]
    });
    let bright = theme_files::from_value(&bright_val).unwrap();
    let mut b_saved = BTreeMap::new();
    b_saved.insert("exposure".to_owned(), OptionValue::Num(60.0));
    let b_tokens = theme_files::resolve_with(&bright, &b_saved);
    assert_eq!(b_tokens.viewport_top, Color32::from_rgb(60, 60, 60));

    // Requires newer skips options/overlays safely.
    let future = json!({
        "format": FORMAT,
        "name": "Future",
        "base": "dark",
        "requires": 99,
        "colors": { "accent": "#ff0000" },
        "options": "ignored-for-future-level",
        "overlays": 42
    });
    let parsed_future = theme_files::from_value(&future).unwrap();
    assert!(parsed_future.needs_newer());
    assert!(parsed_future.options.is_empty());
    assert!(parsed_future.overlays.is_empty());
    assert_eq!(theme_files::resolve(&parsed_future).accent, Color32::from_rgb(0xff, 0, 0));
}

#[cfg(feature = "test-support")]
#[test]
fn fixtures_helpers_produce_valid_themes() {
    use torno_ui_kit_next::theme_files::fixtures;

    let opt = theme_files::from_value(&fixtures::option_theme(fixtures::sample_options(), json!([]))).unwrap();
    assert_eq!(opt.options.len(), 3);
    let bright = theme_files::from_value(&fixtures::brightness_fixture()).unwrap();
    assert_eq!(bright.requires, 2);
    assert_eq!(fixtures::radius_values(Tokens::dark()).len(), 6);
}

#[test]
fn shelf_slug_add_and_live_follow() {
    assert_eq!(theme_files::slug("  Nordic -- Dark!! "), "nordic-dark");
    assert_eq!(theme_files::slug("!!!"), "theme");
    assert_eq!(theme_files::legacy_gruvbox("gruvbox-dark-hard"), Some(("gruvbox-dark", "hard")));

    let mut custom = Vec::new();
    let reserved = ThemeFile { name: "Dark".to_owned(), ..ThemeFile::default() };
    let assigned = theme_files::add(&mut custom, reserved).unwrap();
    assert_eq!(assigned, "custom-dark");

    assert_eq!(theme_files::follow_path("  /tmp/a.json  ").unwrap(), "/tmp/a.json");
    assert!(theme_files::follow_path("bad\npath").is_err());

    let dir = std::env::temp_dir().join(format!("torno-theme-follow-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("live.json");
    let valid_doc = json!({
        "format": FORMAT,
        "name": "Live Theme",
        "base": "dark",
        "colors": { "accent": "#11aa22" }
    });
    std::fs::write(&file, valid_doc.to_string()).unwrap();

    let path_str = file.to_string_lossy().to_string();
    let mut follow = Follow::default();
    assert_eq!(follow.poll(&path_str, 1.0, false), FollowChange::Loaded("Live Theme".to_owned()));
    assert_eq!(follow.theme().unwrap().id, "file-live-theme");

    // Broken write keeps last valid theme and deduplicates identical errors.
    std::fs::write(&file, "{broken").unwrap();
    let first_err = follow.poll(&path_str, 3.0, false);
    assert!(matches!(first_err, FollowChange::Failed(_)));
    assert_eq!(follow.theme().unwrap().id, "file-live-theme");
    assert_eq!(follow.poll(&path_str, 5.0, false), FollowChange::None);

    // Clearing path resets state.
    assert_eq!(follow.poll("", 6.0, false), FollowChange::None);
    assert!(follow.theme().is_none());
    assert!(follow.error().is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
