#![cfg(test)]
use super::fixtures::*;
use super::inventory::{OLD_AXES, RADII, RETIRED, radius, renamed};
use super::*;
use egui::Color32;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use torno_theme::Tokens;

#[test]
fn option_definitions_reject_bad_keys_and_hostile_numbers() {
    let mut cases = vec![
        (json!([{"id":"Bad","type":"bool","default":true}]), "id"),
        (json!([{"id":"a","type":"script","default":true}]), "type"),
        (json!([{"id":"a","type":"bool","default":1}]), "default"),
        (json!([{"id":"a","type":"bool","default":true},{"id":"a","type":"bool","default":false}]), "id"),
        (json!([{"id":"opacity","type":"bool","default":true}]), "type"),
        (json!([{"id":"tab_colours","type":"range","default":1}]), "type"),
        (json!([{"id":"a","type":"choice","default":"missing","values":[{"id":"x","label":{}},{"id":"y","label":{}}]}]), "default"),
        (json!([{"id":"a","type":"choice","default":"x","values":[{"id":"x","label":{}},{"id":"x","label":{}}]}]), "values.id"),
        (json!([{"id":"a","type":"choice","default":"x","values":[{"id":"x","label":{}}]}]), "values"),
        (json!([{"id":"a","type":"range","default":1,"min":2,"max":1,"step":1}]), "min"),
        (json!([{"id":"a","type":"range","default":3,"min":0,"max":2,"step":1}]), "default"),
        (json!([{"id":"a","type":"range","default":1,"min":0,"max":2,"step":0}]), "step"),
        (json!([{"id":"a","type":"range","default":1,"min":0,"max":2,"step":-1}]), "step"),
        (json!([{"id":"a","type":"range","default":1,"min":0,"max":2,"step":1,"unit":"points"}]), "unit"),
        (json!([{"id":"a","type":"bool","default":true,"label":{"en":"x".repeat(41)}}]), "label"),
        (json!([{"id":"a","type":"bool","default":true,"help":{"en":"x".repeat(161)}}]), "help"),
        (json!([{"id":"a","type":"bool","default":true,"section":"x".repeat(25)}]), "section"),
        (json!([{"id":"a".repeat(33),"type":"bool","default":true}]), "id"),
        (json!([{"id":"a","type":"bool","default":true,"parent":"missing"}]), "parent"),
        (json!([{"id":"a","type":"bool","default":true,"advanced":"yes"}]), "advanced"),
        (json!([{"id":"opacity","type":"range","default":80,"min":39}]), "min"),
        (json!([{"id":"blur","type":"range","default":10,"max":61}]), "max"),
    ];
    let mut too_many = Vec::new();
    for i in 0..17 {
        too_many.push(json!({"id":format!("o{i}"),"type":"bool","default":true}));
    }
    cases.push((json!(too_many), "options"));
    let mut too_many_choices = sample_options();
    too_many_choices[1]["values"] = json!((0..13).map(|i| json!({"id":format!("v{i}"),"label":{}})).collect::<Vec<_>>());
    cases.push((too_many_choices, "values"));
    for key in ["min", "max", "step", "default"] {
        // JSON cannot encode NaN/infinity; null, strings and finite f64 values overflowing
        // f32 must still name the precise field. Actual non-finite Rust values are below.
        for value in [Value::Null, json!("NaN"), json!("Infinity"), json!(1e100), json!(-1e100)] {
            let mut options = sample_options();
            options[2][key] = value;
            cases.push((options, key));
        }
    }
    for (options, key) in cases {
        let error = from_value(&option_theme(options, json!([]))).unwrap_err();
        assert!(error.contains(key), "expected {key}: {error}");
    }
    for number in ["NaN", "Infinity", "-Infinity", "1e400"] {
        let text = format!(
            r#"{{"format":"{FORMAT}","name":"Bad","base":"dark","options":[{{"id":"x","type":"range","min":0,"max":10,"step":1,"default":{number}}}]}}"#
        );
        assert!(parse(&text).is_err(), "{number} is not a JSON finite number");
    }
}

#[test]
fn option_parents_must_be_unique_bool_parents_without_cycles() {
    let mut options = sample_options();
    options[1]["parent"] = json!("amount");
    assert!(from_value(&option_theme(options, json!([]))).unwrap_err().contains("parent"));
    let mut options = sample_options();
    options[2]["parent"] = json!("enabled");
    assert!(from_value(&option_theme(options, json!([]))).unwrap_err().contains("parent"));
    for options in [
        json!([{"id":"a","type":"bool","default":true,"parent":"a"}]),
        json!([{"id":"a","type":"bool","default":true,"parent":"b"},{"id":"b","type":"bool","default":true,"parent":"a"}]),
        json!([{"id":"tab_fade_ms","type":"range","default":100}]),
    ] {
        assert!(from_value(&option_theme(options, json!([]))).unwrap_err().contains("parent"));
    }
}

#[test]
fn option_and_overlay_limits_accept_their_boundaries_and_count_unicode_characters() {
    let mut options = sample_options().as_array().unwrap().clone();
    options[0]["label"] = json!({"en":"é".repeat(40)});
    options[0]["help"] = json!({"en":"é".repeat(160)});
    options[0]["section"] = json!("é".repeat(24));
    options[1]["values"] = json!((0..12).map(|i| json!({"id":format!("v{i}"),"label":{"en":"é".repeat(40)}})).collect::<Vec<_>>());
    options[1]["default"] = json!("v11");
    options[2]["unit"] = json!("é".repeat(4));
    for i in options.len()..MAX_OPTIONS {
        options.push(json!({"id":format!("o{i}"),"type":"bool","default":false}));
    }
    let overlays = (0..MAX_OVERLAYS).map(|i| json!({"when":{"opt":"enabled","eq":true},"radii":{"radius_sm":i}})).collect::<Vec<_>>();
    let theme = from_value(&option_theme(json!(options), json!(overlays))).unwrap();
    assert_eq!((theme.options.len(), theme.overlays.len()), (MAX_OPTIONS, MAX_OVERLAYS));
    assert_eq!(resolve(&theme).radius_sm, 31);
    assert_eq!(from_value(&export_file(&theme)).unwrap(), theme);
}

