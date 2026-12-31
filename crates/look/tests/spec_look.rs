// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of `torno-look` through its public API: what installing the look gives the kit,
//! which icon, role, accent and theme names keep resolving, and what each painter tells apart.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Instant;

use egui::{Color32, Context, FontFamily, Painter, Pos2, Rect, Shape, pos2, vec2};
use torno_look::{compass, fonts, glyphs, icons, pointer, themes};
use torno_theme::{ColorVision, Tokens};
use torno_ui_kit::icons::{self as kit_icons, Look};
use torno_ui_kit::{theme_files, type_face};

const ICON_IDS: &str = include_str!("spec_icon_ids.txt");

const ROLES: [&str; 16] = [
    "ink",
    "line",
    "passive-1",
    "passive-2",
    "passive-3",
    "gap",
    "guide",
    "active-1",
    "active-2",
    "active-3",
    "component-orange-1",
    "component-orange-2",
    "component-orange-3",
    "component-yellow-1",
    "component-yellow-2",
    "component-yellow-3",
];

const ACCENTS: [&str; 6] = ["surface", "form", "mesh", "sketch", "constraint", "construction"];

const THEMES: [&str; 25] = [
    "1-bit",
    "1-bit-dark",
    "akari",
    "amber-phosphor",
    "blueprint",
    "catppuccin-mocha",
    "cga",
    "clay",
    "clay-dark",
    "cupertino",
    "graphite",
    "green-phosphor",
    "gruvbox-dark",
    "gruvbox-light",
    "high-contrast",
    "nord",
    "nosferatu",
    "okibi",
    "one-dark",
    "onyx",
    "platinum-9",
    "solarized-dark",
    "solarized-light",
    "tokyo-night",
    "torno-95",
];

fn installed() -> Context {
    let ctx = Context::default();
    torno_look::install(&ctx);
    ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
    ctx
}

/// The shapes one frame of `draw` paints on its own layer, nested lists flattened.
fn painted(ctx: &Context, draw: impl Fn(&Painter)) -> Vec<Shape> {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("spec_look"));
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| draw(&ui.ctx().layer_painter(layer)));
    out.textures_delta.clear();
    fn flatten(shape: Shape, into: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(list) => list.into_iter().for_each(|s| flatten(s, into)),
            Shape::Noop => {}
            other => into.push(other),
        }
    }
    let mut shapes = Vec::new();
    out.shapes.into_iter().for_each(|clipped| flatten(clipped.shape, &mut shapes));
    shapes
}

fn texts(shapes: &[Shape]) -> Vec<String> {
    shapes.iter().filter_map(|s| if let Shape::Text(t) = s { Some(t.galley.text().to_owned()) } else { None }).collect()
}

fn bounds(shapes: &[Shape]) -> Rect {
    shapes.iter().fold(Rect::NOTHING, |r, s| r.union(s.visual_bounding_rect()))
}

fn fingerprint(shapes: &[Shape]) -> String {
    format!("{shapes:?}")
}

#[test]
fn install_gives_the_kit_the_icons_glyphs_themes_and_fonts_and_is_idempotent() {
    let ctx = installed();
    torno_look::install(&ctx);
    torno_look::install_tables();
    let second = installed();

    assert!(std::ptr::eq(kit_icons::installed(), &icons::SET));
    assert_eq!(kit_icons::glyphs::axis_radius(), compass::AXIS_RADIUS);
    assert_eq!(compass::AXIS_RADIUS, 15.0);
    assert_eq!(theme_files::builtin().len(), themes::BUILTIN.len());

    for ctx in [&ctx, &second] {
        let defs = ctx.fonts(|f| f.definitions().clone());
        for ((name, weight), family) in fonts::WEIGHTS.into_iter().zip(type_face::sans_families()) {
            assert_eq!(defs.families[&family].first().map(String::as_str), Some(name), "weight {weight}");
            assert!(defs.font_data.contains_key(name), "{name}");
        }
        let mono = defs.families[&FontFamily::Monospace].first().unwrap();
        assert_eq!(defs.font_data[mono].bytes(), fonts::ARCO_MONO);
        let heading = ctx.global_style().text_styles[&egui::TextStyle::Heading].family.clone();
        assert_eq!(heading, type_face::semibold(1.0).family);
    }
}

