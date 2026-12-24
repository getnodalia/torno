//! Black-box tests of the public interface of `torno-theme`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::{Color32, Stroke, pos2, vec2};
use nodalia_theme::{Accent, Mode, Rgba};
use torno_theme::*;

// ---------------------------------------------------------------------------------------------
// Helpers

/// Theme state is per thread, and a test runner may reuse threads.
fn fresh() {
    set_published(None);
    set_custom(None);
    set_logo_accent(false);
    set_viewport_dark(None);
    set_viewport_background(None);
    set_vision(ColorVision::Off);
    set_dark(true);
}

fn builtins() -> Vec<(String, bool, Tokens)> {
    let mut all = Vec::new();
    for dark in [false, true] {
        for mode in ColorVision::ALL {
            let name = format!("{} {}", if dark { "dark" } else { "light" }, mode.id());
            all.push((name, dark, Tokens::themed(dark, mode)));
        }
    }
    all
}

fn over(top: Color32, under: Color32) -> Color32 {
    composite(top, under)
}

fn ratio(ink: Color32, ground: Color32) -> f64 {
    contrast_ratio(over(ink, ground), ground)
}

fn rgb_of(c: Color32) -> (u8, u8, u8) {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    (r, g, b)
}

fn from_ndl(c: Rgba) -> (u8, u8, u8) {
    (c.r, c.g, c.b)
}

fn linear(v: u8) -> f64 {
    torno_color::srgb::decode8(v)
}

/// Machado et al. 2009, severity 1, on linear RGB.
fn simulate(c: Color32, mode: ColorVision) -> [f64; 3] {
    let v = [linear(c.r()), linear(c.g()), linear(c.b())];
    let m: [[f64; 3]; 3] = match mode {
        ColorVision::Off => return v,
        ColorVision::Protan => [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        ColorVision::Deutan => [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        ColorVision::Tritan => [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
    };
    m.map(|row| (row[0] * v[0] + row[1] * v[1] + row[2] * v[2]).clamp(0.0, 1.0))
}

fn lab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    [116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))]
}