#[test]
fn effective_option_values_fall_back_clamp_and_report_each_saved_problem() {
    let theme = from_value(&option_theme(sample_options(), json!([]))).unwrap();
    let defaults = effective_values(&theme, &BTreeMap::new());
    assert!(defaults.1.is_empty());
    for (saved, expected, kind) in [
        (OptionValue::Choice("typo".into()), OptionValue::Choice("warm".into()), OptionNoticeKind::UnknownChoice),
        (OptionValue::Bool(false), OptionValue::Choice("warm".into()), OptionNoticeKind::WrongType),
    ] {
        let (values, notices) = effective_values(&theme, &BTreeMap::from([("style".into(), saved)]));
        assert_eq!(values["style"], expected);
        assert_eq!(notices, [OptionNotice { id: "style".into(), kind }]);
    }
    for (n, expected, kind) in [
        (-1.0, 0.0, OptionNoticeKind::Clamped),
        (20.0, 10.0, OptionNoticeKind::Clamped),
        (f32::NAN, 5.0, OptionNoticeKind::NonFinite),
        (f32::INFINITY, 5.0, OptionNoticeKind::NonFinite),
        (f32::NEG_INFINITY, 5.0, OptionNoticeKind::NonFinite),
    ] {
        let (values, notices) = effective_values(&theme, &BTreeMap::from([("amount".into(), OptionValue::Num(n))]));
        assert_eq!(values["amount"], OptionValue::Num(expected));
        assert_eq!(notices, [OptionNotice { id: "amount".into(), kind }]);
    }
    let (values, notices) = effective_values(
        &theme,
        &BTreeMap::from([
            ("enabled".into(), OptionValue::Choice("bad".into())),
            ("style".into(), OptionValue::Choice("bad".into())),
            ("amount".into(), OptionValue::Num(99.0)),
            ("removed".into(), OptionValue::Bool(true)),
        ]),
    );
    assert_eq!(notices.len(), 4);
    assert!(!values.contains_key("removed"));
    assert_eq!(values["enabled"], OptionValue::Bool(true));
    let saved = BTreeMap::from([
        ("enabled".into(), OptionValue::Bool(false)),
        ("style".into(), OptionValue::Choice("cool".into())),
        ("amount".into(), OptionValue::Num(4.25)),
    ]);
    assert_eq!(effective_values(&theme, &saved), (saved, Vec::new()), "step is a UI increment, not quantization");
}

#[test]
fn overlays_reject_unknown_options_types_comparisons_and_invalid_tables() {
    let mut cases = vec![
        (json!({"opt":"missing","eq":true}), json!({}), "opt"),
        (json!({"opt":"enabled","eq":1}), json!({}), "eq"),
        (json!({"opt":"style","eq":"missing"}), json!({}), "eq"),
        (json!({"opt":"amount","eq":false}), json!({}), "eq"),
        (json!({"opt":"enabled","gte":0}), json!({}), "gte"),
        (json!({"opt":"style","lte":10}), json!({}), "lte"),
        (json!({"opt":"amount","gte":9,"lte":2}), json!({}), "gte"),
        (json!({"opt":"amount"}), json!({}), "when"),
        (json!({"opt":"amount","eq":2,"gte":0}), json!({}), "eq"),
        (json!({"opt":"amount","gt":2}), json!({}), "when"),
        (json!({"opt":"enabled","eq":true}), json!({"colors":{"panle":"#000000"}}), "panle"),
        (json!({"opt":"enabled","eq":true}), json!({"radii":{"radius_sm":33}}), "radii.radius_sm"),
        (json!({"opt":"enabled","eq":true}), json!({"borders":{"primary":{"width":5,"color":"#ffffff"}}}), "borders.primary.width"),
        (json!({"opt":"enabled","eq":true}), json!({"icon_palette":{"ink":"#ffffff80"}}), "icon_palette.ink"),
    ];
    for key in ["eq", "gte", "lte"] {
        cases.push((json!({"opt":"amount",key:1e100}), json!({}), key));
    }
    for (when, mut overlay, key) in cases {
        overlay["when"] = when;
        let error = from_value(&option_theme(
            sample_options(),
            json!([
                {"when":{"opt":"enabled","eq":false}}, overlay
            ]),
        ))
        .unwrap_err();
        assert!(error.contains("overlays[2]") && error.contains(key), "{key}: {error}");
    }
    let overlays = vec![json!({"when":{"opt":"enabled","eq":true}}); 33];
    assert!(from_value(&option_theme(sample_options(), json!(overlays))).unwrap_err().contains("overlays"));
}

#[test]
fn inactive_children_never_match_overlays_and_values_resume_when_parent_is_on() {
    let theme = from_value(&option_theme(
        sample_options(),
        json!([
            {"when":{"opt":"style","eq":"cool"},"colors":{"panel":"#123456"}}
        ]),
    ))
    .unwrap();
    let mut saved = BTreeMap::from([("enabled".into(), OptionValue::Bool(false)), ("style".into(), OptionValue::Choice("cool".into()))]);
    let effective = effective_values(&theme, &saved).0;
    assert_eq!(effective["style"], OptionValue::Choice("cool".into()));
    assert_eq!(resolve_with(&theme, &effective), resolve_base(&theme));
    saved.insert("enabled".into(), OptionValue::Bool(true));
    assert_eq!(resolve_with(&theme, &saved).panel, parse_color("#123456").unwrap());
}