#[test]
fn the_weight_faces_are_four_rising_weights_of_arco_tecnica() {
    let weights: Vec<f32> = fonts::WEIGHTS.iter().map(|(_, w)| *w).collect();
    assert_eq!(weights, [400.0, 500.0, 600.0, 700.0]);
    let defs = fonts::definitions();
    for ((name, _), face) in fonts::WEIGHTS.into_iter().zip(fonts::ARCO_TECNICA) {
        assert_eq!(defs.font_data[name].bytes(), face, "{name}");
    }
    let proportional = &defs.families[&FontFamily::Proportional];
    assert_eq!(proportional.first().map(String::as_str), Some(fonts::WEIGHTS[0].0));
    assert!(proportional.len() > 1, "egui's own faces stay behind Arco as fallbacks");
}

#[test]
fn hack_is_the_last_fallback_of_every_sans_family() {
    let defs = fonts::definitions();
    assert!(defs.font_data.contains_key("Hack"));
    for family in type_face::sans_families() {
        assert_eq!(defs.families[&family].last().map(String::as_str), Some("Hack"), "{family:?}");
        assert_eq!(defs.families[&family].iter().filter(|n| *n == "Hack").count(), 1);
    }
    let again = fonts::with_symbol_fallback(defs.clone());
    for family in type_face::sans_families() {
        assert_eq!(again.families[&family], defs.families[&family]);
    }
    let mut without = defs.clone();
    without.font_data.remove("Hack");
    for list in without.families.values_mut() {
        list.retain(|n| n != "Hack");
    }
    let unchanged = fonts::with_symbol_fallback(without.clone());
    assert_eq!(unchanged.families, without.families);

    // Symbols that Arco lacks still draw.
    let ctx = installed();
    assert!(ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.0), "▲▼↑↓→")));
}

#[test]
fn apply_takes_a_hosts_own_definitions() {
    torno_look::install_tables();
    let ctx = Context::default();
    let mut defs = fonts::definitions();
    let data = defs.font_data[fonts::WEIGHTS[0].0].clone();
    defs.font_data.insert("host-face".into(), data);
    defs.families.get_mut(&FontFamily::Proportional).unwrap().push("host-face".into());
    fonts::apply(&ctx, defs);
    ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
    assert!(ctx.fonts(|f| f.definitions().font_data.contains_key("host-face")));
}

#[test]
fn every_icon_id_draws_something_that_is_not_the_placeholder() {
    torno_look::install_tables();
    let ids: Vec<&str> = ICON_IDS.lines().filter(|l| !l.is_empty()).collect();
    assert!(ids.len() >= 469);
    let mut missing = Vec::new();
    for id in &ids {
        let found = icons::SET.resolve(id);
        if found.placeholder {
            missing.push(*id);
            continue;
        }
        for px in [16u32, 32] {
            let doc = icons::SET.doc_for(found.master, px).unwrap();
            let look = Look::themed(true, found.accent, ColorVision::Off);
            let picture = kit_icons::render(doc, look, px).unwrap();
            assert!(picture.pixels().iter().any(|p| p.alpha() > 0), "{id} is blank at {px}");
        }
    }
    assert!(missing.is_empty(), "no drawing for {missing:?}");
    assert!(icons::SET.resolve("no_such_icon_here").placeholder);
}