/// CIEDE2000.
fn delta_e(p: [f64; 3], q: [f64; 3]) -> f64 {
    let pow7 = |v: f64| (v.powi(7) / (v.powi(7) + 25f64.powi(7))).sqrt();
    let c_mean = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
    let g = 0.5 * (1.0 - pow7(c_mean));
    let (a1, a2) = (p[1] * (1.0 + g), q[1] * (1.0 + g));
    let (c1, c2) = (a1.hypot(p[2]), a2.hypot(q[2]));
    let hue = |a: f64, b: f64| if a == 0.0 && b == 0.0 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
    let (h1, h2) = (hue(a1, p[2]), hue(a2, q[2]));
    let dl = q[0] - p[0];
    let dc = c2 - c1;
    let mut dh = h2 - h1;
    if c1 * c2 == 0.0 {
        dh = 0.0;
    } else if dh > 180.0 {
        dh -= 360.0;
    } else if dh < -180.0 {
        dh += 360.0;
    }
    let dh_big = 2.0 * (c1 * c2).sqrt() * (dh / 2.0).to_radians().sin();
    let l_mean = (p[0] + q[0]) / 2.0;
    let c_bar = (c1 + c2) / 2.0;
    let h_bar = if c1 * c2 == 0.0 {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        (h1 + h2) / 2.0
    } else if h1 + h2 < 360.0 {
        (h1 + h2 + 360.0) / 2.0
    } else {
        (h1 + h2 - 360.0) / 2.0
    };
    let cos = |d: f64| d.to_radians().cos();
    let t = 1.0 - 0.17 * cos(h_bar - 30.0) + 0.24 * cos(2.0 * h_bar) + 0.32 * cos(3.0 * h_bar + 6.0) - 0.20 * cos(4.0 * h_bar - 63.0);
    let d_theta = 30.0 * (-((h_bar - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * pow7(c_bar);
    let sl = 1.0 + 0.015 * (l_mean - 50.0).powi(2) / (20.0 + (l_mean - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * c_bar;
    let sh = 1.0 + 0.015 * c_bar * t;
    let rt = -(2.0 * d_theta).to_radians().sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dh_big / sh).powi(2) + rt * (dc / sc) * (dh_big / sh)).sqrt()
}

fn luminance(c: Color32) -> f64 {
    0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
}

fn marker(n: u8) -> Color32 {
    Color32::from_rgb(n, n.wrapping_add(1), n.wrapping_add(2))
}

/// Runs one headless frame and returns how many shapes were painted by `paint`.
fn shapes(ctx: &egui::Context, mut paint: impl FnMut(&mut egui::Ui)) -> Vec<egui::Shape> {
    fn flatten(shape: egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(list) => list.into_iter().for_each(|s| flatten(s, out)),
            egui::Shape::Noop => {}
            other => out.push(other),
        }
    }
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| paint(ui));
    output.textures_delta.clear();
    let mut all = Vec::new();
    for clipped in output.shapes {
        flatten(clipped.shape, &mut all);
    }
    all
}

// ---------------------------------------------------------------------------------------------
// Mode and palette state

#[test]
fn a_new_thread_starts_dark_with_nothing_set() {
    std::thread::spawn(|| {
        assert!(is_dark());
        assert!(viewport_dark());
        assert_eq!(vision(), ColorVision::Off);
        assert_eq!(custom(), None);
        let env = Environment::current();
        assert_eq!((env.dark, env.vision, env.logo, env.viewport, env.background), (true, ColorVision::Off, false, None, None));
        assert!(!tab_surfaces_enabled());
        assert_eq!(Tokens::get(), Tokens::dark());
        assert_eq!(Tokens::view(), Tokens::dark());
    })
    .join()
    .unwrap();
}

#[test]
fn state_does_not_leak_between_threads() {
    fresh();
    set_dark(false);
    set_vision(ColorVision::Tritan);
    std::thread::spawn(|| {
        assert!(is_dark());
        assert_eq!(vision(), ColorVision::Off);
    })
    .join()
    .unwrap();
    assert!(!is_dark());
}

#[test]
fn get_follows_dark_and_vision() {
    fresh();
    for dark in [false, true] {
        set_dark(dark);
        assert_eq!(is_dark(), dark);
        let plain = if dark { Tokens::dark() } else { Tokens::light() };
        assert_eq!(Tokens::get(), plain);
        assert_eq!(Tokens::base(), plain);
        for mode in ColorVision::ALL {
            set_vision(mode);
            assert_eq!(vision(), mode);
            assert_eq!(Tokens::get(), plain.with_vision(dark, mode));
            assert_eq!(Tokens::themed(dark, mode), plain.with_vision(dark, mode));
            assert_eq!(Tokens::get_in(ColorVision::Off), plain);
        }
        set_vision(ColorVision::Off);
    }
    assert_ne!(Tokens::light(), Tokens::dark());
}

#[test]
fn built_in_palettes_are_usable_in_const_context() {
    const LIGHT: Tokens = Tokens::light();
    const DARK: Tokens = Tokens::dark();
    const AXES: [Color32; 3] = DARK.axes();
    assert_eq!(AXES, [DARK.axis_x, DARK.axis_y, DARK.axis_z]);
    assert_eq!(LIGHT, Tokens::light());
}

#[test]
fn custom_palette_applies_only_to_its_own_darkness_and_counts_changes() {
    fresh();
    let tokens = Tokens { panel: marker(10), text: marker(200), ..Tokens::dark() };
    let start = Environment::current().custom_generation;
    assert!(set_custom(Some(Custom { dark: true, tokens })));
    let once = Environment::current().custom_generation;
    assert_ne!(once, start);
    assert!(!set_custom(Some(Custom { dark: true, tokens })));
    assert_eq!(Environment::current().custom_generation, once);
    assert_eq!(custom(), Some(Custom { dark: true, tokens }));
    assert_eq!(Tokens::get(), tokens);
    assert_eq!(Tokens::themed(false, ColorVision::Off), Tokens::light());
    set_dark(false);
    assert_eq!(Tokens::get(), Tokens::light());
    set_dark(true);
    assert!(set_custom(None));
    assert!(!set_custom(None));
    assert_ne!(Environment::current().custom_generation, once);
    assert_eq!(Tokens::get(), Tokens::dark());
}

#[test]
fn scoped_tokens_restore_the_previous_palette_when_dropped() {
    fresh();
    let outer = Tokens { panel: marker(20), ..Tokens::dark() };
    let inner = Tokens { panel: marker(40), ..Tokens::dark() };
    {
        let _a = scoped_tokens(outer);
        assert_eq!(Tokens::get(), outer);
        {
            let _b = scoped_tokens(inner);
            assert_eq!(Tokens::get(), inner);
        }
        assert_eq!(Tokens::get(), outer);
    }
    assert_eq!(custom(), None);
    assert_eq!(Tokens::get(), Tokens::dark());
    set_dark(false);
    let _c = scoped_tokens(outer);
    assert_eq!(custom().map(|c| c.dark), Some(false));
}

#[test]
fn panel_override_is_verbatim_nests_and_leaves_the_theme_alone() {
    fresh();
    set_vision(ColorVision::Protan);
    set_logo_accent(true);
    let before = Environment::current();
    let base = Tokens::base();
    let a = Tokens { panel: marker(50), ..Tokens::light() };
    let b = Tokens { panel: marker(60), ..Tokens::light() };
    {
        let _a = scoped_panel_tokens(a);
        assert_eq!(Tokens::get(), a);
        assert_eq!(Tokens::get_in(ColorVision::Tritan), a);
        {
            let _b = scoped_panel_tokens(b);
            assert_eq!(Tokens::get(), b);
        }
        assert_eq!(Tokens::get(), a);
        assert_eq!(Environment::current(), before);
        assert_eq!(Tokens::base(), base);
        assert_eq!(custom(), None);
    }
    assert_eq!(Tokens::get(), base);
}

#[test]
fn logo_accent_only_recolours_the_logo() {
    fresh();
    let plain = Tokens::get();
    assert!(set_logo_accent(true));
    assert!(!set_logo_accent(true));
    assert!(Environment::current().logo);
    let tinted = Tokens::get();
    let sum = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
    assert_eq!(tinted.logo[1], tinted.accent.to_opaque());
    assert!(sum(tinted.logo[0]) > sum(tinted.logo[1]) && sum(tinted.logo[1]) > sum(tinted.logo[2]));
    assert_eq!(Tokens { logo: plain.logo, ..tinted }, plain);
    assert!(set_logo_accent(false));
    assert_eq!(Tokens::get(), plain);
}

#[test]
fn viewport_darkness_and_background_reach_only_the_viewport() {
    fresh();
    assert_ne!(Tokens::dark().viewport_top, Tokens::light().viewport_top);
    set_viewport_dark(Some(false));
    assert!(!viewport_dark() && is_dark());
    assert_eq!(Environment::current().viewport, Some(false));
    let mixed = Tokens::dark().with_viewport(Tokens::light());
    assert_eq!(Tokens::base(), mixed);
    assert_eq!(Tokens::get(), mixed);
    assert_eq!(Tokens::view(), Tokens::light());

    set_viewport_background(Some([3, 7, 11]));
    let flat = Color32::from_rgb(3, 7, 11);
    for t in [Tokens::base(), Tokens::get(), Tokens::view()] {
        assert_eq!((t.viewport_top, t.viewport_bottom), (flat, flat));
    }
    assert_eq!(Environment::current().background, Some([3, 7, 11]));
    assert_eq!(Tokens::themed(true, ColorVision::Off), Tokens::dark(), "themed ignores viewport overrides");
    set_viewport_dark(None);
    set_viewport_background(None);
    assert_eq!(Tokens::get(), Tokens::dark());
    assert_eq!(Tokens::view(), Tokens::dark());
}

#[test]
fn with_background_and_with_viewport_touch_only_what_they_say() {
    let dark = Tokens::dark();
    assert_eq!(dark.with_background(None), dark);
    let c = Color32::from_rgb(9, 8, 7);
    assert_eq!(dark.with_background(Some([9, 8, 7])), Tokens { viewport_top: c, viewport_bottom: c, ..dark });

    let view = Tokens {
        body: marker(1),
        grid: marker(5),
        sketch: marker(9),
        axis_x: marker(13),
        sel_edge: marker(17),
        glyph_bg: marker(21),
        hover_face_lift: 3,
        continuity: [marker(25); 4],
        // None of these belong to the viewport.
        panel: marker(29),
        text: marker(33),
        accent: marker(37),
        overlay: marker(41),
        sketch_halo: marker(45),
        ..Tokens::light()
    };
    let mixed = dark.with_viewport(view);
    assert_eq!(
        (mixed.body, mixed.grid, mixed.sketch, mixed.axis_x, mixed.sel_edge, mixed.glyph_bg),
        (view.body, view.grid, view.sketch, view.axis_x, view.sel_edge, view.glyph_bg)
    );
    assert_eq!((mixed.hover_face_lift, mixed.continuity, mixed.analysis), (3, view.continuity, view.analysis));
    assert_eq!(
        (mixed.panel, mixed.text, mixed.accent, mixed.overlay, mixed.sketch_halo),
        (dark.panel, dark.text, dark.accent, dark.overlay, dark.sketch_halo)
    );
    assert_eq!((mixed.icons, mixed.logo, mixed.font_body, mixed.radius_md), (dark.icons, dark.logo, dark.font_body, dark.radius_md));
}

#[test]
fn environment_window_applies_logo_then_vision() {
    fresh();
    let authored = Tokens { panel: marker(70), ..Tokens::dark() };
    assert_eq!(Environment::current().window(authored), authored);
    set_vision(ColorVision::Deutan);
    let env = Environment::current();
    fresh();
    assert_eq!(env.window(authored), authored.with_vision(true, ColorVision::Deutan), "uses the snapshot, not the thread");
    set_logo_accent(true);
    let env = Environment::current();
    assert_eq!(env.window(authored).logo[1], authored.accent.to_opaque());
}

#[test]
fn published_frames_are_honoured_only_while_the_environment_matches() {
    fresh();
    let tokens = Tokens { panel: marker(80), viewport_top: marker(84), viewport_bottom: marker(88), accent: marker(92), ..Tokens::dark() };
    let view = Tokens { body: marker(96), ..Tokens::dark() };
    set_published(Some(PublishedTab { environment: Environment::current(), tokens, view, tab_surfaces: true }));
    assert!(tab_surfaces_enabled());
    assert_eq!(Tokens::get(), tokens);
    assert_eq!(Tokens::view(), view);
    assert_eq!(Tokens::base(), Tokens::dark(), "base ignores publication");
    assert_eq!(Tokens::themed(true, ColorVision::Off), Tokens::dark());

    // Asking for another colour vision mode keeps the tab's surfaces, not its other colours.
    let other = Tokens::get_in(ColorVision::Tritan);
    let mut expected = Tokens::themed(true, ColorVision::Tritan);
    Surfaces::of(tokens).apply(&mut expected);
    assert_eq!(other, expected);

    set_dark(false);
    assert!(!tab_surfaces_enabled());
    assert_eq!(Tokens::get(), Tokens::light());
    set_dark(true);
    assert_eq!(Tokens::get(), tokens, "stale frames are ignored, not destroyed");

    set_custom(Some(Custom { dark: true, tokens: Tokens::dark() }));
    assert_eq!(Tokens::get(), Tokens::dark());

    set_published(Some(PublishedTab { environment: Environment::current(), tokens, view, tab_surfaces: false }));
    assert!(!tab_surfaces_enabled());
    set_published(None);
    assert_eq!(Tokens::get(), Tokens::dark());
}

// ---------------------------------------------------------------------------------------------
// Surface fades and motion

#[test]
fn surfaces_read_and_write_three_fields() {
    let t = Tokens::light();
    let s = Surfaces::of(t);
    assert_eq!((s.panel, s.top, s.bottom), (t.panel, t.viewport_top, t.viewport_bottom));
    let mut d = Tokens::dark();
    s.apply(&mut d);
    assert_eq!(d, Tokens { panel: t.panel, viewport_top: t.viewport_top, viewport_bottom: t.viewport_bottom, ..Tokens::dark() });
}

#[test]
fn blend_has_exact_ends_and_is_eased_in_oklab() {
    let from = Surfaces { panel: Color32::from_rgba_unmultiplied(0, 0, 0, 128), top: Color32::BLACK, bottom: Color32::from_rgb(1, 2, 3) };
    let to = Surfaces { panel: Color32::from_rgba_unmultiplied(0, 0, 0, 64), top: Color32::WHITE, bottom: Color32::from_rgb(200, 100, 50) };
    assert_eq!(from.blend(to, 0.0), from);
    assert_eq!(from.blend(to, -3.0), from);
    assert_eq!(from.blend(to, 1.0), to);
    assert_eq!(from.blend(to, 7.0), to);
    let half = from.blend(to, 0.5);
    // Cubic ease-out at one half is 0.875. For neutrals, Oklab lightness is the cube root of luminance.
    let lightness = luminance(half.top).cbrt();
    assert!((lightness - 0.875).abs() < 0.01, "{lightness}");
    assert!(half.top.r().abs_diff(half.top.g()) <= 1 && half.top.g().abs_diff(half.top.b()) <= 1);
    assert!(half.panel.a().abs_diff(72) <= 1, "{}", half.panel.a());
    let _ = from.blend(to, f32::NAN);
}

#[test]
fn fade_sample_reports_progress_and_handles_bad_clocks() {
    let from = Surfaces::of(Tokens::dark());
    let to = Surfaces::of(Tokens::light());
    let fade = Fade { from, to, start: 10.0, seconds: 2.0 };
    assert_eq!(fade.sample(10.0), (from, true));
    assert_eq!(fade.sample(5.0), (from, true));
    let (mid, running) = fade.sample(11.0);
    assert!(running);
    assert_eq!(mid, from.blend(to, 0.5));
    assert_eq!(fade.sample(12.0), (to, false));
    assert_eq!(fade.sample(99.0), (to, false));
    assert_eq!(fade.sample(f64::NAN), (to, false));
    assert_eq!(fade.sample(f64::INFINITY), (to, false));
    for seconds in [0.0, -1.0, f64::NAN] {
        assert_eq!(Fade { seconds, ..fade }.sample(10.0), (to, false), "{seconds}");
    }
}

#[test]
fn motion_easing_is_a_bounded_cubic_ease_out() {
    assert_eq!(panel_motion_ease(0.0), 0.0);
    assert_eq!(panel_motion_ease(-4.0), 0.0);
    assert!((panel_motion_ease(0.5) - 0.875).abs() < 1e-6);
    assert!((panel_motion_ease(0.25) - (1.0 - 0.75f32.powi(3))).abs() < 1e-6);
    for p in [1.0, 2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(panel_motion_ease(p), 1.0, "{p}");
    }
}

#[test]
fn motion_duration_follows_the_context_within_the_design_band() {
    let ctx = egui::Context::default();
    let set = |seconds: f32| ctx.all_styles_mut(|s| s.animation_time = seconds);
    let low = nodalia_theme::duration::FAST as f32 / 1000.0 - 1e-4;
    let high = nodalia_theme::duration::NORMAL as f32 / 1000.0 + 1e-4;
    for t in [0.001, 0.14, 5.0] {
        set(t);
        let d = panel_motion_duration(&ctx, false);
        assert!((low..=high).contains(&d), "{t} -> {d}");
        assert_eq!(panel_motion_duration(&ctx, true), 0.0);
    }
    set(0.001);
    let short = panel_motion_duration(&ctx, false);
    set(5.0);
    assert!(short < panel_motion_duration(&ctx, false));
    for t in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        set(t);
        assert_eq!(panel_motion_duration(&ctx, false), 0.0, "{t}");
    }
}