#[test]
fn options_and_overlays_roundtrip_without_changing_old_export_shape() {
    let theme = from_value(&option_theme(
        sample_options(),
        json!([
            {"when":{"opt":"amount","gte":4},"colors":{"panel":"#123456"}},
            {"when":{"opt":"style","eq":"warm"},"radii":{"radius_sm":0}}
        ]),
    ))
    .unwrap();
    let exported = export_file(&theme);
    assert_eq!(from_value(&exported).unwrap(), theme);
    assert_eq!(parse(&exported.to_string()).unwrap(), theme);
    assert_eq!(serde_json::from_value::<ThemeFile>(serde_json::to_value(&theme).unwrap()).unwrap(), theme);
    let old = from_value(&json!({"format":FORMAT,"name":"Old","base":"light"})).unwrap();
    assert_eq!(from_value(&export_file(&old)).unwrap(), old);
    for value in [
        export_file(&old),
        serde_json::to_value(&old).unwrap(),
        export("Snapshot", theme.base, &resolve(&theme), resolve_icon_palette(&theme, &BTreeMap::new())),
    ] {
        for key in ["options", "overlays", "requires"] {
            assert!(value.get(key).is_none(), "{key}: {value}");
        }
    }
    let snapshot = export("Snapshot", theme.base, &resolve(&theme), resolve_icon_palette(&theme, &BTreeMap::new()));
    assert_eq!(
        snapshot.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(),
        ["base", "borders", "colors", "format", "icon_palette", "name", "radii"]
    );
    assert_eq!(resolve(&from_value(&snapshot).unwrap()), resolve(&theme));
}

#[test]
fn newer_requirements_keep_base_tables_without_reading_future_option_syntax() {
    let source = json!({"format":FORMAT,"name":"Future","base":"light","requires":REQUIREMENTS_LEVEL + 1,"colors":{"panel":"#123456"},
        "radii":{"radius_sm":0},"options":{"future":"syntax"},"overlays":false});
    let theme = from_value(&source).unwrap();
    assert!(theme.needs_newer());
    assert!(theme.options.is_empty() && theme.overlays.is_empty() && ordered_options(&theme).is_empty());
    assert_eq!(resolve(&theme).panel, parse_color("#123456").unwrap());
    assert_eq!(resolve(&theme).radius_sm, 0);
    assert_eq!(from_value(&export_file(&theme)).unwrap(), theme);
    let restored: ThemeFile = serde_json::from_value(serde_json::to_value(&theme).unwrap()).unwrap();
    assert!(restored.needs_newer());
    assert_eq!(resolve(&restored), resolve_base(&theme));
    for invalid in [json!(-1), json!(1.5), json!("2"), Value::Null] {
        let mut source = source.clone();
        source["requires"] = invalid;
        assert!(from_value(&source).unwrap_err().contains("requires"));
    }
}

#[test]
fn theme_options_opacity_only_changes_floating_fill_roles_and_full_is_exact() {
    for base in ["light", "dark"] {
        let mut source = json!({"format":FORMAT,"name":"Opacity","base":base,"options":[{"id":"opacity","type":"range"}]});
        let file = from_value(&source).unwrap();
        let original = resolve_base(&file);
        assert_eq!(resolve(&file), original, "omitted default is 100");
        assert_eq!(resolve_with(&file, &BTreeMap::from([("opacity".into(), OptionValue::Num(100.0))])), original);
        let faded = resolve_with(&file, &BTreeMap::from([("opacity".into(), OptionValue::Num(60.0))]));
        let mut only_fills = original;
        only_fills.panel = faded.panel;
        only_fills.panel_header = faded.panel_header;
        only_fills.toolbar = faded.toolbar;
        only_fills.timeline = faded.timeline;
        only_fills.dialog_bg = faded.dialog_bg;
        only_fills.dialog_body = faded.dialog_body;
        only_fills.dialog_footer = faded.dialog_footer;
        only_fills.overlay = faded.overlay;
        only_fills.nav_tip = faded.nav_tip;
        assert_eq!(faded, only_fills, "every other token (including text/icons/borders) stays exact");
        assert!(faded.panel.a() < original.panel.a(), "the effect must actually change a panel");
        source["options"] = json!([]);
        let without = from_value(&source).unwrap();
        assert_eq!(resolve_with(&without, &BTreeMap::from([("opacity".into(), OptionValue::Num(40.0))])), resolve_base(&without));
    }
}

#[test]
fn theme_options_opacity_contrast_protects_text_at_40_over_viewport_extremes() {
    use torno_theme::{composite, contrast_ratio};
    for base in ["light", "dark"] {
        let file = from_value(&json!({"format":FORMAT,"name":"Contrast","base":base,
            "options":[{"id":"opacity","type":"range","default":40}]}))
        .unwrap();
        let full = resolve_base(&file);
        let faded = resolve(&file);
        for (role, fill) in [
            ("panel", faded.panel),
            ("panel_header", faded.panel_header),
            ("toolbar", faded.toolbar),
            ("timeline", faded.timeline),
            ("dialog_bg", faded.dialog_bg),
            ("dialog_body", faded.dialog_body),
            ("dialog_footer", faded.dialog_footer),
            ("overlay", faded.overlay),
        ] {
            for background in [Color32::BLACK, Color32::WHITE, full.viewport_top, full.viewport_bottom] {
                let ground = composite(fill, background);
                for ink in [faded.text, faded.form_ink, faded.dialog_label] {
                    assert!(contrast_ratio(composite(ink, ground), ground) >= 4.5, "{base} {role} {ink:?} on {background:?}: {fill:?}");
                }
            }
        }
        for background in [Color32::BLACK, Color32::WHITE] {
            let ground = composite(faded.nav_tip, background);
            assert!(contrast_ratio(composite(faded.nav_tip_ink, ground), ground) >= 4.5);
        }
        assert!(faded.panel.a() > (f32::from(full.panel.a()) * 0.4).round() as u8, "raise the floor when requested alpha is unreadable");
        assert!(faded.panel.a() < 255, "do not make all options effectively opaque");
        assert_eq!(resolve_with(&file, &BTreeMap::from([("opacity".into(), OptionValue::Num(-10.0))])), faded, "theme API still clamps");
        assert_eq!(resolve_with(&file, &BTreeMap::from([("opacity".into(), OptionValue::Num(f32::NAN))])), faded, "non-finite values use defaults");
    }
}

#[test]
fn theme_options_opacity_is_applied_after_overlays_and_uses_the_theme_default() {
    let file = from_value(&json!({"format":FORMAT,"name":"Overlay opacity","base":"dark",
        "options":[{"id":"opacity","type":"range","default":60},{"id":"warm","type":"bool","default":true}],
        "overlays":[{"when":{"opt":"warm","eq":true},"colors":{"panel":"#111111"}}]}))
    .unwrap();
    let faded = resolve(&file);
    let full = resolve_with(&file, &BTreeMap::from([("opacity".into(), OptionValue::Num(100.0))]));
    assert_eq!(full.panel, Color32::from_rgb(17, 17, 17));
    assert!(faded.panel.a() < full.panel.a());
    assert_eq!(faded.text, full.text);
    // Premultiplied Color32 storage can quantize unmultiplied channels by one byte.
    assert!(faded.panel.to_srgba_unmultiplied()[..3].iter().all(|c| c.abs_diff(17) <= 1));
}