#[test]
fn role_and_accent_names_stay_usable_by_theme_files() {
    torno_look::install_tables();
    for dark in [false, true] {
        for vision in [ColorVision::Off, ColorVision::Protan, ColorVision::Deutan, ColorVision::Tritan] {
            let look = Look::themed(dark, None, vision);
            for role in ROLES {
                let colour = icons::SET.role_colour(role, look);
                assert_ne!(colour, Color32::from_rgb(255, 0, 255), "role {role} is unknown");
                assert_eq!(colour == Color32::TRANSPARENT, role == "gap", "{role}");
            }
        }
    }
    for accent in ACCENTS {
        assert!(icons::SET.accent_index(accent).is_some(), "accent {accent}");
        assert!(icons::ACCENT_NAMES.contains(&accent));
    }
    for role in ROLES {
        assert!(icons::ROLE_NAMES.contains(&role));
    }
    // The tables hang together: one source colour per role, one entry per accent, indices in range.
    assert_eq!(icons::ROLE_NAMES.len(), icons::ROLE_SOURCE_HEX.len());
    assert_eq!(icons::ACCENT_NAMES.len(), icons::ACCENTS.len());
    for side in icons::PALETTE {
        assert_eq!(side.len(), icons::ROLE_NAMES.len());
    }
    for (_, accent, role, _, _) in icons::ACCENT_VARIANTS {
        assert!(*accent < icons::ACCENT_NAMES.len() && *role < icons::ROLE_NAMES.len());
    }
    // Destructive actions keep an accent of their own.
    assert!(icons::SET.accent_index(icons::DATA.danger_accent).is_some());
}

#[test]
fn the_builtin_theme_ids_stay_resolvable() {
    let ids: Vec<&str> = themes::BUILTIN.iter().map(|(id, _)| *id).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]), "sorted and unique: {ids:?}");
    for id in THEMES {
        assert!(ids.contains(&id), "{id} is missing");
    }
    assert!(themes::BUILTIN.iter().all(|(_, json)| json.contains("\"provenance\"")));
    torno_look::install_tables();
    let read = theme_files::read_builtin(themes::BUILTIN).unwrap();
    assert_eq!(read.len(), themes::BUILTIN.len());
    for id in THEMES {
        assert!(theme_files::find(id, &[]).is_some(), "{id} is not found");
    }
}