// ---------------------------------------------------------------------------------------------
// Colour vision

#[test]
fn colour_vision_ids_round_trip_and_are_stable() {
    assert_eq!(ColorVision::ALL, [ColorVision::Off, ColorVision::Protan, ColorVision::Deutan, ColorVision::Tritan]);
    assert_eq!(ColorVision::default(), ColorVision::Off);
    let table = [(ColorVision::Off, "off"), (ColorVision::Protan, "protan"), (ColorVision::Deutan, "deutan"), (ColorVision::Tritan, "tritan")];
    for (mode, id) in table {
        assert_eq!(mode.id(), id);
        assert_eq!(ColorVision::from_id(id), Some(mode));
        assert_eq!(serde_json::to_value(mode).unwrap(), serde_json::json!(id));
        assert_eq!(serde_json::from_value::<ColorVision>(serde_json::json!(id)).unwrap(), mode);
        assert_eq!(serde_json::from_str::<ColorVision>(&format!("\"{id}\"")).unwrap(), mode);
        assert_eq!(mode.label_id(), format!("ui.colour_vision_{id}"));
        assert_eq!(mode.help_id(), format!("ui.colour_vision_{id}_tip"));
    }
    assert_eq!(ColorVision::from_id("Protan"), None);
    assert_eq!(ColorVision::from_id(""), None);
}