#[test]
fn malformed_saved_definitions_and_comparisons_resolve_without_panics() {
    let mut theme = from_value(&option_theme(
        sample_options(),
        json!([
            {"when":{"opt":"amount","gte":0},"colors":{"panel":"#ffffff"}}
        ]),
    ))
    .unwrap();
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let original = theme.clone();
        theme.options[2].kind = OptionKind::Range { default: invalid, min: 0.0, max: 10.0, step: 1.0, unit: None };
        assert_eq!(resolve(&theme), resolve_base(&theme));
        theme = original.clone();
        theme.options[2].kind = OptionKind::Range { default: 5.0, min: invalid, max: 10.0, step: 1.0, unit: None };
        assert_eq!(resolve(&theme), resolve_base(&theme));
        theme = original.clone();
        theme.overlays[0].when = Condition::Range { opt: "amount".into(), gte: Some(invalid), lte: None };
        assert_eq!(resolve(&theme), resolve_base(&theme));
        theme = original;
    }
    theme.requires = REQUIREMENTS_LEVEL + 1;
    assert_eq!(resolve(&theme), resolve_base(&theme));
    assert!(effective_values(&theme, &BTreeMap::new()).0.is_empty());
}

#[test]
fn navigation_board_colours_are_themeable_and_roundtrip_on_both_bases() {
    for (base, tokens, colours) in [
        ("light", Tokens::light(), ["#e4e6eb", "#d5d8e1", "#636a7e", "#ffffff", "#15171e", "#eef0f4", "#ffffff"]),
        ("dark", Tokens::dark(), ["#363b48", "#414757", "#989eb1", "#242730", "#eceef2", "#15171e", "#1e2028"]),
    ] {
        for (actual, hex) in
            [tokens.nav_hover, tokens.nav_press, tokens.nav_dim, tokens.nav_viewport, tokens.nav_tip, tokens.nav_tip_ink, tokens.nav_field]
                .into_iter()
                .zip(colours)
        {
            assert_eq!(actual, parse_color(hex).unwrap(), "{base}: {hex}");
        }
        let old = from_value(&json!({"format":FORMAT,"name":"Old","base":base})).unwrap();
        assert_eq!(resolve(&old), tokens, "old themes retain the base's new navigation roles");
        assert_eq!(resolve(&from_value(&export("Board", old.base, &tokens, resolve_icon_palette(&old, &BTreeMap::new()))).unwrap()), tokens);
        let custom = from_value(&json!({"format":FORMAT,"name":"Custom","base":base,
            "colors":{"nav_press":"#123456","nav_tip":"#abcdef","nav_tip_key_border":"#01020380"}}))
        .unwrap();
        let custom_tokens = resolve(&custom);
        assert_eq!(custom_tokens.nav_press, parse_color("#123456").unwrap());
        assert_eq!(custom_tokens.nav_tip, parse_color("#abcdef").unwrap());
        assert_eq!(custom_tokens.nav_tip_key_border, parse_color("#01020380").unwrap());
        assert_eq!(
            resolve(&from_value(&export("Custom", custom.base, &custom_tokens, resolve_icon_palette(&custom, &BTreeMap::new()))).unwrap()),
            custom_tokens
        );
    }
}

#[test]
fn border_roles_roundtrip_on_either_base_and_preserve_legacy_defaults() {
    use torno_theme::{BorderRole, Borders};
    let settings = json!({
        "primary":{"width":4,"color":"#ffffff"}, "secondary":{"width":1.5,"color":"#aabbcc","pattern":"dotted"},
        "container":{"width":1,"color":"#a8c8ed"},
        "tertiary":{"width":0,"color":"#00000000"}, "control":{"width":0.5,"color":"#123456"},
        "primary_inset":{"width":0.75,"color":"#ffffff80","gap":12}
    });
    for base in ["dark", "light"] {
        let old = from_value(&json!({"format":FORMAT,"name":"Old","base":base})).unwrap();
        assert_eq!(resolve(&old).borders, Borders::LEGACY);
        let legacy = egui::Stroke::new(2.5, Color32::RED);
        for role in [BorderRole::Primary, BorderRole::Secondary, BorderRole::Tertiary, BorderRole::Container, BorderRole::Control] {
            assert_eq!(resolve(&old).borders.stroke(role, legacy), legacy);
        }
        let file = from_value(&json!({"format":FORMAT,"name":"New","base":base,"borders":settings})).unwrap();
        let t = resolve(&file);
        assert_eq!(t.primary_border(Color32::BLACK).width, 4.0);
        assert!(t.borders.secondary_dotted);
        assert_eq!(t.tertiary_border(Color32::WHITE).width, 0.0);
        assert_eq!(t.control_border_stroke(Color32::WHITE).color, Color32::from_rgb(0x12, 0x34, 0x56));
        assert_eq!(resolve(&from_value(&export("New", file.base, &t, resolve_icon_palette(&file, &BTreeMap::new()))).unwrap()), t);
        assert_eq!(serde_json::from_value::<ThemeFile>(serde_json::to_value(&file).unwrap()).unwrap(), file);
    }
    let saved: ThemeFile = serde_json::from_value(json!({"id":"old","name":"Old","base":"dark","colors":{}})).unwrap();
    assert!(saved.borders.is_empty());
    let partial = from_value(&json!({"format":FORMAT,"name":"Partial","base":"dark","borders":{"secondary":{"width":2,"color":"#ffffff"}}})).unwrap();
    assert_eq!(resolve(&partial).primary_border(Color32::RED), egui::Stroke::new(1.0, Color32::RED));
}