#[test]
fn every_builtin_theme_keeps_text_readable() {
    torno_look::install_tables();
    let mut failures = Vec::new();
    let mut all: Vec<(String, Tokens)> = vec![("dark".into(), Tokens::dark()), ("light".into(), Tokens::light())];
    all.extend(theme_files::read_builtin(themes::BUILTIN).unwrap().iter().map(|t| (t.id.clone(), theme_files::resolve(t))));
    for (id, t) in &all {
        let on = torno_theme::composite;
        let hover_panel = on(t.hover, t.panel);
        let hover_dialog = on(t.hover, t.dialog_body);
        let selected = on(t.selected_bg, t.dialog_body);
        for (what, ink, fill, floor) in [
            ("text on panel", t.text, t.panel, 4.5),
            ("form ink on dialog", t.form_ink, t.dialog_body, 4.5),
            ("dim text on panel", t.text_dim, t.panel, 3.0),
            ("dim text on toolbar", t.text_dim, t.toolbar, 3.0),
            ("dim text on hover", t.text_dim, hover_panel, 3.0),
            ("dim form text on hover", t.form_dim, hover_dialog, 3.0),
            ("success text on dialog", t.form_success, t.dialog_body, 3.0),
            ("selected ink on selection", t.selected_ink, selected, 4.5),
        ] {
            let ratio = torno_theme::contrast_ratio(ink, fill);
            if ratio < floor {
                failures.push(format!("{id}: {what} {ratio:.2} < {floor}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn compass_ends_tell_axis_sign_and_hover_apart() {
    let ctx = installed();
    let t = Tokens::get();
    let centre = pos2(100.0, 100.0);
    let end = |name: &str, d: [f64; 3], at: Pos2, depth: f64, hovered: bool, scale: f32| {
        painted(&ctx, |p| compass::axis_tip_scaled(p, centre, name, d, at, depth, hovered, t, scale))
    };
    let at = pos2(150.0, 100.0);
    let positive = end("x", [1.0, 0.0, 0.0], at, 0.5, false, 1.0);
    let negative = end("-x", [-1.0, 0.0, 0.0], at, 0.5, false, 1.0);
    assert_eq!(texts(&positive), ["X"]);
    assert!(texts(&negative).is_empty());

    // The axis colour follows the first non-zero component.
    for (d, colour) in [([1.0, 0.0, 0.0], t.axis_x), ([0.0, 1.0, 0.0], t.axis_y), ([0.0, 0.0, 1.0], t.axis_z)] {
        let shapes = end("a", d, at, 0.5, false, 1.0);
        assert!(shapes.iter().any(|s| matches!(s, Shape::Circle(c) if c.center == at && c.fill == colour)), "{d:?}");
    }

    // A positive end that points away is told apart (a negative one is always dim), and
    // hovering changes what is seen for both.
    let away = end("x", [1.0, 0.0, 0.0], at, -0.5, false, 1.0);
    assert_ne!(fingerprint(&positive), fingerprint(&away));
    for name in ["x", "-x"] {
        let rest = fingerprint(&end(name, [1.0, 0.0, 0.0], at, 0.5, false, 1.0));
        assert_ne!(rest, fingerprint(&end(name, [1.0, 0.0, 0.0], at, 0.5, true, 1.0)), "{name} hovered");
    }

    // The end stays inside the kit's pointer target, and the negative end is the smaller one.
    // The first shape is the shaft, which runs from the centre.
    let disc = |shapes: &[Shape]| bounds(&shapes.iter().filter(|s| matches!(s, Shape::Circle(c) if c.center == at)).cloned().collect::<Vec<_>>());
    let target = Rect::from_center_size(at, vec2(2.0, 2.0) * compass::AXIS_RADIUS);
    for hovered in [false, true] {
        let big = disc(&end("x", [1.0, 0.0, 0.0], at, 0.5, hovered, 1.0));
        let small = disc(&end("-x", [-1.0, 0.0, 0.0], at, 0.5, hovered, 1.0));
        assert!(target.expand(0.5).contains_rect(big), "{big:?}");
        assert!(small.width() < big.width(), "{small:?} {big:?}");
    }
    let doubled = disc(&end("x", [1.0, 0.0, 0.0], at, 0.5, false, 2.0));
    assert!((doubled.width() - 2.0 * disc(&positive).width()).abs() < 2.0);

    // Degenerate input draws without failing.
    end("", [0.0; 3], centre, f64::NAN, true, 1.0);
}

#[test]
fn glyphs_draw_distinct_shapes_within_their_slot() {
    let ctx = installed();
    let c = pos2(100.0, 100.0);
    let slot = Rect::from_center_size(c, vec2(16.0, 16.0));
    let mut seen = Vec::new();
    for what in ["first", "back", "forward", "play", "pause", "last"] {
        let shapes = painted(&ctx, |p| glyphs::transport_glyph(p, c, what, Color32::WHITE));
        assert!(!shapes.is_empty(), "{what}");
        assert!(slot.contains_rect(bounds(&shapes)), "{what}: {:?}", bounds(&shapes));
        let print = fingerprint(&shapes);
        assert!(!seen.contains(&print), "{what} looks like another");
        seen.push(print);
    }

    let r = Rect::from_min_size(pos2(40.0, 40.0), vec2(14.0, 14.0));
    let badge = |name: &str| painted(&ctx, |p| glyphs::badge(p, r, name, Color32::WHITE));
    assert!(!badge("lock").is_empty());
    assert!(!badge("pin").is_empty());
    assert_ne!(fingerprint(&badge("lock")), fingerprint(&badge("pin")));
    assert!(badge("something_else").is_empty());

    let pin = |on| painted(&ctx, |p| glyphs::pin_icon(p, r, on, Color32::WHITE));
    assert!(!pin(true).is_empty() && !pin(false).is_empty());
    assert_ne!(fingerprint(&pin(true)), fingerprint(&pin(false)));

    let crumb = painted(&ctx, |p| glyphs::breadcrumb(p, c, Color32::WHITE));
    assert!(slot.contains_rect(bounds(&crumb)));

    let stroke = egui::Stroke::new(1.0, Color32::WHITE);
    let cross = painted(&ctx, |p| glyphs::cross(p, r, stroke));
    assert!(r.expand(1.0).contains_rect(bounds(&cross)) && bounds(&cross).expand(1.0).contains_rect(r));

    let mark = bounds(&painted(&ctx, |p| glyphs::brand_mark(p, c)));
    assert!(mark.height() > 12.0 && mark.height() < 28.0, "{mark:?}");
    for height in [20.0, 80.0] {
        let shape = bounds(&painted(&ctx, |p| glyphs::brand_mark_silhouette(p, pos2(200.0, 150.0), height, Color32::WHITE)));
        assert!((shape.height() - height).abs() <= height * 0.15 + 1.0, "{height}: {shape:?}");
    }

    // The kit's glyph table is wired to the same painters.
    assert_eq!(glyphs::GLYPHS.axis_radius, compass::AXIS_RADIUS);
    let through = painted(&ctx, |p| (glyphs::GLYPHS.transport)(p, c, "play", Color32::WHITE));
    let direct = painted(&ctx, |p| glyphs::transport_glyph(p, c, "play", Color32::WHITE));
    assert_eq!(fingerprint(&through), fingerprint(&direct));
}

#[test]
fn the_agent_pointer_points_at_its_tip_and_names_itself() {
    let ctx = installed();
    assert_eq!(pointer::agent(), Tokens::get().icons.agent);
    let tip = pos2(120.0, 90.0);
    let shapes = painted(&ctx, |p| pointer::paint(p, tip));
    assert_eq!(texts(&shapes), ["Agent"]);
    let all = bounds(&shapes);
    assert!((all.min.x - tip.x).abs() <= 3.0 && (all.min.y - tip.y).abs() <= 3.0, "{all:?}");
}

/// Numbers for the specification; run with `--ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn bench_look() {
    let start = Instant::now();
    torno_look::install_tables();
    println!("install_tables: {:?}", start.elapsed());
    let start = Instant::now();
    let ctx = installed();
    println!("install + first frame: {:?}", start.elapsed());
    drop(ctx);
    let ids: Vec<&str> = ICON_IDS.lines().filter(|l| !l.is_empty()).collect();
    for px in [16u32, 32] {
        let start = Instant::now();
        for id in &ids {
            let found = icons::SET.resolve(id);
            let doc = icons::SET.doc_for(found.master, px).unwrap();
            std::hint::black_box(kit_icons::render(doc, Look::themed(true, found.accent, ColorVision::Off), px));
        }
        let elapsed = start.elapsed();
        println!("render {} icons at {px} px: {elapsed:?} ({:?} each)", ids.len(), elapsed / ids.len() as u32);
    }
    let start = Instant::now();
    for _ in 0..10 {
        std::hint::black_box(theme_files::read_builtin(themes::BUILTIN).unwrap());
    }
    println!("read_builtin ({} themes): {:?}", themes::BUILTIN.len(), start.elapsed() / 10);
    let svg: usize = icons::MASTERS.iter().map(|(_, _, s)| s.len()).sum();
    let json: usize = themes::BUILTIN.iter().map(|(_, s)| s.len()).sum();
    println!(
        "embedded: {} masters {svg} B, themes {json} B, fonts {} B",
        icons::MASTERS.len(),
        fonts::ARCO_TECNICA.iter().map(|face| face.len()).sum::<usize>() + fonts::ARCO_MONO.len()
    );
}