#[test]
fn unknown_stored_colour_vision_reads_as_off_without_failing() {
    for text in ["\"PROTAN\"", "\"achroma\"", "\"\"", "3", "-1", "2.5", "true", "null", "[]", "[\"tritan\"]", "{}", "{\"tritan\":null}"] {
        assert_eq!(serde_json::from_str::<ColorVision>(text).expect(text), ColorVision::Off, "{text}");
    }
    #[derive(serde::Deserialize)]
    struct Prefs {
        color_vision: ColorVision,
        after: u8,
    }
    let p: Prefs = serde_json::from_str(r#"{"color_vision":{"future":[1,2]},"after":7}"#).unwrap();
    assert_eq!((p.color_vision, p.after), (ColorVision::Off, 7));
}

#[test]
fn modes_substitute_state_colours_and_leave_surfaces_and_metrics() {
    for dark in [false, true] {
        let plain = if dark { Tokens::dark() } else { Tokens::light() };
        assert_eq!(plain.with_vision(dark, ColorVision::Off), plain);
        assert_eq!(plain.analysis, torno_color::AnalysisColors::DEFAULT);
        assert_eq!(plain.with_vision(dark, ColorVision::Protan), plain.with_vision(dark, ColorVision::Deutan));
        for mode in [ColorVision::Protan, ColorVision::Deutan, ColorVision::Tritan] {
            let t = plain.with_vision(dark, mode);
            assert_ne!(t, plain);
            assert!(t.analysis.hatch);
            assert_eq!([t.figure_axis_x, t.figure_axis_y, t.figure_axis_z], t.axes());
            assert_eq!((t.figure_ok, t.figure_warn, t.figure_conflict), (t.sketch_fixed, t.sketch, t.error));
            assert_eq!(
                (t.panel, t.panel_header, t.toolbar, t.dialog_body, t.app_bar, t.body, t.viewport_top, t.text, t.text_dim),
                (
                    plain.panel,
                    plain.panel_header,
                    plain.toolbar,
                    plain.dialog_body,
                    plain.app_bar,
                    plain.body,
                    plain.viewport_top,
                    plain.text,
                    plain.text_dim
                )
            );
            assert_eq!(
                (t.font_body, t.space_8, t.radius_md, t.control_height),
                (plain.font_body, plain.space_8, plain.radius_md, plain.control_height)
            );
            assert_eq!(t.continuity, plain.continuity);
        }
    }
}

#[test]
fn a_custom_palette_keeps_its_own_axes_in_the_illustrations_of_a_mode() {
    let custom = Tokens { axis_x: marker(100), ..Tokens::dark() };
    let protan = custom.with_vision(true, ColorVision::Protan);
    assert_eq!(protan.figure_axis_x, protan.axis_x);
}

#[test]
fn state_colours_stay_apart_for_the_colour_vision_each_mode_serves() {
    let mut failures = Vec::new();
    for (name, _, t) in builtins() {
        let mode = ColorVision::from_id(name.rsplit(' ').next().unwrap()).unwrap();
        if mode == ColorVision::Off {
            continue;
        }
        let vp = t.viewport_top;
        let card = t.dialog_body;
        let groups: [(&str, Color32, Vec<(&str, Color32)>); 7] = [
            (
                "sketch",
                vp,
                vec![
                    ("viewport", vp),
                    ("sketch", t.sketch),
                    ("fixed", t.sketch_fixed),
                    ("locked", t.sketch_locked),
                    ("conflict", t.sketch_conflict),
                    ("projected", t.sketch_projected),
                    ("lost", t.sketch_lost),
                ],
            ),
            ("form", card, vec![("ink", t.form_ink), ("error", t.form_error), ("success", t.form_success)]),
            ("box", vp, vec![("window", t.box_window), ("crossing", t.box_crossing)]),
            ("bend", vp, vec![("up", t.bend_up), ("down", t.bend_down)]),
            ("joint", vp, vec![("handle", t.joint_manipulator), ("axis", t.joint_axis)]),
            ("comb", vp, vec![("envelope", t.comb_envelope), ("teeth", t.comb_teeth)]),
            ("continuity", vp, vec![("g2", t.continuity[0]), ("g1", t.continuity[1]), ("g0", t.continuity[2]), ("gap", t.continuity[3])]),
        ];
        for (group, ground, colours) in groups {
            for (i, (a_name, a)) in colours.iter().enumerate() {
                for (b_name, b) in colours.iter().skip(i + 1) {
                    for seen_as in [ColorVision::Off, mode] {
                        let d = delta_e(lab(simulate(over(*a, ground), seen_as)), lab(simulate(over(*b, ground), seen_as)));
                        if d < 10.0 {
                            failures.push(format!("{name} {group} {a_name}/{b_name} seen as {}: {d:.1}", seen_as.id()));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn icon_stroke_constants_are_the_palette_colours() {
    use torno_theme::icon_strokes as s;
    let c = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    for (d, dark) in [(0, false), (1, true)] {
        let off = Tokens::themed(dark, ColorVision::Off);
        assert_eq!(off.sketch_accent, c(s::SKETCH_PRIMARY[d]));
        assert_eq!(off.glyph_text, c(s::CONSTRAINT_PRIMARY[d]));
        assert_eq!(off.construction_geom, c(s::CONSTRUCTION_PRIMARY[d]));
        for mode in [ColorVision::Protan, ColorVision::Deutan] {
            let t = Tokens::themed(dark, mode);
            assert_eq!(t.glyph_text, c(s::CONSTRAINT_RED_GREEN[d]));
            assert_eq!(t.construction_geom, c(s::CONSTRUCTION_RED_GREEN[d]));
        }
        let t = Tokens::themed(dark, ColorVision::Tritan);
        assert_eq!(t.sketch_accent, c(s::SKETCH_PRIMARY[d]));
        assert_eq!(t.glyph_text, c(s::CONSTRAINT_BLUE_YELLOW[d]));
        assert_eq!(t.construction_geom, c(s::CONSTRUCTION_BLUE_YELLOW[d]));
    }
}

#[test]
fn planes_are_tinted_as_construction_geometry() {
    let opaque = |c: Color32| {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        [r, g, b]
    };
    for dark in [false, true] {
        for mode in [ColorVision::Off, ColorVision::Protan, ColorVision::Deutan, ColorVision::Tritan] {
            let t = Tokens::themed(dark, mode);
            assert_eq!(t.origin_plane_edge, t.construction_geom);
            let want = opaque(t.construction_geom);
            for fill in [t.origin_plane, t.construction_plane] {
                assert!(fill.a() < 255);
                let got = opaque(fill);
                assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 4), "{got:?} vs {want:?}");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Appearance comes from Nodalia Design

#[test]
fn ndl_palette_is_the_engineering_palette_with_the_torno_accent() {
    for (dark, mode) in [(false, Mode::Light), (true, Mode::Dark)] {
        let want = nodalia_theme::engineering::palette(mode, Accent::Torno);
        let got = ndl::palette(dark);
        for (a, b) in [
            (got.surface_window, want.surface_window),
            (got.surface_panel, want.surface_panel),
            (got.surface_raised, want.surface_raised),
            (got.surface_overlay, want.surface_overlay),
            (got.surface_sunken, want.surface_sunken),
            (got.text_primary, want.text_primary),
            (got.accent_default, want.accent_default),
            (got.border_default, want.border_default),
        ] {
            assert_eq!((a.r, a.g, a.b, a.a), (b.r, b.g, b.b, b.a));
        }
        const OPAQUE: Color32 = ndl::c(nodalia_theme::Mode::Light.palette().text_primary);
        assert_eq!(rgb_of(OPAQUE), from_ndl(Mode::Light.palette().text_primary));
        assert_eq!(ndl::c(want.scrim_default).a(), 255);
    }
}

#[test]
fn viewport_helper_agrees_with_the_built_in_palettes() {
    for (dark, t) in [(false, Tokens::light()), (true, Tokens::dark())] {
        assert_eq!(ndl::viewport(dark), [t.viewport_top, t.grid, t.grid_major]);
    }
}

#[test]
fn chrome_tokens_take_their_colours_from_nodalia() {
    for (dark, t) in [(false, Tokens::light()), (true, Tokens::dark())] {
        let p = ndl::palette(dark);
        for (name, token, source) in [
            ("app_bar", t.app_bar, p.surface_window),
            ("app_bar_text", t.app_bar_text, p.text_primary),
            ("app_bar_tab_active", t.app_bar_tab_active, p.surface_raised),
            ("toolbar", t.toolbar, p.surface_panel),
            ("panel", t.panel, p.surface_panel),
            ("panel_header", t.panel_header, p.surface_raised),
            ("timeline", t.timeline, p.surface_panel),
            ("border", t.border, p.border_subtle),
            ("control_border", t.control_border, p.border_default),
            ("text", t.text, p.text_primary),
            ("text_dim", t.text_dim, p.text_secondary),
            ("icon", t.icon, p.text_secondary),
            ("accent", t.accent, p.accent_default),
            ("accent_soft", t.accent_soft, p.accent_subtle),
            ("on_accent", t.on_accent, p.text_on_accent),
            ("hover", t.hover, p.control_bg_hover),
            ("selected_ink", t.selected_ink, p.accent_text),
            ("selected_bg", t.selected_bg, p.selection_bg),
            ("error", t.error, p.status_danger_fg),
            ("warning", t.warning, p.status_warning_fg),
            ("dialog_bg", t.dialog_bg, p.surface_overlay),
            ("dialog_body", t.dialog_body, p.surface_overlay),
            ("dialog_border", t.dialog_border, p.border_subtle),
            ("form_ink", t.form_ink, p.text_primary),
            ("form_dim", t.form_dim, p.text_secondary),
            ("form_primary", t.form_primary, p.accent_text),
            ("form_error", t.form_error, p.status_danger_fg),
            ("form_error_fill", t.form_error_fill, p.status_danger_bg),
            ("form_success", t.form_success, p.status_success_fg),
            ("form_success_fill", t.form_success_fill, p.status_success_bg),
            ("nav_tip", t.nav_tip, p.surface_inverse),
            ("nav_tip_ink", t.nav_tip_ink, p.text_inverse),
            ("file_background", t.file_background, p.surface_window),
            ("figure_ground", t.figure_ground, p.surface_sunken),
        ] {
            assert_eq!(rgb_of(token), from_ndl(source), "{name} ({})", if dark { "dark" } else { "light" });
            assert_eq!(token.a(), 255, "{name}");
        }
    }
}

#[test]
fn library_labels_are_five_distinct_hues_in_their_order() {
    for t in [Tokens::light(), Tokens::dark()] {
        let [red, orange, green, blue, purple] = t.library_highlights;
        assert!(red.r() > red.g() && red.r() > red.b());
        assert!(orange.r() > orange.b() && orange.g() > orange.b());
        assert!(green.g() > green.r() && green.g() > green.b());
        assert!(blue.b() > blue.r());
        assert!(purple.b() > purple.g() && purple.r() > purple.g());
        let all = t.library_highlights;
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                assert_ne!(all[i], all[j]);
            }
        }
    }
}

#[test]
fn flat_viewport_literal_colours_and_built_in_borders() {
    for (name, _, t) in builtins() {
        assert_eq!(t.viewport_top, t.viewport_bottom, "{name}: no gradients");
        assert_eq!(t.sketch_halo, t.viewport_top, "{name}");
        assert_eq!(t.borders, Borders::LEGACY, "{name}");
        assert_eq!(t.file_image_tint, Color32::WHITE, "{name}");
        assert_eq!(t.figure_white, Color32::WHITE, "{name}");
        assert_eq!(t.figure_black, Color32::BLACK, "{name}");
        if name.ends_with(" off") {
            assert_eq!(t.sketch_conflict, t.error, "{name}");
        }
        assert!(luminance(t.figure_highlight) > 0.5 && luminance(t.figure_shadow) < 0.1, "{name}");
        let [x, y, z] = t.axes();
        assert!(x.r() > x.g() && x.r() > x.b(), "{name}: x is red");
        assert!(y.g() > y.b(), "{name}: y is green or blue-green");
        assert!(z.b() > z.r(), "{name}: z is blue");
        for c in [t.hover_profile, t.profile_fill, t.origin_plane, t.construction_plane, t.preview_cut] {
            assert!(c.a() < 255 && c.a() > 0, "{name}: translucent fills");
        }
        assert!(t.hover_face_lift > 0, "{name}");
        assert!(luminance(t.logo[0]) > luminance(t.logo[1]) && luminance(t.logo[1]) > luminance(t.logo[2]), "{name}: logo faces");
    }
}

#[test]
fn drawing_papers_look_the_same_in_every_theme() {
    let papers = |t: Tokens| {
        [
            t.paper_white,
            t.paper_ink,
            t.paper_blueprint,
            t.paper_blueprint_ink,
            t.paper_prussian_blue,
            t.paper_prussian_blue_ink,
            t.paper_dark,
            t.paper_dark_ink,
        ]
    };
    let want = papers(Tokens::light());
    for (name, _, t) in builtins() {
        assert_eq!(papers(t), want, "{name}");
        for [paper, ink] in [[0, 1], [2, 3], [4, 5], [6, 7]] {
            assert!(ratio(want[ink], want[paper]) >= 4.5, "{name} paper {paper}");
        }
    }
    assert!(want[2].b() > want[2].r() && want[4].b() > want[4].r(), "blue papers are blue");
    assert!(luminance(want[0]) > 0.8 && luminance(want[6]) < 0.1);
}

// ---------------------------------------------------------------------------------------------
// Contrast

#[test]
fn contrast_ratio_is_wcag() {
    assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    assert!((contrast_ratio(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 1e-9);
    let grey = Color32::from_rgb(0x77, 0x77, 0x77);
    assert!((contrast_ratio(grey, Color32::WHITE) - 4.478).abs() < 0.01);
}

#[test]
fn composite_is_gamma_space_source_over_and_opaque() {
    let half = Color32::from_rgba_unmultiplied(255, 255, 255, 128);
    let mixed = composite(half, Color32::BLACK);
    assert_eq!(mixed.a(), 255);
    assert!(mixed.r().abs_diff(128) <= 1 && mixed.r() == mixed.g() && mixed.g() == mixed.b(), "{mixed:?}");
    assert_eq!(composite(Color32::from_rgb(1, 2, 3), Color32::WHITE), Color32::from_rgb(1, 2, 3));
    assert_eq!(composite(Color32::TRANSPARENT, Color32::from_rgb(9, 8, 7)), Color32::from_rgb(9, 8, 7));
}

#[test]
fn srgb_clamps_rounds_and_survives_nan() {
    assert_eq!(srgb([0.0, 0.5, 1.0]), Color32::from_rgb(0, 128, 255));
    assert_eq!(srgb([-1.0, 2.0, f32::INFINITY]), Color32::from_rgb(0, 255, 255));
    assert_eq!(srgb([f32::NAN, 0.0, 0.0]), Color32::from_rgb(0, 0, 0));
}

#[test]
fn built_in_text_and_state_contrast() {
    let mut failures = Vec::new();
    for (name, _, t) in builtins() {
        let mut need = |label: &str, ink: Color32, ground: Color32, floor: f64| {
            let r = ratio(ink, ground);
            if r < floor {
                failures.push(format!("{name}: {label} {r:.2} < {floor}"));
            }
        };
        let body = t.dialog_body;
        for (ground_name, ground) in [
            ("panel", t.panel),
            ("panel_header", t.panel_header),
            ("toolbar", t.toolbar),
            ("timeline", t.timeline),
            ("dialog_bg", t.dialog_bg),
            ("field", t.field),
            ("control_fill", t.control_fill),
            ("hover", over(t.hover, t.panel)),
            ("accent_soft", over(t.accent_soft, t.panel)),
        ] {
            need(&format!("text on {ground_name}"), t.text, ground, 4.5);
        }
        for (ground_name, ground) in
            [("panel", t.panel), ("panel_header", t.panel_header), ("toolbar", t.toolbar), ("field", t.field), ("hover", over(t.hover, t.panel))]
        {
            need(&format!("text_dim on {ground_name}"), t.text_dim, ground, 4.5);
        }
        for (ground_name, ground) in [("app_bar", t.app_bar), ("tab", t.app_bar_tab_active), ("hover", over(t.app_bar_hover, t.app_bar))] {
            need(&format!("app_bar_text on {ground_name}"), t.app_bar_text, ground, 4.5);
        }
        need("on_accent", t.on_accent, t.accent, 4.5);
        need("selected_ink on selected_bg", t.selected_ink, over(t.selected_bg, body), 4.5);
        need("selected_ink on accent_soft", t.selected_ink, over(t.accent_soft, t.panel), 4.5);
        need("form_ink", t.form_ink, body, 4.5);
        need("form_dim", t.form_dim, body, 4.5);
        need("dialog_label", t.dialog_label, body, 4.5);
        need("form_primary", t.form_primary, body, 4.5);
        need("primary button", t.pref_on_accent, t.form_primary_fill, 4.5);
        need("form_primary on selected", t.form_primary, over(t.selected_bg, body), 2.0);
        need("form_error", t.form_error, over(t.form_error_fill, body), 4.5);
        need("form_success", t.form_success, over(t.form_success_fill, body), 4.5);
        need("error", t.error, t.panel, 4.5);
        need("warning", t.warning, t.panel, 4.5);
        need("nav_tip_ink", t.nav_tip_ink, t.nav_tip, 4.5);
        need("nav_dim", t.nav_dim, t.nav_viewport, 4.5);
        need("pref_note", t.pref_note, over(t.pref_note_fill, body), 4.5);
        need("pref_ok", t.pref_ok, over(t.pref_ok_fill, body), 4.5);
        need("pref_on_accent on figure_accent", t.pref_on_accent, t.figure_accent, 4.5);
        need("figure_accent on card", t.figure_accent, t.figure_card, 4.5);
        need("figure_accent on selected", t.figure_accent, over(t.selected_bg, body), 4.5);
        need("figure_line", t.figure_line, t.figure_ground, 3.0);
        need("navigator_text", t.navigator_text, t.navigator_face, 4.5);
        for (ground_name, ground) in [("top", t.viewport_top), ("bottom", t.viewport_bottom)] {
            need(&format!("dimension on {ground_name}"), t.dimension, ground, 4.5);
            need(&format!("dimension_driven on {ground_name}"), t.dimension_driven, ground, 3.0);
            need(&format!("isoparm on {ground_name}"), t.isoparm, ground, 1.5);
        }
        for (label, ink) in [("icon", t.icon), ("accent", t.accent)] {
            need(&format!("{label} on panel"), ink, t.panel, 3.0);
            need(&format!("{label} on toolbar"), ink, t.toolbar, 3.0);
        }
        for (label, ink) in [
            ("sketch", t.sketch),
            ("sketch_fixed", t.sketch_fixed),
            ("sketch_point", t.sketch_point),
            ("sketch_centerline", t.sketch_centerline),
            ("sel_edge", t.sel_edge),
        ] {
            need(&format!("{label} on viewport"), ink, t.viewport_top, 3.0);
        }
        need("body_edge", t.body_edge, t.body, 3.0);
        need("isoparm on body", t.isoparm, t.body, 1.5);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn assistant_status_dots_show_on_the_app_bar() {
    for (name, _, t) in builtins() {
        for (label, dot) in [("agent_ok", t.agent_ok), ("agent_busy", t.agent_busy)] {
            let r = ratio(dot, t.app_bar);
            assert!(r >= 3.0, "{name}: {label} {r:.2}");
        }
    }
}

#[test]
fn quiet_lines_stay_quiet() {
    for (name, _, t) in builtins() {
        // The flat look depends on it: see control_border_stroke.
        assert!(ratio(t.control_border, t.panel) < 3.0, "{name}");
        assert!(ratio(t.isoparm, t.body) < ratio(t.body_edge, t.body), "{name}");
        let (minor, major) = (ratio(t.grid, t.viewport_top), ratio(t.grid_major, t.viewport_top));
        assert!(minor > 1.0 && minor < major && major < 3.0, "{name}: grid {minor:.2} {major:.2}");
    }
}

// ---------------------------------------------------------------------------------------------
// Metrics

#[test]
fn metrics_are_ordered_shared_by_both_themes_and_large_enough() {
    let t = Tokens::dark();
    let l = Tokens::light();
    let spaces = |t: Tokens| [t.space_2, t.space_3, t.space_4, t.space_6, t.space_8, t.space_10, t.space_12, t.space_14, t.space_16, t.space_24];
    let fonts = |t: Tokens| {
        [
            t.font_badge,
            t.font_micro,
            t.font_panel,
            t.font_small,
            t.font_caption,
            t.font_body,
            t.font_label,
            t.font_button,
            t.font_heading,
            t.font_subtitle,
            t.font_intro,
            t.font_article_heading,
            t.font_page_heading,
            t.font_title,
            t.font_display,
        ]
    };
    let radii = |t: Tokens| [t.radius_sm, t.radius_md, t.radius_lg, t.radius_xl, t.control_radius, t.sketch_mode_radius];
    assert_eq!(spaces(t), spaces(l));
    assert_eq!(fonts(t), fonts(l));
    assert_eq!(radii(t), radii(l));
    for scale in [spaces(t).to_vec(), fonts(t).to_vec()] {
        assert!(scale.windows(2).all(|w| w[0] <= w[1]), "{scale:?}");
        assert!(scale.iter().all(|v| v.is_finite() && *v > 0.0));
        assert!(scale.first() < scale.last());
    }
    assert!(t.font_badge >= 0.75 * nodalia_theme::font_size::CAPTION);
    let [sm, md, lg, xl, ..] = radii(t);
    assert!(sm <= md && md <= lg && lg <= xl);
    assert!(radii(t).iter().all(|r| *r <= 32), "theme files refuse larger radii");
    for (name, v) in [
        ("control_height", t.control_height),
        ("form_button_height", t.form_button_height),
        ("form_close_size", t.form_close_size),
        ("sketch_mode_size", t.sketch_mode_size),
    ] {
        assert!(v >= nodalia_theme::size::TARGET_MIN, "{name} {v}");
    }
    assert!(t.form_footer_height >= t.form_button_height);
    assert!(t.form_header_height >= t.form_close_size);
    assert!(t.form_card_width > 2.0 * t.form_label_width);
    assert!(t.form_icon_inset >= 0.0 && 2.0 * t.form_icon_inset < t.control_height);
    for v in [t.form_gap_y, t.form_icon_size, t.form_inset, t.form_section_icon_size, t.sketch_palette_width, t.sketch_footer_icon_size] {
        assert!(v.is_finite() && v > 0.0);
    }
    assert!((0.0..=1.0).contains(&t.sketch_palette_alpha) && (0.0..=1.0).contains(&t.sketch_mode_tint));
    assert!((0.0..0.2).contains(&t.font_section_tracking));
    assert!(PANEL_INLINE_MAX_HEIGHT > t.control_height && PANEL_INLINE_MAX_HEIGHT <= 4.0 * t.control_height);
}

#[test]
fn checkbox_rows_meet_the_minimum_target_size() {
    assert!(Tokens::dark().form_checkbox_height >= nodalia_theme::size::TARGET_MIN);
}

// ---------------------------------------------------------------------------------------------
// Adjustments used by theme files

/// Every channel over black and over white.
fn readable_over_any(ink: Color32, surface: Color32) -> bool {
    [Color32::BLACK, Color32::WHITE].into_iter().all(|back| {
        let ground = composite(surface, back);
        contrast_ratio(composite(ink, ground), ground) >= 4.5
    })
}

fn surfaces_for_opacity(t: &Tokens) -> [Color32; 8] {
    [t.panel, t.panel_header, t.toolbar, t.timeline, t.dialog_bg, t.dialog_body, t.dialog_footer, t.overlay]
}

fn same_rgb(a: Color32, b: Color32) -> bool {
    // Premultiplied storage loses a little precision at low alpha.
    let (a, b) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
    (0..3).all(|i| a[i].abs_diff(b[i]) <= 4)
}

#[test]
fn panel_opacity_keeps_text_readable_and_changes_only_alpha() {
    for base in [Tokens::dark(), Tokens::light()] {
        let mut t = base;
        t.apply_panel_opacity(40.0);
        for (before, after) in surfaces_for_opacity(&base).into_iter().zip(surfaces_for_opacity(&t)) {
            assert!(same_rgb(before, after), "{before:?} {after:?}");
            for ink in [t.text, t.form_ink, t.dialog_label] {
                assert!(readable_over_any(ink, after), "{ink:?} on {after:?}");
            }
        }
        assert!(readable_over_any(t.nav_tip_ink, t.nav_tip));
        assert!(t.panel.a() < 255 && t.panel.a() >= 90, "{}", t.panel.a());
        let restored = Tokens {
            panel: base.panel,
            panel_header: base.panel_header,
            toolbar: base.toolbar,
            timeline: base.timeline,
            dialog_bg: base.dialog_bg,
            dialog_body: base.dialog_body,
            dialog_footer: base.dialog_footer,
            overlay: base.overlay,
            nav_tip: base.nav_tip,
            ..t
        };
        assert_eq!(restored, base);

        let mut low = base;
        low.apply_panel_opacity(-50.0);
        assert_eq!(low, t, "clamped to 40");
        let mut more = base;
        more.apply_panel_opacity(90.0);
        assert!(more.panel.a() >= t.panel.a() && more.panel.a() <= base.panel.a());
        for noop in [100.0, 250.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut same = base;
            same.apply_panel_opacity(noop);
            assert_eq!(same, base, "{noop}");
        }
    }
}

#[test]
fn surface_brightness_scales_surfaces_and_leaves_inks() {
    let base = Tokens {
        panel: Color32::from_rgb(100, 100, 100),
        field: Color32::from_rgba_unmultiplied(100, 100, 100, 200),
        overlay: Color32::TRANSPARENT,
        borders: Borders { primary: Some(Stroke::new(2.0, Color32::from_rgb(100, 100, 100))), ..Borders::default() },
        ..Tokens::dark()
    };
    let mut up = base;
    up.apply_surface_brightness(120.0);
    assert!(up.panel.r().abs_diff(120) <= 1 && up.panel.a() == 255);
    assert_eq!(up.field.a(), 200);
    assert!(up.field.to_srgba_unmultiplied()[0].abs_diff(120) <= 2);
    assert_eq!(up.overlay, Color32::TRANSPARENT);
    let line = up.borders.primary.unwrap();
    assert!(line.width == 2.0 && line.color.r().abs_diff(120) <= 1);
    assert_eq!(
        (up.text, up.text_dim, up.accent, up.accent_soft, up.selected_bg, up.axis_x, up.error, up.sketch, up.form_ink),
        (base.text, base.text_dim, base.accent, base.accent_soft, base.selected_bg, base.axis_x, base.error, base.sketch, base.form_ink)
    );
    let mut down = base;
    down.apply_surface_brightness(60.0);
    assert!(down.panel.r().abs_diff(60) <= 1);
    let mut clamped = base;
    clamped.apply_surface_brightness(1.0);
    assert_eq!(clamped, down);
    let mut clamped = base;
    clamped.apply_surface_brightness(9000.0);
    assert_eq!(clamped, up);
    for noop in [100.0, f32::NAN, f32::INFINITY] {
        let mut same = base;
        same.apply_surface_brightness(noop);
        assert_eq!(same, base, "{noop}");
    }
}

#[test]
fn a_tab_panel_is_made_opaque_enough_without_changing_its_colour() {
    let base = Tokens::dark();
    let mut fine = base;
    fine.protect_tab_panel();
    assert_eq!(fine, base);

    let [r, g, b, _] = base.panel.to_srgba_unmultiplied();
    let mut thin = Tokens { panel: Color32::from_rgba_unmultiplied(r, g, b, 40), ..base };
    let before = thin;
    thin.protect_tab_panel();
    assert!(thin.panel.a() > 40);
    assert!(same_rgb(thin.panel, base.panel));
    for ink in [thin.text, thin.text_dim, thin.form_ink, thin.dialog_label] {
        assert!(readable_over_any(ink, thin.panel));
    }
    assert_eq!(Tokens { panel: before.panel, ..thin }, before);

    // No opacity helps an ink that equals the panel: it ends opaque.
    let mut hopeless = Tokens { text: base.panel, panel: Color32::from_rgba_unmultiplied(r, g, b, 40), ..base };
    hopeless.protect_tab_panel();
    assert_eq!(hopeless.panel.a(), 255);
}

#[test]
fn navigator_fades_into_the_viewport_when_idle() {
    let t = Tokens::dark();
    assert_eq!(t.navigator(true), t);
    let idle = t.navigator(false);
    for (name, before, after) in [
        ("face", t.navigator_face, idle.navigator_face),
        ("text", t.navigator_text, idle.navigator_text),
        ("x", t.axis_x, idle.axis_x),
        ("y", t.axis_y, idle.axis_y),
        ("z", t.axis_z, idle.axis_z),
    ] {
        assert_ne!(before, after, "{name}");
        assert!(ratio(after, t.viewport_top) < ratio(before, t.viewport_top), "{name}");
        assert_eq!(after.a(), 255, "{name}");
    }
    let restored = Tokens {
        navigator_face: t.navigator_face,
        navigator_border: t.navigator_border,
        navigator_text: t.navigator_text,
        axis_x: t.axis_x,
        axis_y: t.axis_y,
        axis_z: t.axis_z,
        ..idle
    };
    assert_eq!(restored, t);
}

// ---------------------------------------------------------------------------------------------
// Panel readability helpers

#[test]
fn fallback_tokens_replace_panel_surfaces_and_inks_only() {
    fresh();
    for dark in [false, true] {
        set_dark(dark);
        let known = if dark { Tokens::dark() } else { Tokens::light() };
        set_custom(Some(Custom { dark, tokens: Tokens { text: marker(1), file_background: marker(2), ..known } }));
        let authored = Tokens { panel: marker(110), text: marker(114), accent: marker(118), space_8: known.space_8 + 3.0, ..known };
        let safe = panel_fallback_tokens(authored);
        assert_eq!(safe.panel, known.file_background.to_opaque());
        assert_eq!(safe.panel_header, safe.panel);
        assert_eq!((safe.text, safe.form_ink, safe.dialog_label), (known.text, known.text, known.text));
        assert_eq!((safe.text_dim, safe.form_dim), (known.text_dim, known.text_dim));
        assert_eq!((safe.accent, safe.space_8), (authored.accent, authored.space_8));
        let restored = Tokens {
            panel: authored.panel,
            panel_header: authored.panel_header,
            text: authored.text,
            form_ink: authored.form_ink,
            dialog_label: authored.dialog_label,
            text_dim: authored.text_dim,
            form_dim: authored.form_dim,
            ..safe
        };
        assert_eq!(restored, authored);
        assert!(panel_surface_readable(safe.panel, &safe));
        set_custom(None);
    }
}

#[test]
fn panel_fill_is_the_thinnest_readable_one_at_or_above_the_request() {
    for t in [Tokens::dark(), Tokens::light()] {
        assert!(panel_surface_readable(t.panel, &t));
        assert!(!panel_surface_readable(t.text, &t));
        assert!(!panel_surface_readable(Color32::TRANSPARENT, &t));
        for requested in [0.0, 0.5, 1.0] {
            let fill = panel_surface_fill(t.panel, &t, requested).unwrap();
            assert!(panel_surface_readable(fill, &t));
            assert!(same_rgb(fill, t.panel));
            let floor = (requested * 255.0f32).ceil() as u8;
            assert!(fill.a() >= floor);
            if fill.a() > floor {
                let [r, g, b, _] = t.panel.to_srgba_unmultiplied();
                let thinner = Color32::from_rgba_unmultiplied(r, g, b, fill.a() - 1);
                assert!(!panel_surface_readable(thinner, &t), "not the lowest: {}", fill.a());
            }
        }
        for requested in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert_eq!(panel_surface_fill(t.panel, &t, requested), None, "{requested}");
        }
        assert_eq!(panel_surface_fill(t.text, &t, 0.5), None);
    }
}

#[test]
fn composite_bounds_enclose_the_blend() {
    let back = Color32::from_rgb(200, 120, 40);
    let opaque = Color32::from_rgb(10, 20, 30);
    assert_eq!(panel_composite_bounds(opaque, back), (opaque, opaque));
    for alpha in [0u8, 1, 64, 128, 250] {
        let source = Color32::from_rgba_unmultiplied(20, 220, 90, alpha);
        let (lo, hi) = panel_composite_bounds(source, back);
        let plain = composite(source, back);
        for i in 0..3 {
            assert!(lo[i] <= hi[i]);
            assert!(lo[i] <= plain[i].saturating_add(1) && plain[i] <= hi[i].saturating_add(1), "{alpha} {i}");
        }
    }
    // A half-transparent black over white: linear-light blending lands far above gamma blending.
    let (lo, hi) = panel_composite_bounds(Color32::from_black_alpha(128), Color32::WHITE);
    assert!(lo.r() <= 128 && hi.r() >= 180, "{lo:?} {hi:?}");
}

// ---------------------------------------------------------------------------------------------
// Borders

#[test]
fn borders_fall_back_per_role() {
    assert_eq!(Borders::LEGACY, Borders::default());
    let fallback = Stroke::new(3.0, marker(1));
    let theirs = |n| Stroke::new(f32::from(n), marker(n));
    let b = Borders {
        primary: Some(theirs(2)),
        secondary: Some(theirs(3)),
        tertiary: Some(theirs(4)),
        container: Some(theirs(5)),
        control: Some(theirs(6)),
        ..Borders::default()
    };
    for (role, n) in
        [(BorderRole::Primary, 2), (BorderRole::Secondary, 3), (BorderRole::Tertiary, 4), (BorderRole::Container, 5), (BorderRole::Control, 6)]
    {
        assert_eq!(b.stroke(role, fallback), theirs(n));
        assert_eq!(Borders::LEGACY.stroke(role, fallback), fallback);
    }
}

#[test]
fn theme_strokes_override_token_borders() {
    let plain = Tokens::dark();
    let c = marker(7);
    let one = Stroke::new(nodalia_theme::border_width::THIN, c);
    assert_eq!(plain.primary_border(c), one);
    assert_eq!(plain.tertiary_border(c), one);
    let mine = Stroke::new(2.5, marker(9));
    let themed = Tokens { borders: Borders { primary: Some(mine), tertiary: Some(mine), ..Borders::default() }, ..plain };
    assert_eq!(themed.primary_border(c), mine);
    assert_eq!(themed.tertiary_border(c), mine);
}

#[test]
fn control_outline_is_dropped_only_when_quiet_and_not_themed() {
    let t = Tokens::dark();
    assert_eq!(t.control_border_stroke(t.control_border), Stroke::NONE);
    assert_eq!(t.control_border_stroke(t.accent), Stroke::new(nodalia_theme::border_width::THIN, t.accent));
    let quiet_but_other = t.panel;
    assert_eq!(t.control_border_stroke(quiet_but_other), Stroke::new(nodalia_theme::border_width::THIN, quiet_but_other));
    let loud = Tokens { control_border: t.text, ..t };
    assert_eq!(loud.control_border_stroke(loud.control_border), Stroke::new(nodalia_theme::border_width::THIN, t.text));
    let mine = Stroke::new(2.0, marker(3));
    let themed = Tokens { borders: Borders { control: Some(mine), ..Borders::default() }, ..t };
    assert_eq!(themed.control_border_stroke(t.control_border), mine);
}

#[test]
fn input_fill_depends_on_the_bevel() {
    let t = Tokens { field: marker(1), control_fill: marker(5), ..Tokens::dark() };
    assert_eq!(t.input_fill(), t.control_fill);
    let bevelled = Tokens { borders: Borders { bevel: Some(bevel(1.0)), ..Borders::default() }, ..t };
    assert_eq!(bevelled.input_fill(), t.field);
}

#[test]
fn outset_radius_keeps_square_corners_square() {
    assert_eq!(Tokens::outset_radius(0.0, 2.0), 0.0);
    assert_eq!(Tokens::outset_radius(4.0, 2.0), 6.0);
    assert_eq!(Tokens::outset_radius(-1.0, 2.0), 0.0);
}

#[test]
fn shell_shadow_is_subtle_and_falls_downwards() {
    for t in [Tokens::dark(), Tokens::light()] {
        let s = t.shell_shadow();
        assert!(s.color.a() > 0 && s.color.a() < 200);
        assert!(s.offset[1] >= 0 && (s.blur > 0 || s.offset[1] > 0));
    }
}

fn bevel(width: f32) -> Bevel {
    Bevel { width, highlight: marker(10), light: marker(20), shadow: marker(30), dark_shadow: marker(40) }
}

fn segment_colours(shapes: &[egui::Shape]) -> Vec<Color32> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
            egui::Shape::Path(path) => match path.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(c),
                egui::epaint::ColorMode::UV(_) => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn bevel_paints_two_rings_and_refuses_bad_input() {
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(pos2(10.0, 10.0), vec2(60.0, 30.0));
    let all = [marker(10), marker(20), marker(30), marker(40)];
    let painted = |b: Bevel, r: egui::Rect, recessed: bool, enabled: bool| shapes(&ctx, |ui| b.paint(ui.painter(), r, 4.0, recessed, enabled));
    let raised = painted(bevel(1.0), rect, false, true);
    let colours = segment_colours(&raised);
    for c in all {
        assert!(colours.contains(&c), "{c:?} missing from {colours:?}");
    }
    let recessed = painted(bevel(1.0), rect, true, true);
    assert_ne!(segment_colours(&recessed), colours);
    let disabled = segment_colours(&painted(bevel(1.0), rect, false, false));
    assert!(!disabled.is_empty() && disabled != colours);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(painted(bevel(bad), rect, false, true).is_empty(), "{bad}");
    }
    let tiny = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(60.0, 4.0));
    assert!(painted(bevel(1.0), tiny, false, true).is_empty());
    let nan = egui::Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(20.0, 20.0));
    assert!(painted(bevel(1.0), nan, false, true).is_empty());
}

#[test]
fn input_and_button_bevels_paint_only_with_a_bevel_theme() {
    let ctx = egui::Context::default();
    let flat = Tokens::dark();
    let bevelled = Tokens { borders: Borders { bevel: Some(bevel(1.0)), ..Borders::default() }, ..flat };
    for (t, expected) in [(flat, false), (bevelled, true)] {
        let painted = shapes(&ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(vec2(80.0, 28.0), egui::Sense::click());
            t.input_bevel(ui, &response);
        });
        assert_eq!(!painted.is_empty(), expected, "input");
        let button = |selected: bool| {
            segment_colours(&shapes(&ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(vec2(80.0, 28.0), egui::Sense::click());
                t.button_bevel(ui, &response, selected);
            }))
        };
        assert_eq!(!button(false).is_empty(), expected, "button");
        if expected {
            assert_ne!(button(false), button(true), "selected is drawn recessed");
        }
    }
}

#[test]
fn secondary_lines_can_be_dotted_and_are_bounded() {
    let ctx = egui::Context::default();
    let solid = Tokens::dark();
    let mine = Stroke::new(nodalia_theme::border_width::THIN, marker(5));
    let dotted = Tokens { borders: Borders { secondary: Some(mine), secondary_dotted: true, ..Borders::default() }, ..solid };
    let line = |t: Tokens, a: egui::Pos2, b: egui::Pos2| shapes(&ctx, |ui| t.secondary_line(ui.painter(), [a, b], marker(9)));
    let (a, b) = (pos2(0.0, 5.0), pos2(100.0, 5.0));
    let one = line(solid, a, b);
    assert_eq!(one.len(), 1);
    assert_eq!(segment_colours(&one), [marker(9)]);
    let dots = line(dotted, a, b);
    assert!(dots.len() > 5, "{}", dots.len());
    assert!(line(dotted, a, pos2(1.0e9, 5.0)).len() <= 10_000);
    assert!(line(dotted, a, pos2(f32::INFINITY, 5.0)).is_empty());
    assert!(line(dotted, a, pos2(f32::NAN, 5.0)).is_empty());
    let zero = Tokens { borders: Borders { secondary: Some(Stroke::new(0.0, marker(5))), ..dotted.borders }, ..solid };
    assert!(line(zero, a, b).is_empty());
    let both = shapes(&ctx, |ui| {
        solid.secondary_hline(ui.painter(), 0.0..=50.0, 3.0, marker(9));
        solid.secondary_vline(ui.painter(), 3.0, 0.0..=50.0, marker(11));
    });
    assert_eq!(segment_colours(&both), [marker(9), marker(11)]);
}

#[test]
fn container_rect_paints_its_fill_and_border() {
    let ctx = egui::Context::default();
    let t = Tokens::dark();
    let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 30.0));
    let painted = shapes(&ctx, |ui| t.container_rect(ui.painter(), rect, 4.0, marker(50), marker(60)));
    let found = painted.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == marker(50) && r.stroke.color == marker(60)));
    assert!(found, "{painted:?}");
}

// ---------------------------------------------------------------------------------------------
// Tabs

static TABS: &[TabStyle] = &[
    TabStyle { name: "ONE", ramp: AccentRamp::Main, icon_accent: None },
    TabStyle { name: "TWO", ramp: AccentRamp::Mesh, icon_accent: Some("mesh") },
    TabStyle { name: "THREE", ramp: AccentRamp::Sheet, icon_accent: None },
];

#[test]
fn tab_table_lookup_is_exact_and_defaults_to_main() {
    let table = TabTable::new(TABS);
    assert_eq!(table.names().len(), 3);
    assert_eq!(table.names().collect::<Vec<_>>(), ["ONE", "TWO", "THREE"]);
    assert_eq!(table.get("TWO"), Some(&TABS[1]));
    assert_eq!(table.get("two"), None);
    assert!(table.contains("THREE") && !table.contains("THREE ") && !table.contains(""));
    assert_eq!(table.icon_accent("TWO"), Some("mesh"));
    assert_eq!(table.icon_accent("ONE"), None);
    assert_eq!(table.icon_accent("nope"), None);
    let t = Tokens::dark();
    assert_eq!(table.accent(&t, "TWO"), TabAccent::for_ramp(&t, AccentRamp::Mesh));
    assert_eq!(table.accent(&t, "nope"), TabAccent::for_ramp(&t, AccentRamp::Main));
}

#[test]
fn the_tab_table_is_installed_once_for_the_whole_process() {
    // The only test that installs a table.
    assert_eq!(installed_tabs().names().len(), 0);
    let table = TabTable::new(TABS);
    assert!(install_tabs(table));
    assert!(install_tabs(table));
    assert!(!install_tabs(TabTable::new(&[])));
    assert_eq!(installed_tabs(), table);
    let seen = std::thread::spawn(installed_tabs).join().unwrap();
    assert_eq!(seen, table);
}

type Slot = fn(&Tokens) -> [Color32; 3];

fn ramp_slots() -> [(AccentRamp, Slot); 7] {
    [
        (AccentRamp::Main, |t| [t.accent, t.selected_ink, t.accent_soft]),
        (AccentRamp::Sketch, |t| [t.sketch_accent, t.sketch_ink, t.sketch_soft]),
        (AccentRamp::Surface, |t| [t.surface_fill, t.surface_ink, t.surface_soft]),
        (AccentRamp::Mesh, |t| [t.mesh_fill, t.mesh_ink, t.mesh_soft]),
        (AccentRamp::Form, |t| [t.form_fill, t.form_tab_ink, t.form_soft]),
        (AccentRamp::Sheet, |t| [t.sheet_fill, t.sheet_ink, t.sheet_soft]),
        (AccentRamp::Render, |t| [t.render_fill, t.render_ink, t.render_soft]),
    ]
}

#[test]
fn tab_accents_come_from_their_slots_and_are_readable() {
    assert_eq!(AccentRamp::default(), AccentRamp::Main);
    assert_eq!(AccentRamp::ALL, ramp_slots().map(|(ramp, _)| ramp));
    for (name, dark, t) in builtins() {
        let card = if dark { t.panel } else { Color32::WHITE };
        for (ramp, slots) in ramp_slots() {
            let [fill, ink, soft] = slots(&t);
            let a = TabAccent::for_ramp(&t, ramp);
            assert_eq!((a.color, a.soft), (fill, soft), "{name} {ramp:?}");
            assert_eq!(a.ink, ink, "{name} {ramp:?}: built-in ink slots are readable as they are");
            assert_ne!(a.soft, a.color);
            assert_ne!(a.soft, t.panel);
            for ground in [a.soft, t.panel, card] {
                assert!(ratio(a.ink, ground) >= 4.5, "{name} {ramp:?}");
            }
            assert!(ratio(a.on_fill(&t), a.color) >= 4.5, "{name} {ramp:?}");
        }
    }
}

#[test]
fn a_poor_tab_ink_falls_back_in_order() {
    let white = Color32::WHITE;
    let black = Color32::BLACK;
    let base = Tokens { mesh_soft: white, mesh_ink: white, mesh_fill: Color32::from_rgb(0, 0, 120), text: black, ..Tokens::dark() };
    assert_eq!(TabAccent::for_ramp(&base, AccentRamp::Mesh).ink, base.mesh_fill);
    let pale = Tokens { mesh_fill: white, ..base };
    assert_eq!(TabAccent::for_ramp(&pale, AccentRamp::Mesh).ink, pale.text);
    let none = Tokens { text: white, ..pale };
    assert_eq!(TabAccent::for_ramp(&none, AccentRamp::Mesh).ink, black);
    let on_black = Tokens { mesh_soft: black, mesh_ink: black, mesh_fill: black, text: black, ..base };
    assert_eq!(TabAccent::for_ramp(&on_black, AccentRamp::Mesh).ink, white);
}

#[test]
fn on_fill_prefers_on_accent_then_the_dark_ink_then_black_or_white() {
    let accent = TabAccent { color: Color32::from_rgb(0, 0, 120), ink: marker(1), soft: marker(2) };
    let t = Tokens { on_accent: Color32::WHITE, tab_on_fill_dark: Color32::BLACK, ..Tokens::dark() };
    assert_eq!(accent.on_fill(&t), t.on_accent);
    let pale = TabAccent { color: Color32::from_rgb(250, 250, 200), ..accent };
    let t = Tokens { tab_on_fill_dark: Color32::from_rgb(10, 20, 30), ..t };
    assert_eq!(pale.on_fill(&t), t.tab_on_fill_dark);
    let t = Tokens { on_accent: Color32::WHITE, tab_on_fill_dark: Color32::WHITE, ..t };
    assert_eq!(pale.on_fill(&t), Color32::BLACK);
}

#[test]
fn the_current_accent_is_per_context_and_does_not_restyle() {
    fresh();
    let first = egui::Context::default();
    let second = egui::Context::default();
    let main = TabAccent::for_ramp(&Tokens::get(), AccentRamp::Main);
    assert_eq!(TabAccent::current(&first), main);
    assert_eq!(TabAccent::current_icon_accent(&first), None);
    let before = first.style_of(egui::Theme::Dark).visuals.clone();
    let mesh = TabAccent::for_ramp(&Tokens::get(), AccentRamp::Mesh);
    mesh.set_current(Some("mesh"), None, false, &first);
    assert_eq!(TabAccent::current(&first), mesh);
    assert_eq!(TabAccent::current_icon_accent(&first), Some("mesh"));
    assert_eq!(TabAccent::current(&second), main);
    assert_eq!(first.style_of(egui::Theme::Dark).visuals, before);
    main.set_current(None, None, false, &first);
    assert_eq!(TabAccent::current_icon_accent(&first), None);
}

/// The stroke colours of the rings `number_focus` paints on a focused widget.
fn focus_ring(ramp: AccentRamp, focus: Option<AccentRamp>, tool: bool, take_focus: bool) -> Vec<Color32> {
    let ctx = egui::Context::default();
    TabAccent::for_ramp(&Tokens::get(), ramp).set_current(None, focus, tool, &ctx);
    let mut found = Vec::new();
    for _ in 0..3 {
        let painted = shapes(&ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(vec2(60.0, 24.0), egui::Sense::click());
            if take_focus {
                response.request_focus();
            }
            TabAccent::number_focus(ui, &response);
        });
        found = painted
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.color),
                _ => None,
            })
            .collect();
    }
    found
}