#[test]
fn surface_brightness_validation_matches_import_and_preference_updates() {
    let source = brightness_fixture();
    let theme = from_value(&source).unwrap();
    assert_eq!(theme.options[0].effect, Some(OptionEffect::SurfaceBrightness));
    assert_eq!(export_file(&theme)["requires"], 2);
    assert_eq!(serde_json::to_value(&theme).unwrap()["requires"], 2);
    assert_eq!(parse(&export_file(&theme).to_string()).unwrap(), theme);
    assert_eq!(serde_json::from_value::<ThemeFile>(serde_json::to_value(&theme).unwrap()).unwrap(), theme);
    for (min, max) in [(60, 120), (60, 100), (100, 120), (80, 110)] {
        let mut valid = source.clone();
        valid["options"][0]["min"] = json!(min);
        valid["options"][0]["max"] = json!(max);
        let imported = from_value(&valid).unwrap();
        let mut restored = theme.clone();
        restored.set_option_tables(&valid).unwrap();
        assert_eq!(restored, imported);
    }
    let mut cases = Vec::new();
    for (key, value) in [
        ("effect", json!(null)),
        ("effect", json!("unknown")),
        ("effect", json!({"surface_brightness":true})),
        ("effect", json!(["surface_brightness"])),
        ("effect", json!(true)),
        ("min", json!(59)),
        ("min", json!(101)),
        ("max", json!(121)),
        ("max", json!(99)),
        ("default", json!(90)),
        ("step", json!(0)),
        ("step", json!(2)),
        ("unit", json!("px")),
    ] {
        let mut invalid = source.clone();
        invalid["options"][0][key] = value;
        cases.push(invalid);
    }
    for option in [
        json!({"id":"exposure","type":"bool","default":true,"effect":"surface_brightness"}),
        json!({"id":"exposure","type":"choice","default":"a","values":[{"id":"a","label":{}},{"id":"b","label":{}}],
            "effect":"surface_brightness"}),
    ] {
        let mut invalid = source.clone();
        invalid["options"][0] = option;
        cases.push(invalid);
    }
    for key in ["default", "min", "max", "step"] {
        for value in [Value::Null, json!("NaN"), json!("Infinity"), json!(1e100), json!(-1e100)] {
            let mut invalid = source.clone();
            invalid["options"][0][key] = value;
            cases.push(invalid);
        }
    }
    for id in STANDARD_OPTIONS {
        let mut invalid = source.clone();
        invalid["options"][0]["id"] = json!(id);
        cases.push(invalid);
    }
    let mut duplicate = source.clone();
    let mut second = duplicate["options"][0].clone();
    second["id"] = json!("another_exposure");
    duplicate["options"].as_array_mut().unwrap().push(second);
    cases.push(duplicate);
    for level in [None, Some(0), Some(1)] {
        let mut invalid = source.clone();
        invalid.as_object_mut().unwrap().remove("requires");
        if let Some(level) = level {
            invalid["requires"] = json!(level);
        }
        assert!(from_value(&invalid).unwrap_err().contains("requires"));
        let mut legacy = ThemeFile { requires: level.unwrap_or(1), ..theme.clone() };
        let before = legacy.clone();
        assert!(legacy.set_option_tables(&invalid).unwrap_err().contains("requires"));
        assert_eq!(legacy, before, "invalid updates are atomic");
        assert_eq!(resolve(&legacy), resolve_base(&legacy), "restored legacy tables cannot enable effects");
    }
    for invalid in cases {
        assert!(parse(&invalid.to_string()).is_err(), "{invalid}");
        let mut restored = theme.clone();
        assert!(restored.set_option_tables(&invalid).is_err(), "{invalid}");
        assert_eq!(restored, theme, "invalid updates are atomic");
    }
    for number in ["NaN", "Infinity", "-Infinity", "1e400"] {
        let invalid = source.to_string().replace("\"default\":100", &format!("\"default\":{number}"));
        assert!(parse(&invalid).is_err(), "{number}");
    }
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for field in ["default", "min", "max", "step"] {
            let mut damaged = theme.clone();
            let OptionKind::Range { default, min, max, step, .. } = &mut damaged.options[0].kind else { panic!("range fixture") };
            match field {
                "default" => *default = invalid,
                "min" => *min = invalid,
                "max" => *max = invalid,
                _ => *step = invalid,
            }
            assert_eq!(resolve(&damaged), resolve_base(&damaged), "non-finite {field} disables restored effects");
        }
    }
}

#[test]
fn surface_brightness_saved_values_are_bounded_continuous_explicit_and_parent_gated() {
    let source = brightness_fixture();
    let theme = from_value(&source).unwrap();
    let saved = |value| BTreeMap::from([("exposure".into(), value)]);
    for (input, expected) in [(-100.0, 60.0), (59.0, 60.0), (121.0, 120.0), (f32::MAX, 120.0)] {
        let values = saved(OptionValue::Num(input));
        let (effective, notices) = effective_values(&theme, &values);
        assert_eq!(effective["exposure"], OptionValue::Num(expected));
        assert_eq!(notices, [OptionNotice { id: "exposure".into(), kind: OptionNoticeKind::Clamped }]);
        assert_eq!(resolve_with(&theme, &values), resolve_with(&theme, &saved(OptionValue::Num(expected))));
    }
    for (input, kind) in [
        (OptionValue::Num(f32::NAN), OptionNoticeKind::NonFinite),
        (OptionValue::Num(f32::INFINITY), OptionNoticeKind::NonFinite),
        (OptionValue::Num(f32::NEG_INFINITY), OptionNoticeKind::NonFinite),
        (OptionValue::Bool(true), OptionNoticeKind::WrongType),
        (OptionValue::Choice("100".into()), OptionNoticeKind::WrongType),
    ] {
        let values = saved(input);
        let (effective, notices) = effective_values(&theme, &values);
        assert_eq!(effective["exposure"], OptionValue::Num(100.0));
        assert_eq!(notices, [OptionNotice { id: "exposure".into(), kind }]);
        assert_eq!(resolve_with(&theme, &values), resolve(&theme));
    }
    for (percent, channel) in [(60.0, 60), (60.5, 61), (100.0, 100), (120.0, 120)] {
        let values = saved(OptionValue::Num(percent));
        assert!(effective_values(&theme, &values).1.is_empty());
        assert_eq!(resolve_with(&theme, &values).viewport_top, Color32::from_gray(channel));
    }
    let mut implicit = source.clone();
    implicit["options"][0].as_object_mut().unwrap().remove("effect");
    implicit["options"][0]["id"] = json!("brightness");
    let implicit = from_value(&implicit).unwrap();
    assert_eq!(resolve_with(&implicit, &BTreeMap::from([("brightness".into(), OptionValue::Num(60.0))])), resolve_base(&implicit));
    let mut gated = source;
    gated["options"][0]["parent"] = json!("enabled");
    gated["options"].as_array_mut().unwrap().push(json!({"id":"enabled","type":"bool","default":false}));
    let gated = from_value(&gated).unwrap();
    let mut values = saved(OptionValue::Num(60.0));
    assert_eq!(effective_values(&gated, &values).0["exposure"], OptionValue::Num(60.0));
    assert_eq!(resolve_with(&gated, &values), resolve_base(&gated));
    values.insert("enabled".into(), OptionValue::Bool(true));
    assert_eq!(resolve_with(&gated, &values).viewport_top, Color32::from_gray(60));
}