#[test]
fn number_focus_rings_only_a_focused_tool_field_with_another_accent() {
    fresh();
    let t = Tokens::get();
    let mesh = TabAccent::for_ramp(&t, AccentRamp::Mesh).color;
    let sketch = TabAccent::for_ramp(&t, AccentRamp::Sketch).color;
    assert_eq!(focus_ring(AccentRamp::Mesh, None, true, true), [mesh]);
    assert_eq!(focus_ring(AccentRamp::Main, Some(AccentRamp::Sketch), true, true), [sketch]);
    assert!(focus_ring(AccentRamp::Mesh, None, false, true).is_empty(), "no tool");
    assert!(focus_ring(AccentRamp::Mesh, None, true, false).is_empty(), "no focus");
    assert!(focus_ring(AccentRamp::Main, None, true, true).is_empty(), "the main accent is egui's own");
    assert!(focus_ring(AccentRamp::Mesh, Some(AccentRamp::Main), true, true).is_empty());
}

// ---------------------------------------------------------------------------------------------
// egui style

#[test]
fn apply_installs_the_tokens_in_egui() {
    fresh();
    for dark in [true, false] {
        for mode in [ColorVision::Off, ColorVision::Tritan] {
            set_dark(dark);
            set_vision(mode);
            // With a themed control line the widget fills are exactly the tokens'.
            let line = Stroke::new(2.0, marker(44));
            let base = Tokens::themed(dark, mode);
            let tokens = Tokens { borders: Borders { control: Some(line), ..Borders::default() }, ..base };
            let custom = scoped_tokens(tokens);
            let t = Tokens::themed(dark, mode);
            let ctx = egui::Context::default();
            apply(&ctx);
            let style = ctx.global_style();
            let v = &style.visuals;
            assert_eq!(v.dark_mode, dark);
            assert_eq!((v.panel_fill, v.window_fill), (t.panel, t.panel));
            assert_eq!((v.extreme_bg_color, v.faint_bg_color), (t.field, t.panel_header));
            assert_eq!(v.override_text_color, Some(t.text));
            assert_eq!(v.window_stroke, t.primary_border(t.border));
            assert_eq!(v.widgets.noninteractive.bg_stroke, t.tertiary_border(t.border));
            assert_eq!(v.widgets.noninteractive.fg_stroke.color, t.text);
            assert_eq!(v.widgets.inactive.weak_bg_fill, t.panel_header);
            assert_eq!(v.widgets.open.weak_bg_fill, t.panel_header);
            assert_eq!(v.widgets.active.weak_bg_fill, t.accent_soft);
            assert_eq!(v.widgets.hovered.weak_bg_fill, t.hover);
            assert_eq!(v.selection.bg_fill, t.accent_soft);
            assert_eq!(v.selection.stroke.color, t.accent);
            assert_eq!(v.window_corner_radius, egui::CornerRadius::same(t.radius_md));
            assert_eq!(v.menu_corner_radius, egui::CornerRadius::same(t.radius_md));
            assert!(v.widgets.inactive.corner_radius.nw <= t.radius_sm);
            apply(&ctx);
            assert_eq!(ctx.global_style().visuals, style.visuals);
            assert_eq!(ctx.global_style().spacing, style.spacing);
            drop(custom);
        }
    }
}

#[test]
fn apply_without_a_control_line_draws_flat_controls() {
    fresh();
    let ctx = egui::Context::default();
    apply(&ctx);
    let t = Tokens::get();
    let w = ctx.global_style().visuals.widgets.clone();
    for (state, fill) in [(w.inactive, t.panel_header), (w.hovered, t.hover), (w.open, t.panel_header)] {
        assert_eq!(state.bg_stroke, Stroke::NONE);
        // Without a line the fill itself is lifted toward the ink.
        assert_ne!(state.weak_bg_fill, fill);
        assert!(ratio(state.weak_bg_fill, t.text) < ratio(fill, t.text));
    }
}

#[test]
fn apply_keeps_the_kinetic_scrolling_preference() {
    fresh();
    let ctx = egui::Context::default();
    let mine = egui::style::KineticScrollStyle { decay_time: 0.123, ..Default::default() };
    ctx.all_styles_mut(|s| s.spacing.scroll.kinetic = mine);
    apply(&ctx);
    assert_eq!(ctx.global_style().spacing.scroll.kinetic, mine);
}

#[test]
fn apply_follows_the_custom_palette_and_square_corners() {
    fresh();
    let square = Tokens { radius_sm: 0, radius_md: 0, panel: marker(33), ..Tokens::dark() };
    let _custom = scoped_tokens(square);
    let ctx = egui::Context::default();
    apply(&ctx);
    let style = ctx.global_style();
    let v = &style.visuals;
    assert_eq!(v.panel_fill, marker(33));
    for r in [
        v.window_corner_radius,
        v.menu_corner_radius,
        v.widgets.noninteractive.corner_radius,
        v.widgets.inactive.corner_radius,
        v.widgets.hovered.corner_radius,
        v.widgets.active.corner_radius,
        v.widgets.open.corner_radius,
    ] {
        assert_eq!(r, egui::CornerRadius::ZERO);
    }
}

#[test]
fn themed_control_strokes_reach_egui_widgets() {
    fresh();
    let mine = Stroke::new(2.0, marker(44));
    let themed = Tokens { borders: Borders { control: Some(mine), ..Borders::default() }, ..Tokens::dark() };
    let _custom = scoped_tokens(themed);
    let ctx = egui::Context::default();
    apply(&ctx);
    let style = ctx.global_style();
    let w = &style.visuals.widgets;
    for stroke in [w.inactive.bg_stroke, w.hovered.bg_stroke, w.active.bg_stroke, w.open.bg_stroke] {
        assert_eq!(stroke, mine);
    }
}