#[test]
fn builtin_metadata_rejects_missing_invalid_and_duplicate_order() {
    let text = |order: Value| json!({"format": FORMAT, "name": "Synthetic", "base": "dark", "provenance": "Original", "order": order}).to_string();
    let good = text(json!(10));
    assert!(read_builtin(&[("a", &good)]).is_ok());
    let earlier = text(json!(5));
    let ordered = read_builtin(&[("a", &good), ("b", &earlier)]).unwrap();
    assert_eq!(ordered.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    assert!(read_builtin(&[("a", &good), ("a", &earlier)]).is_err());
    assert!(read_builtin(&[("a", &good), ("b", &good)]).is_err());
    for order in [Value::Null, json!(-1), json!(1.5), json!("10")] {
        assert!(read_builtin(&[("a", &text(order))]).is_err());
    }
    assert!(read_builtin(&[]).is_err());
}

/// A built-in file is the look's, its per-tab surfaces keyed by the look's tab names: under a
/// host without a tab it names, it loads and that tab's surfaces are left out. A file a user
/// imports or saves that names such a tab is still refused, and a built-in's surfaces are
/// still checked. The kit's tests install no tab table, so no tab is the host's here.
#[test]
fn a_builtin_keeps_only_the_hosts_tabs_and_a_users_file_is_still_refused() {
    let theme = |surfaces: Value| {
        json!({"format": FORMAT, "name": "Tinted", "base": "dark", "provenance": "Original", "order": 1,
            "tabs": {"SKETCH": surfaces, "RENDER": {"viewport_top": "#202020"}}})
    };
    let good = theme(json!({"panel": "#102030"}));
    let read = read_builtin(&[("tinted", &good.to_string())]).unwrap();
    assert_eq!(read.len(), 1);
    assert!(read[0].tabs.is_empty(), "no tab of the host's is named");
    assert_eq!(resolve_for_tab(&read[0], &BTreeMap::new(), Some("SKETCH")), resolve(&read[0]));
    assert!(from_value(&good).unwrap_err().contains("`tabs`"), "a user's file is refused as before");
    let mut saved = ThemeFile::default();
    assert!(saved.set_tabs(&good).is_err(), "a saved theme's tabs are read as before");
    let bad = theme(json!({"panle": "#102030"}));
    assert!(read_builtin(&[("tinted", &bad.to_string())]).unwrap_err().contains("`tabs.SKETCH.panle` is not a tab surface"));
}

#[test]
fn a_short_file_sets_only_its_colours() {
    let t =
        parse(r##"{"format":"solidcraft-theme/1","name":"My Theme!","base":"light","colors":{"panel":"#102030","axis_z":"#0000ff80"}}"##).unwrap();
    assert_eq!((t.id.as_str(), t.name.as_str(), t.base), ("my-theme", "My Theme!", Base::Light));
    let p = resolve(&t);
    assert_eq!(p.panel, Color32::from_rgb(0x10, 0x20, 0x30));
    assert_eq!(p.axis_z, Color32::from_rgba_unmultiplied(0, 0, 255, 0x80));
    assert_eq!(p.text, Tokens::light().text);
}

/// A theme file written before the axes were one set (#976) still reads: its view triad and
/// Move gizmo lists colour every axis, the triad over the gizmo and `axis_*` over both.
#[test]
fn older_triad_and_gizmo_keys_colour_every_axis() {
    let file =
        |colors: &str| resolve(&parse(&format!(r#"{{"format":"solidcraft-theme/1","name":"Old","base":"dark","colors":{{{colors}}}}}"#)).unwrap());
    let (r, g, b, w) =
        (Color32::from_rgb(0xfb, 0x49, 0x34), Color32::from_rgb(0xb8, 0xbb, 0x26), Color32::from_rgb(0x83, 0xa5, 0x98), Color32::WHITE);
    let triad = r##""triad":["#fb4934","#b8bb26","#83a598"]"##;
    let gizmo = r##""gizmo":["#ffffff","#ffffff","#ffffff"]"##;
    assert_eq!(file(triad).axes(), [r, g, b]);
    assert_eq!(file(gizmo).axes(), [w, w, w]);
    assert_eq!(file(&format!("{gizmo},{triad}")).axes(), [r, g, b], "the triad over the gizmo");
    assert_eq!(file(&format!(r##"{triad},"axis_y":"#ffffff""##)).axes(), [r, w, b], "a file's own axis key wins");
    assert!(!keys().iter().any(|k| OLD_AXES.contains(k)), "an export writes axis_x, axis_y and axis_z only");
    let e = parse(r##"{"format":"solidcraft-theme/1","name":"x","base":"dark","colors":{"gizmo":["#000000"]}}"##).unwrap_err();
    assert!(e.contains("`gizmo` must be a list of 3 colours"), "{e}");
}

#[test]
fn older_navigator_colour_keys_read_as_the_new_names() {
    let file =
        |colors: &str| resolve(&parse(&format!(r#"{{"format":"solidcraft-theme/1","name":"Old","base":"dark","colors":{{{colors}}}}}"#)).unwrap());
    let old = file(r##""cube_face":"#102030","cube_border":"#112233","cube_text":"#223344","cube_hover":"#334455""##);
    assert_eq!(old.navigator_face, Color32::from_rgb(0x10, 0x20, 0x30));
    assert_eq!(old.navigator_border, Color32::from_rgb(0x11, 0x22, 0x33));
    assert_eq!(old.navigator_text, Color32::from_rgb(0x22, 0x33, 0x44));
    assert_eq!(old.navigator_hover, Color32::from_rgb(0x33, 0x44, 0x55));
    let both = file(r##""cube_face":"#102030","navigator_face":"#ffffff""##);
    assert_eq!(both.navigator_face, Color32::WHITE, "a file's own new key wins");
    assert!(keys().into_iter().all(|key| renamed(key) == Some(key)), "an export writes the new names only");
}

#[test]
fn older_exports_keep_active_overrides_without_retired_ui_settings() {
    let mut file = export("Older theme", Base::Dark, &Tokens::dark(), None);
    let colors = file.get_mut("colors").and_then(Value::as_object_mut).unwrap();
    colors.insert("panel".into(), json!("#102030"));
    colors.insert("logo".into(), json!(["#102030", "#405060", "#708090", "#000000"]));
    for key in RETIRED {
        colors.insert((*key).into(), json!("#abcdef"));
    }
    let imported = from_value(&file).unwrap();
    assert_eq!(resolve(&imported).panel, Color32::from_rgb(0x10, 0x20, 0x30));
    let resolved = resolve(&imported);
    assert_eq!(resolved.logo, [parse_color("#102030").unwrap(), parse_color("#405060").unwrap(), parse_color("#708090").unwrap()]);
    assert_eq!(
        export("Current", Base::Dark, &resolved, resolve_icon_palette(&imported, &BTreeMap::new()))["colors"]["logo"].as_array().unwrap().len(),
        3
    );
    assert_eq!(imported.colors.len(), keys().len());
    assert!(RETIRED.iter().all(|key| !imported.colors.contains_key(*key)));
}

#[test]
fn bad_files_are_refused_naming_every_bad_key() {
    let ok = r#""format":"solidcraft-theme/1","name":"x","base":"dark""#;
    for (text, want) in [
        ("[]".to_string(), "format"),
        (r#"{"format":"solidcraft-theme/2","name":"x","base":"dark"}"#.into(), "format"),
        (r#"{"format":"solidcraft-theme/1","name":" ","base":"dark"}"#.into(), "name"),
        (r#"{"format":"solidcraft-theme/1","name":"x","base":"blue"}"#.into(), "base"),
        (format!(r#"{{{ok},"colors":[]}}"#), "colors"),
        (format!(r##"{{{ok},"colors":{{"panle":"#000000","text":"red","triad":["#000000"],"icons.axes":"#000000"}}}}"##), "panle"),
        ("x".repeat(MAX_BYTES + 1), "KiB"),
    ] {
        let e = parse(&text).unwrap_err();
        assert!(e.contains(want), "{text:.80}: {e}");
    }
    let e = parse(&format!(r##"{{{ok},"colors":{{"panle":"#000000","text":"red","triad":["#000000"]}}}}"##)).unwrap_err();
    for k in ["panle", "text", "triad"] {
        assert!(e.contains(k), "{e}");
    }
    for c in ["#12345", "#1234567", "#gggggg", "282828", "#2828281"] {
        assert!(parse_color(c).is_none(), "{c}");
    }
}

/// A theme that sets its own body or edge colours without an isoparm colour gets isoparms
/// halfway between them; one that sets none keeps its base's; one that sets it, its own.
#[test]
fn isoparms_follow_a_themes_body_and_edges_unless_it_sets_them() {
    for base in [Base::Dark, Base::Light] {
        let defaults = if base.is_dark() { Tokens::dark() } else { Tokens::light() };
        let bare = from_value(&json!({"format": FORMAT, "name": "Bare", "base": base})).unwrap();
        assert_eq!(resolve(&bare).isoparm, defaults.isoparm);
        let edged =
            from_value(&json!({"format": FORMAT, "name": "Edged", "base": base, "colors": {"body": "#c0c0c0", "body_edge": "#000000"}})).unwrap();
        assert_eq!(resolve(&edged).isoparm, Color32::from_rgb(96, 96, 96));
        let own =
            from_value(&json!({"format": FORMAT, "name": "Own", "base": base, "colors": {"body_edge": "#000000", "isoparm": "#123456"}})).unwrap();
        assert_eq!(resolve(&own).isoparm, Color32::from_rgb(0x12, 0x34, 0x56));
    }
}

/// An export is a complete theme: importing it gives the same palette (to a unit of rounding
/// for translucent colours), on either base.
#[test]
fn export_then_import_gives_the_palette_back() {
    for (base, palette) in [(Base::Dark, Tokens::dark()), (Base::Light, Tokens::light())] {
        let file = export("Round trip", base, &palette, None);
        let t = from_value(&file).unwrap();
        assert_eq!(t.colors.len(), keys().len());
        let other = ThemeFile { base: if base.is_dark() { Base::Light } else { Base::Dark }, ..t.clone() };
        for back in [resolve(&t), resolve(&other)] {
            let (mut a, mut b) = (palette, back);
            for k in keys() {
                let (Some(x), Some(y)) = (slot(&mut a, k).map(|s| s.to_vec()), slot(&mut b, k).map(|s| s.to_vec())) else { continue };
                for (x, y) in x.iter().zip(&y) {
                    let close = x.to_array().iter().zip(y.to_array()).all(|(p, q)| p.abs_diff(q) <= 1);
                    assert!(close, "{k}: {x:?} vs {y:?}");
                }
            }
        }
    }
}

#[test]
fn optional_radii_preserve_old_files_and_saved_preferences() {
    for base in [Base::Dark, Base::Light] {
        let file = json!({"format": FORMAT, "name": "Old", "base": base});
        let parsed = from_value(&file).unwrap();
        let defaults = if base.is_dark() { Tokens::dark() } else { Tokens::light() };
        assert_eq!(resolve(&parsed), defaults);
        // Preferences serialize ThemeFile directly, without the export format wrapper.
        let stored = json!({"id": "old", "name": "Old", "base": base, "colors": {}});
        let old: ThemeFile = serde_json::from_value(stored).unwrap();
        assert_eq!(resolve(&old), defaults);
        let partial = from_value(&json!({"format": FORMAT, "name": "Partial", "base": base, "radii": {"control_radius": 0}})).unwrap();
        assert_eq!(resolve(&partial), Tokens { control_radius: 0, ..defaults });
    }
}

#[test]
fn every_radius_round_trips_through_export_and_preferences_on_either_base() {
    for values in [[0; 6], [1, 2, 3, 4, 5, 6], [32; 6]] {
        let mut tokens = Tokens::dark();
        for (key, value) in RADII.iter().zip(values) {
            *radius(&mut tokens, key).unwrap() = value;
        }
        for base in [Base::Dark, Base::Light] {
            let parsed = from_value(&export("Shapes", base, &tokens, None)).unwrap();
            let restored: ThemeFile = serde_json::from_value(serde_json::to_value(&parsed).unwrap()).unwrap();
            assert_eq!(radius_values(resolve(&restored)), values);
            assert_eq!(restored.radii.len(), RADII.len());
        }
    }
}

#[test]
fn invalid_radii_are_refused_and_hand_edited_preferences_resolve_safely() {
    for value in [json!(-1), json!(33), json!(256), json!(1.5), json!("4"), json!(null), json!(true), json!([4]), json!({})] {
        let error = from_value(&json!({"format": FORMAT, "name": "Bad", "base": "dark", "radii": {"control_radius": value}})).unwrap_err();
        assert!(error.contains("radii.control_radius"), "{error}");
    }
    assert!(from_value(&json!({"format": FORMAT, "name": "Bad", "base": "dark", "radii": []})).unwrap_err().contains("radii"));
    let error = from_value(&json!({"format": FORMAT, "name": "Bad", "base": "dark", "radii": {"typo": 4, "radius_sm": -1}})).unwrap_err();
    assert!(error.contains("radii.typo") && error.contains("radii.radius_sm"));
    let hand_edited = ThemeFile { radii: BTreeMap::from([("radius_sm".into(), 255), ("typo".into(), 6)]), ..Default::default() };
    assert_eq!(resolve(&hand_edited), Tokens::dark());
}

#[test]
fn a_followed_file_reloads_when_rewritten_and_keeps_the_last_good_theme() {
    let dir = std::env::temp_dir().join(format!("torno-theme-follow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("live.json");
    let path = file.to_string_lossy().to_string();
    let write = |panel: &str, extra: &str| {
        std::fs::write(&file, format!(r##"{{"format":"{FORMAT}","name":"Live","base":"dark","colors":{{"panel":"{panel}"{extra}}}}}"##)).unwrap();
    };
    let panel = |f: &Follow| f.theme().map(|t| resolve(t).panel);

    // Off by default: nothing is followed or read.
    let mut follow = Follow::default();
    assert_eq!(follow.path(""), "");
    assert_eq!(follow.poll("", 0.0, true), FollowChange::None);
    assert!(follow.theme().is_none() && follow.error().is_none());

    // A valid file applies; an unchanged one is not read again.
    write("#102030", "");
    assert_eq!(follow.poll(&path, 0.0, false), FollowChange::Loaded("Live".into()));
    assert_eq!(panel(&follow), Some(Color32::from_rgb(0x10, 0x20, 0x30)));
    assert_eq!(follow.poll(&path, 0.5, false), FollowChange::None, "polled at most every second");
    assert_eq!(follow.poll(&path, 1.5, false), FollowChange::None, "unchanged");

    // Rewritten (another size, so even a coarse modified time sees it): reloaded.
    write("#405060", r##","accent":"#aa3300""##);
    assert_eq!(follow.poll(&path, 1.6, false), FollowChange::None, "not due yet");
    assert_eq!(follow.poll(&path, 2.6, false), FollowChange::Loaded("Live".into()));
    assert_eq!(panel(&follow), Some(Color32::from_rgb(0x40, 0x50, 0x60)));

    // Half written, broken, missing or too big: the last good theme stays, the reason once.
    std::fs::write(&file, r#"{"format":"solidcraft-theme/1","name":"Li"#).unwrap();
    assert!(matches!(follow.poll(&path, 4.0, false), FollowChange::Failed(e) if e.contains("not a theme file")));
    assert_eq!(follow.poll(&path, 5.0, true), FollowChange::None, "the same reason is reported once");
    assert_eq!(panel(&follow), Some(Color32::from_rgb(0x40, 0x50, 0x60)));
    std::fs::write(&file, vec![b' '; MAX_BYTES + 1]).unwrap();
    assert!(matches!(follow.poll(&path, 6.0, false), FollowChange::Failed(e) if e.contains("KiB")));
    std::fs::remove_file(&file).unwrap();
    assert!(matches!(follow.poll(&path, 7.0, false), FollowChange::Failed(e) if e.contains("can't read")));
    assert_eq!(panel(&follow), Some(Color32::from_rgb(0x40, 0x50, 0x60)));
    assert!(follow.error().is_some());
    assert!(matches!(follow.poll(&dir.to_string_lossy(), 8.0, false), FollowChange::Failed(e) if e.contains("not a file")));

    // Written again completely: back on, the error gone.
    write("#708090", "");
    assert_eq!(follow.poll(&path, 9.0, false), FollowChange::Loaded("Live".into()));
    assert_eq!((panel(&follow), follow.error()), (Some(Color32::from_rgb(0x70, 0x80, 0x90)), None));

    // The launch flag's path wins over the preference's; an empty path stops following.
    follow.launch = Some(path.clone());
    assert_eq!(follow.path("/elsewhere.json"), path);
    follow.launch = None;
    assert_eq!(follow.poll("", 10.0, false), FollowChange::None);
    assert!(follow.theme().is_none());
    assert!(follow_path(&"x".repeat(MAX_FOLLOW_PATH + 1)).is_err() && follow_path("a\nb").is_err());
    assert!(follow_path("a\u{7}b").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
