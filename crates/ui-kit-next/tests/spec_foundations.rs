// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the foundations of `torno-ui-kit` (fonts, text, sizes, keyboard
//! bookkeeping, small painters, settings search and icons) through its public API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_foundations.rs: the same tests against the new crate,
// under the name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;

use std::sync::Once;

use egui::{Color32, Context, FontFamily, FontId, Key, Modifiers, Pos2, Rect, Shape, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit::icons::{self, IconData, IconExtension, IconSet, Look};
use torno_ui_kit::settings_search as search;
use torno_ui_kit::type_face::{self, CjkFontLoader, CjkFontStatus, RichTextExt as _};
use torno_ui_kit::{recent_colors, text};

// ---------------------------------------------------------------------------------------------
// Harness

static CATALOGS: [torno_ui_text::Catalog; 4] = [
    torno_ui_text::Catalog::new("en", "English", r#"{"spec.save": "Save", "spec.antialias": "Anti-aliasing"}"#),
    torno_ui_text::Catalog::new("de", "Deutsch", r#"{"spec.save": "Speichern", "spec.antialias": "Kantenglättung"}"#),
    torno_ui_text::Catalog::new("ja", "日本語", r#"{"spec.save": "保存", "spec.antialias": "アンチエイリアス"}"#),
    torno_ui_text::Catalog::new("zh", "中文", r#"{"spec.save": "保存", "spec.antialias": "抗锯齿"}"#),
];
static LANGUAGES: [&torno_ui_text::Catalog; 4] = [&CATALOGS[0], &CATALOGS[1], &CATALOGS[2], &CATALOGS[3]];

fn languages() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        torno_ui_text::install(&LANGUAGES);
    });
}

fn input() -> egui::RawInput {
    egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 500.0))), focused: true, ..Default::default() }
}

/// A context with the kit's weight families, after its first frame.
fn context() -> Context {
    languages();
    let ctx = Context::default();
    frame(&ctx, |_| {});
    type_face::install_weight_families(&ctx);
    frame(&ctx, |_| {});
    ctx
}

fn run(ctx: &Context, raw: egui::RawInput, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let mut out = ctx.run_ui(raw, draw);
    out.textures_delta.clear();
    out
}

fn frame(ctx: &Context, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    run(ctx, input(), draw)
}

fn with_events(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput { events, ..input() }
}

fn key(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn click(pos: Pos2) -> Vec<egui::Event> {
    vec![egui::Event::PointerMoved(pos), button(pos, true), button(pos, false)]
}

fn shapes(out: &egui::FullOutput) -> Vec<Shape> {
    fn flatten(shape: &Shape, into: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| flatten(s, into)),
            Shape::Noop => {}
            other => into.push(other.clone()),
        }
    }
    let mut all = Vec::new();
    out.shapes.iter().for_each(|c| flatten(&c.shape, &mut all));
    all
}

fn width_of(ui: &egui::Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x
}

// ---------------------------------------------------------------------------------------------
// type_face

#[test]
fn weight_families_are_nodalia_designs_and_fall_back_to_the_proportional_faces() {
    let names = [type_face::MEDIUM_FAMILY, type_face::SEMIBOLD_FAMILY, type_face::BOLD_FAMILY];
    assert_eq!(names, [nodalia_theme::engineering::MEDIUM, nodalia_theme::engineering::SEMIBOLD, nodalia_theme::engineering::BOLD]);
    let families = type_face::sans_families();
    assert_eq!(families[0], FontFamily::Proportional);
    for (family, name) in families.iter().skip(1).zip(names) {
        assert_eq!(*family, FontFamily::Name(name.into()));
    }

    let mut defs = egui::FontDefinitions::default();
    let own = vec!["Hack".to_owned()];
    defs.families.insert(families[2].clone(), own.clone());
    let filled = type_face::with_weight_families(defs.clone());
    assert_eq!(filled.families[&families[1]], defs.families[&FontFamily::Proportional]);
    assert_eq!(filled.families[&families[2]], own);
    assert_eq!(filled.families[&families[3]], defs.families[&FontFamily::Proportional]);

    assert_eq!(type_face::medium(11.0), FontId::new(11.0, families[1].clone()));
    assert_eq!(type_face::semibold(12.0), FontId::new(12.0, families[2].clone()));
    assert_eq!(type_face::bold(13.0), FontId::new(13.0, families[3].clone()));

    // Laying out in a weight family works once installed.
    let ctx = context();
    frame(&ctx, |ui| {
        ui.label(egui::RichText::new("a").medium());
        ui.label(egui::RichText::new("b").semibold());
        ui.label(egui::RichText::new("c").bold_face());
    });
}

#[test]
fn the_font_data_keys_hosts_insert_under() {
    assert_eq!(
        [
            type_face::UI_FONT,
            type_face::CJK_FALLBACK,
            type_face::CHINESE_FALLBACK,
            type_face::HANGUL_FALLBACK,
            type_face::THAI_FALLBACK,
            type_face::HEBREW_FALLBACK,
            type_face::ARABIC_FALLBACK,
            type_face::SYMBOL_FALLBACK,
        ],
        ["ui_font", "cjk_fallback", "chinese_fallback", "hangul_fallback", "thai_fallback", "hebrew_fallback", "arabic_fallback", "Hack"]
    );
}

#[test]
fn the_languages_own_script_is_tried_first_and_the_rest_keep_their_order() {
    let base = ["cjk_fallback", "chinese_fallback", "hangul_fallback", "thai_fallback", "hebrew_fallback", "arabic_fallback"];
    for (language, first) in [
        ("en", "cjk_fallback"),
        ("de", "cjk_fallback"),
        ("ja", "cjk_fallback"),
        ("zh", "chinese_fallback"),
        ("zh-TW", "chinese_fallback"),
        ("ko", "hangul_fallback"),
        ("ar", "arabic_fallback"),
    ] {
        let order = type_face::fallback_order(language);
        let mut expected = vec![first];
        expected.extend(base.iter().copied().filter(|n| *n != first));
        assert_eq!(order.to_vec(), expected, "{language}");
    }
}

#[test]
fn which_languages_and_text_need_the_cjk_face() {
    for language in ["ja", "zh", "zh-TW", "ko"] {
        assert!(type_face::needs_cjk_font(language), "{language}");
        assert!(type_face::CJK_LANGUAGES.contains(&language));
    }
    for language in ["en", "de", "ar", "th", "", "zh-HK-x"] {
        assert!(!type_face::needs_cjk_font(language), "{language}");
    }
    for text in ["あ", "ア", "中", "々", "。", "ａ", "part 部品.step"] {
        assert!(type_face::has_cjk(text), "{text}");
    }
    for text in ["", "abc", "äöü", "한글", "ไทย", "▲→"] {
        assert!(!type_face::has_cjk(text), "{text}");
    }
}

#[test]
fn painted_cjk_sees_what_is_painted_in_the_current_pass() {
    let ctx = context();
    let mut seen = Vec::new();
    for (text, in_area) in [("plain", false), ("名前", false), ("plain", false), ("名前", true), ("plain", false)] {
        // Twice: a new area takes a frame to be known.
        for _ in 0..2 {
            frame(&ctx, |ui| {
                if in_area {
                    egui::Area::new(egui::Id::unique("elsewhere")).show(ui.ctx(), |ui| {
                        ui.label(text);
                    });
                } else {
                    ui.label(text);
                }
                seen.push(type_face::painted_cjk(ui.ctx()));
            });
        }
    }
    let last_of_each: Vec<bool> = seen.chunks(2).map(|c| c[1]).collect();
    assert_eq!(last_of_each, [false, true, false, true, false]);
}

#[test]
fn a_failed_cjk_download_falls_back_to_english_without_losing_the_choice() {
    languages();
    let mut loader = CjkFontLoader::default();
    let mut language = "en".to_owned();
    assert_eq!(loader.status(), CjkFontStatus::Unloaded);
    assert!(loader.watching_text());
    assert!(!loader.tick(&mut language, false), "English needs no face");

    language = "ja".into();
    assert!(loader.tick(&mut language, false), "start fetching");
    assert_eq!(loader.status(), CjkFontStatus::Loading);
    assert!(!loader.watching_text());
    assert!(!loader.tick(&mut language, false), "only once");

    loader.finished(false, &mut language);
    assert_eq!(loader.status(), CjkFontStatus::Failed);
    assert_eq!(language, "en");
    assert_eq!(loader.persisted_language(&language), "ja");

    // Picking another language that needs the face tries again.
    language = "zh".into();
    assert!(loader.tick(&mut language, false));
    loader.finished(true, &mut language);
    assert_eq!(loader.status(), CjkFontStatus::Installed);
    assert_eq!(language, "zh");
    assert_eq!(loader.persisted_language(&language), "zh");
}

#[test]
fn a_present_cjk_face_is_never_fetched_and_document_text_asks_once() {
    languages();
    let mut loader = CjkFontLoader::default();
    let mut language = "ja".to_owned();
    assert!(!loader.tick(&mut language, true));
    assert_eq!(loader.status(), CjkFontStatus::Installed);

    let mut loader = CjkFontLoader::default();
    assert!(loader.text_needs_font());
    assert!(!loader.text_needs_font());
    assert!(!loader.watching_text());
}

// ---------------------------------------------------------------------------------------------
// text and metrics

#[test]
fn middle_ellipsis_keeps_both_ends_within_the_width() {
    let ctx = context();
    frame(&ctx, |ui| {
        let font = FontId::proportional(14.0);
        for name in ["a-rather-long-file-name.step", "éééééééééééééééééééé", "中中中中中中中中中中中中中中", "🙂🙂🙂🙂🙂🙂🙂🙂🙂🙂"]
        {
            let full = width_of(ui, name, font.clone());
            assert_eq!(text::ellipsize_middle(ui, name, font.clone(), full), name);
            let room = full / 2.0;
            let short = text::ellipsize_middle(ui, name, font.clone(), room);
            let (start, end) = short.split_once('…').expect("an ellipsis");
            assert!(name.starts_with(start) && name.ends_with(end), "{short}");
            assert_eq!(start.chars().count(), end.chars().count());
            assert!(width_of(ui, &short, font.clone()) <= room + 0.5);
        }
        for room in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(text::ellipsize_middle(ui, "abc", font.clone(), room), "", "{room}");
        }
    });
}

#[test]
fn painted_text_is_one_line_clipped_to_its_rect() {
    let ctx = context();
    let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(60.0, 20.0));
    for spaced in [false, true] {
        let out =
            frame(&ctx, |ui| text::paint_text(ui, rect, "a very long\nsecond line of words", FontId::proportional(14.0), Color32::WHITE, spaced));
        let mine: Vec<_> =
            out.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((c.clip_rect, t.clone())) } else { None }).collect();
        assert_eq!(mine.len(), 1);
        let (clip, shape) = &mine[0];
        assert!(rect.expand(0.5).contains_rect(*clip), "{clip:?}");
        assert!(shape.galley.size().x <= rect.width() + 1.0);
        assert!((shape.pos.x - rect.left()).abs() <= 1.0);
    }
}

#[test]
fn sizes_come_from_the_tokens_and_hostile_numbers_become_zero() {
    let t = Tokens::get();
    assert_eq!(torno_ui_kit::row_height(), t.control_height);
    assert_eq!(torno_ui_kit::header_height(), t.form_header_height);
    assert_eq!(torno_ui_kit::table_row_height(), t.control_height + t.space_8);
    assert_eq!(torno_ui_kit::dimension(12.5), 12.5);
    for bad in [-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(torno_ui_kit::dimension(bad), 0.0, "{bad}");
    }
}

#[test]
fn content_widths_are_measured_from_the_words() {
    use torno_ui_kit::ContentWidth;
    let ctx = context();
    frame(&ctx, |ui| {
        let t = Tokens::get();
        let label = ContentWidth::label(ui, "Depth");
        assert_eq!(label, width_of(ui, "Depth", FontId::proportional(t.font_label)).ceil());
        assert!(ContentWidth::label(ui, "    Depth") > label, "the indent counts");
        let button = ContentWidth::button(ui, "Depth");
        assert!((button - (label + 2.0 * ui.spacing().button_padding.x)).abs() <= 1.0, "{button}");
        let options = ["a", "the longest of them", "mm"];
        assert!(ContentWidth::dropdown(ui, &options) > ContentWidth::button(ui, options[1]));
        assert!(ContentWidth::dropdown(ui, &[]) >= 2.0 * ui.spacing().button_padding.x);
        assert!(ContentWidth::name(ui, "Depth") >= 1.0);
    });
}

// ---------------------------------------------------------------------------------------------
// catalog

#[test]
fn a_catalog_shares_its_room_between_the_list_and_the_details() {
    use torno_ui_kit::{CatalogLayout, catalog_footer_with_tip, catalog_scope};
    let ctx = context();
    let mut draw = |ui: &mut egui::Ui| {
        catalog_scope(ui, |ui| {
            let layout = CatalogLayout::new(ui, "spec", 3);
            layout.body(ui, |ui| {
                for i in 0..40 {
                    ui.label(format!("item {i}"));
                }
            });
            layout.footer(ui, |ui| {
                ui.label("details");
                catalog_footer_with_tip(ui, "A note about the chosen item", "More");
            });
        });
    };
    torno_ui_registry::clear_handles();
    let mut rects = Vec::new();
    for _ in 0..3 {
        frame(&ctx, &mut draw);
        rects = ["spec:body", "spec:footer", "spec:content", "catalog:footer"]
            .map(|name| torno_ui_registry::rect_of(name).unwrap_or_else(|| panic!("{name}")))
            .to_vec();
    }
    let [body, footer, content, note] = rects[..] else { panic!("four rects") };
    let t = Tokens::get();
    assert!(body.height() >= 3.0 * (t.control_height + t.space_10) - 0.5, "{body:?}");
    assert!(footer.top() >= body.bottom() - 0.5);
    assert!(content.expand(0.5).contains_rect(body));
    assert!(content.height() <= 500.0);
    assert!(note.height() >= t.control_height - 0.5);
}

// ---------------------------------------------------------------------------------------------
// picture, keyboard and value focus

#[test]
fn an_icon_is_a_name_a_texture_or_a_painting() {
    use std::cell::Cell;
    use torno_ui_kit::Icon;
    let name = String::from("box");
    assert!(matches!(Icon::from(&name), Icon::Kit("box")));
    assert!(Icon::from("").is_blank());
    assert!(!Icon::from("box").is_blank());
    let got = Cell::new(None);
    let draw = |_: &egui::Painter, r: Rect, opacity: f32| got.set(Some((r, opacity)));
    let icon = Icon::Paint(&draw);
    assert!(!icon.is_blank());
    let ctx = context();
    let rect = Rect::from_min_size(pos2(1.0, 2.0), vec2(16.0, 16.0));
    frame(&ctx, |ui| icon.paint(ui.painter(), rect, 0.5));
    assert_eq!(got.take(), Some((rect, 0.5)));
    frame(&ctx, |ui| icon.paint_plain(ui.painter(), rect, 0.25));
    assert_eq!(got.take(), Some((rect, 0.25)));
}

#[test]
fn enter_and_tab_move_between_cells() {
    use torno_ui_kit::{CellKey, cell_key};
    let ctx = context();
    let read = |events: Vec<egui::Event>, focused: bool| {
        let mut got = None;
        // Release what was pressed, or egui takes the next press for a repeat.
        let released: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, modifiers, .. } => {
                    Some(egui::Event::Key { key: *key, physical_key: None, pressed: false, repeat: false, modifiers: *modifiers })
                }
                _ => None,
            })
            .collect();
        run(&ctx, with_events(events), |ui| got = cell_key(ui, focused));
        run(&ctx, with_events(released), |_| {});
        got
    };
    let shift = Modifiers::SHIFT;
    let none = Modifiers::NONE;
    assert_eq!(read(vec![key(Key::Enter, none)], true), Some(CellKey::Down));
    assert_eq!(read(vec![key(Key::Enter, shift)], true), Some(CellKey::Up));
    assert_eq!(read(vec![key(Key::Tab, none)], true), Some(CellKey::Next));
    assert_eq!(read(vec![key(Key::Tab, shift)], true), Some(CellKey::Previous));
    assert_eq!(read(vec![key(Key::Enter, none)], false), None);
    assert_eq!(read(vec![key(Key::Enter, Modifiers::ALT)], true), None);
    assert_eq!(read(vec![key(Key::ArrowDown, none)], true), None);
    // A key held down moves once.
    run(&ctx, with_events(vec![key(Key::Enter, none)]), |_| {});
    assert_eq!(read(vec![key(Key::Enter, none)], true), None);
}

#[test]
fn the_cell_asked_for_takes_the_keyboard_once() {
    use torno_ui_kit::{keep_tab_in_cell, land_in_cell, landing, landing_in_row};
    let ctx = context();
    let table = egui::Id::unique("table");
    land_in_cell(&ctx, table, "r2", "width");
    assert!(landing_in_row(&ctx, table, "r2"));
    assert!(!landing_in_row(&ctx, table, "r1"));
    assert!(!landing_in_row(&ctx, egui::Id::unique("other"), "r2"));
    let mut a = String::from("10");
    let mut b = String::from("20");
    let mut landed = Vec::new();
    let mut focused = false;
    for _ in 0..2 {
        frame(&ctx, |ui| {
            for (row, value) in [("r1", &mut a), ("r2", &mut b)] {
                let r = ui.text_edit_singleline(value);
                if landing(ui, table, row, "width", &r, value) {
                    landed.push(row);
                }
                if row == "r2" {
                    focused = r.has_focus();
                    keep_tab_in_cell(ui, &r);
                }
            }
        });
    }
    assert_eq!(landed, ["r2"]);
    assert!(focused);
    assert!(!landing_in_row(&ctx, table, "r2"));
    // Typing replaces the selected value.
    run(&ctx, with_events(vec![egui::Event::Text("7".into())]), |ui| {
        ui.text_edit_singleline(&mut a);
        let r = ui.text_edit_singleline(&mut b);
        keep_tab_in_cell(ui, &r);
    });
    assert_eq!(b, "7");
    // Tab stays with the box.
    run(&ctx, with_events(vec![key(Key::Tab, Modifiers::NONE)]), |ui| {
        ui.text_edit_singleline(&mut a);
        let r = ui.text_edit_singleline(&mut b);
        focused = r.has_focus();
        keep_tab_in_cell(ui, &r);
    });
    assert!(focused);
}

#[test]
fn selecting_all_text_of_a_box_makes_typing_replace_it() {
    let ctx = context();
    let id = egui::Id::unique("named");
    let mut value = String::from("old name");
    let draw = |ui: &mut egui::Ui, value: &mut String| {
        ui.add(egui::TextEdit::singleline(value).id(id)).request_focus();
    };
    frame(&ctx, |ui| draw(ui, &mut value));
    torno_ui_kit::select_all_text(&ctx, id, &value);
    run(&ctx, with_events(vec![egui::Event::Text("n".into())]), |ui| draw(ui, &mut value));
    assert_eq!(value, "n");
}

#[test]
fn value_fields_reports_what_was_drawn_inside_it() {
    let ctx = context();
    frame(&ctx, |ui| {
        let (answer, fields) = torno_ui_kit::value_fields(ui.ctx(), || true);
        assert!(answer && fields.is_empty());
        assert_eq!(torno_ui_kit::last_value_field(ui.ctx()), None);
        assert!(!torno_ui_kit::editor_has_focus(ui.ctx()));
        assert_eq!(torno_ui_kit::canvas_value_focus(ui.ctx()), None);
    });
}

// ---------------------------------------------------------------------------------------------
// drag, dash, compare, recent colours

#[test]
fn the_drop_index_counts_the_centres_passed() {
    use torno_ui_kit::drop_index;
    let centres = [10.0, 30.0, 50.0];
    for (x, index) in [(0.0, 0), (20.0, 1), (40.0, 2), (60.0, 3), (f32::NAN, 3)] {
        assert_eq!(drop_index(x, centres), index, "{x}");
    }
    assert_eq!(drop_index(5.0, std::iter::empty()), 0);
    let ctx = context();
    frame(&ctx, |ui| {
        let r = torno_ui_kit::insertion_marker(ui.painter(), 50.0, 10.0, 30.0);
        assert_eq!((r.width(), r.top(), r.bottom(), r.center().x), (2.0, 10.0, 30.0, 50.0));
    });
    let payload = torno_ui_kit::ReorderPayload { id: 3u8, from_menu: true };
    assert!(payload.from_menu && payload.id == 3);
}

#[test]
fn dashes_match_eguis_near_the_view_and_stay_bounded_far_from_it() {
    use torno_ui_kit::dashed_line;
    let clip = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
    let stroke = egui::Stroke::new(1.0, Color32::WHITE);
    let points = [pos2(5.0, 5.0), pos2(200.0, 40.0), pos2(390.0, 290.0)];
    assert_eq!(dashed_line(&points, clip, stroke, 6.0, 3.0), Shape::dashed_line(&points, stroke, 6.0, 3.0));

    let huge = [pos2(-4.0e6, 100.0), pos2(4.0e6, 100.0)];
    let near = dashed_line(&huge, clip, stroke, 6.0, 3.0);
    assert!(!near.is_empty() && near.len() < 200, "{}", near.len());

    for (dash, gap) in [(0.0, 0.0), (-4.0, 1.0)] {
        assert!(dashed_line(&huge, clip, stroke, dash, gap).is_empty(), "{dash} {gap}");
    }
    let broken = [pos2(f32::NAN, 0.0), pos2(10.0, 10.0), pos2(f32::INFINITY, 10.0)];
    assert!(dashed_line(&broken, clip, stroke, 6.0, 3.0).is_empty());
}

#[test]
fn the_comparison_slider_is_dragged_and_kept_off_the_edges() {
    use torno_ui_kit::{comparison_badge, comparison_divider, comparison_divider_chrome, comparison_position};
    assert_eq!(comparison_position(0.3), 0.3);
    assert_eq!(comparison_position(-2.0), 0.05);
    assert_eq!(comparison_position(2.0), 0.95);
    assert_eq!(comparison_position(f32::NAN), 0.5);
    assert_eq!(comparison_position(f32::INFINITY), 0.5);

    let ctx = context();
    let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0));
    let mut position = 0.5;
    let mut changed = false;
    let mut draw = |ui: &mut egui::Ui, position: &mut f32| {
        changed |= comparison_divider(ui, canvas, position, "Compare").changed();
        comparison_divider_chrome(ui, canvas, *position);
        comparison_badge(ui, canvas, "Before", false);
        comparison_badge(ui, canvas, "After", true);
    };
    torno_ui_registry::clear_handles();
    frame(&ctx, |ui| draw(ui, &mut position));
    for name in ["render:compare:divider", "render:compare:handle", "render:compare:left-label", "render:compare:right-label"] {
        assert!(torno_ui_registry::rect_of(name).is_some() || torno_ui_registry::handle_at(name).is_some(), "{name}");
    }
    let start = pos2(200.0, 150.0);
    run(&ctx, with_events(vec![egui::Event::PointerMoved(start)]), |ui| draw(ui, &mut position));
    run(&ctx, with_events(vec![button(start, true)]), |ui| draw(ui, &mut position));
    run(&ctx, with_events(vec![egui::Event::PointerMoved(pos2(300.0, 150.0))]), |ui| draw(ui, &mut position));
    run(&ctx, with_events(vec![button(pos2(300.0, 150.0), false)]), |ui| draw(ui, &mut position));
    assert!((position - 0.75).abs() < 0.02, "{position}");
    assert!(changed);
}

#[test]
fn recent_colours_are_newest_first_without_repeats() {
    use recent_colors::{MAX_RECENT_COLORS, recent_colors as list, remember_color, share};
    assert_eq!(MAX_RECENT_COLORS, 12);
    let ctx = Context::default();
    assert!(list(&ctx).is_empty());
    for i in 0..20u8 {
        remember_color(&ctx, [i, 0, 0], None);
    }
    assert_eq!(list(&ctx).len(), 12);
    assert_eq!(list(&ctx)[0], [19, 0, 0]);
    remember_color(&ctx, [15, 0, 0], None);
    assert_eq!(list(&ctx)[..2], [[15, 0, 0], [19, 0, 0]]);
    assert_eq!(list(&ctx).iter().filter(|c| **c == [15, 0, 0]).count(), 1);
    // Trying colours in one popover leaves only the last.
    remember_color(&ctx, [1, 1, 1], None);
    remember_color(&ctx, [2, 2, 2], Some([1, 1, 1]));
    assert_eq!(list(&ctx)[..2], [[2, 2, 2], [15, 0, 0]]);

    // Picks go to the settings; without picks the settings rule.
    let mut saved = vec![[9, 9, 9]];
    share(&ctx, &mut saved);
    assert_eq!(saved, list(&ctx));
    saved = vec![[7, 7, 7]; 30];
    share(&ctx, &mut saved);
    assert_eq!(saved.len(), 12);
    assert_eq!(list(&ctx), saved);
}

// ---------------------------------------------------------------------------------------------
// disclosure, swatches, framing, hysteresis

#[test]
fn disclosure_buttons_answer_clicks() {
    let ctx = context();
    let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(20.0, 20.0));
    let mut clicked = false;
    let mut draw = |ui: &mut egui::Ui| clicked |= torno_ui_kit::disclosure_button_at(ui, rect, false, "Show").clicked();
    frame(&ctx, &mut draw);
    run(&ctx, with_events(click(rect.center())), &mut draw);
    assert!(clicked);

    let mut strip = Rect::NOTHING;
    frame(&ctx, |ui| strip = torno_ui_kit::strip_toggle(ui, true, "Browser").rect);
    let side = Tokens::get().control_height;
    assert_eq!(strip.size(), vec2(side, side));
}

#[test]
fn swatch_grids_and_aspect_tiles() {
    use torno_ui_kit::{AspectTile, aspect_grid, color_swatch, swatch_grid};
    let ctx = context();
    let values: Vec<u32> = (0..25).collect();
    let mut drawn = Vec::new();
    let mut size = egui::Vec2::ZERO;
    frame(&ctx, |ui| {
        swatch_grid(ui, &values, |ui, v| {
            let r = color_swatch(ui, egui::Id::unique(("swatch", v)), Color32::RED, *v == 3, "red", *v);
            size = r.rect.size();
            drawn.push(*v);
        })
    });
    assert_eq!(drawn, values);
    let t = Tokens::get();
    assert_eq!(size, egui::Vec2::splat(t.control_height + t.space_6));

    let tiles = [
        AspectTile { id: "spec:wide", label: "16:9", aspect: 16.0 / 9.0, selected: true },
        AspectTile { id: "spec:tall", label: "9:16", aspect: 9.0 / 16.0, selected: false },
        AspectTile { id: "spec:broken", label: "?", aspect: f64::NAN, selected: false },
    ];
    let mut picked = None;
    let mut draw = |ui: &mut egui::Ui| picked = picked.or(aspect_grid(ui, &tiles));
    torno_ui_registry::clear_handles();
    frame(&ctx, &mut draw);
    let second = torno_ui_registry::rect_of("spec:tall").map(|r| r.center()).or_else(|| torno_ui_registry::handle_at("spec:tall")).unwrap();
    run(&ctx, with_events(click(second)), &mut draw);
    assert_eq!(picked, Some(1));
}

#[test]
fn frame_guides_ignore_hostile_rects() {
    use torno_ui_kit::{FrameGuides, frame_guides};
    let ctx = context();
    let view = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
    let inner = view.shrink(50.0);
    let count = |frame_rect: Rect, guides: FrameGuides| shapes(&frame(&ctx, |ui| frame_guides(ui, view, frame_rect, guides))).len();
    let empty = shapes(&frame(&ctx, |_| {})).len();
    let plain = count(inner, FrameGuides::default());
    let all = count(inner, FrameGuides { thirds: true, safe_area: true, centre_mark: true });
    assert!(plain > empty);
    assert!(all > plain);
    let nan = Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(10.0, 10.0));
    assert_eq!(count(nan, FrameGuides { thirds: true, safe_area: true, centre_mark: true }), empty);
    assert_eq!(count(Rect::NOTHING, FrameGuides::default()), empty);
}

#[test]
fn fitting_does_not_flicker_at_the_boundary() {
    let ctx = context();
    let mut slack = 0.0;
    let mut fits = |need: f32, have: f32| {
        let mut answer = false;
        frame(&ctx, |ui| {
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            slack = ui.spacing().scroll.allocated_width();
            answer = torno_ui_kit::fits_steadily(ui, "spec", need, have);
        });
        (answer, slack)
    };
    let slack = fits(100.0, 200.0).1;
    let mut fits = |need: f32, have: f32| fits(need, have).0;
    assert!(slack > 2.0);
    assert!(fits(100.0, 200.0));
    // Having fitted, it keeps saying so while the lack is less than a scroll bar.
    assert!(fits(200.0 + slack - 1.0, 200.0));
    assert!(!fits(200.0 + slack + 1.0, 200.0));
    // Having not fitted, it needs to fit outright.
    assert!(!fits(201.0, 200.0));
    assert!(fits(200.0, 200.0));
}

// ---------------------------------------------------------------------------------------------
// settings search

#[test]
fn search_matching_folds_case_and_accents_and_ignores_single_letters() {
    languages();
    let hit = |q: &str, text: &str| search::matches_text(q, &[text]);
    assert!(hit("", "anything"));
    assert!(!hit("a", "anything"), "one letter finds nothing");
    assert!(hit("an", "Grid and axes"), "two letters start a word");
    assert!(!hit("ny", "anything"));
    assert!(hit("nyt", "anything"), "three letters match anywhere");
    assert!(hit("EDGE", "Sharp edges"));
    assert!(hit("uber", "Über alles"));
    assert!(hit("strasse", "Straße"));
    assert!(!hit("edgs", "edges"), "no fuzzy matching");
    assert!(search::matches_text("axes", &["nothing", "Grid and axes"]));
    assert!(!search::matches_text("axes", &[]));
    // Another name for the same setting.
    assert!(hit("msaa", "Anti-aliasing"));
    assert!(hit("agent cursor", "Agent pointer"));
    // Hostile length.
    assert!(!hit(&"x".repeat(10_000), "short"));
}

/// One settings page with two sections, searched for `query`. Returns which settings were shown.
fn settings(ctx: &Context, query: &str) -> (Vec<&'static str>, u32) {
    let mut shown = Vec::new();
    let mut hits = 0;
    for _ in 0..2 {
        shown.clear();
        frame(ctx, |ui| {
            let _search = search::begin(ui, query, "spec");
            search::begin_page(ui, 0, "Display");
            for (section, labels) in [("Lines", ["Edge width", "Edge colour"]), ("Shadows", ["Softness", "Strength"])] {
                search::begin_section(ui, section);
                for label in labels {
                    if search::visible(ui, &[label]) {
                        let r = ui.label(label);
                        search::remember(ui, label, r.rect);
                        search::follow(ui, label, r.rect);
                        shown.push(label);
                    }
                }
            }
            hits = search::hits(ui);
            search::store_nav(ui);
        });
    }
    (shown, hits)
}

#[test]
fn a_search_shows_matching_settings_and_whole_matching_sections() {
    let ctx = context();
    let (all, _) = settings(&ctx, "");
    assert_eq!(all, ["Edge width", "Edge colour", "Softness", "Strength"]);
    let (some, hits) = settings(&ctx, "  WIDTH ");
    assert_eq!(some, ["Edge width"]);
    assert_eq!(hits, 1);
    let (section, hits) = settings(&ctx, "shadows");
    assert_eq!(section, ["Softness", "Strength"]);
    assert_eq!(hits, 2);
    let (none, hits) = settings(&ctx, "nothing like it");
    assert!(none.is_empty());
    assert_eq!(hits, 0);
}

#[test]
fn the_arrow_keys_walk_the_results_and_an_opened_one_is_marked() {
    let ctx = context();
    torno_ui_registry::clear_handles();
    settings(&ctx, "edge");
    let (query, at, stops) = search::nav(&ctx);
    assert_eq!((query.as_str(), at), ("edge", 0));
    let labels: Vec<_> = stops.iter().map(|s| (s.page, s.label.as_str())).collect();
    assert_eq!(labels, [(0, "Edge width"), (0, "Edge colour")]);
    assert!(torno_ui_registry::handle_at("spec:search:current").is_some());
    search::set_cursor(&ctx, 1);
    assert_eq!(search::nav(&ctx).1, 1);
    // A cursor past the results goes back to the first.
    search::set_cursor(&ctx, 9);
    settings(&ctx, "edge");
    assert_eq!(search::nav(&ctx).1, 0);

    let opened = search::reveal_for(0, "edge colour", "spec");
    assert!(!opened.expired());
    search::set_reveal(&ctx, Some(opened));
    torno_ui_registry::clear_handles();
    settings(&ctx, "");
    assert!(torno_ui_registry::handle_at("spec:revealed").is_some());
    search::set_reveal(&ctx, None);
}

#[test]
fn settings_drawn_out_of_sight_count_nothing() {
    let ctx = context();
    frame(&ctx, |ui| {
        let _search = search::begin(ui, "width", "spec");
        search::begin_page(ui, 0, "Display");
        search::run_hidden(ui, "learn", |ui| {
            if search::visible(ui, &["Edge width"]) {
                ui.label("Edge width");
            }
        });
        assert_eq!(search::hits(ui), 0);
    });
    // Outside a search everything is silent.
    frame(&ctx, |ui| {
        assert!(!search::querying(ui));
        assert_eq!(search::hits(ui), 0);
    });
}

#[test]
fn typing_in_a_settings_field_is_remembered_for_one_frame() {
    let ctx = context();
    frame(&ctx, |ui| {
        search::note_key_sink(ui.ctx());
        let held = search::shift_key_sink(ui.ctx());
        search::set_key_sink_prev(ui.ctx(), held);
    });
    assert!(search::key_sink(&ctx));
    frame(&ctx, |ui| {
        let held = search::shift_key_sink(ui.ctx());
        search::set_key_sink_prev(ui.ctx(), held);
    });
    assert!(!search::key_sink(&ctx));
    assert!(!search::force_scroll(&ctx));
    search::set_force_scroll(&ctx, true);
    assert!(search::force_scroll(&ctx));
}

// ---------------------------------------------------------------------------------------------
// icons, with a tiny set of the test's own

const SQUARE: &str = r##"<svg viewBox="0 0 64 64"><title>square</title><path d="M8 8 L56 8 L56 56 L8 56 Z" fill="#010101"/></svg>"##;
const SMALL: &str = r##"<svg><circle cx="32" cy="32" r="20" fill="#010101"/></svg>"##;
const ACTIVE: &str = r##"<svg><path d="M0 0 L64 0 L64 64 L0 64 Z" fill="#0a0a0a"/></svg>"##;

static SET: IconSet = IconSet::extended(
    IconData {
        role_names: &["line", "gap", "active-3", "guide"],
        role_source_hex: &["#010101", "#ffffff", "#0a0a0a", "#333333"],
        palette: [&[[200, 0, 0], [0, 0, 0], [0, 200, 0], [90, 90, 90]], &[[0, 0, 200], [0, 0, 0], [0, 200, 200], [160, 160, 160]]],
        accent_names: &["warm"],
        accents: &[&[(2, [250, 100, 0], [250, 200, 0])]],
        accent_variants: &[],
        masters: &[("placeholder", "model", SQUARE), ("square", "model", SQUARE), ("square", "small", SMALL), ("lit", "model", ACTIVE)],
        aliases: &[("tile", "square", "warm"), ("broken", "no_such_master", "")],
        icon_accents: &[("lit", "warm")],
        danger_accent: "warm",
    },
    IconExtension { masters: &[("extra", "flat", SQUARE)], aliases: &[("box", "extra", "")], icon_accents: &[] },
);

#[test]
fn an_icon_set_resolves_names_and_draws_them_in_its_roles() {
    let ctx = context();
    // Before any set is installed, nothing panics.
    let slot = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
    assert!(icons::resolve("square").placeholder);
    frame(&ctx, |ui| {
        icons::paint_icon(ui.painter(), slot, "square", 1.0);
        icons::glyphs::cross(ui.painter(), slot, egui::Stroke::NONE);
    });

    icons::install(&SET);
    icons::install(&SET);
    assert!(std::ptr::eq(icons::installed(), &SET));
    assert!(SET.has_master("square") && SET.has_master("extra") && !SET.has_master("nope"));
    let ids = SET.master_ids();
    assert!(ids.windows(2).all(|w| w[0] <= w[1]), "{ids:?}");

    let tile = icons::resolve("tile");
    assert_eq!((tile.master, tile.accent, tile.placeholder), ("square", Some(0), false));
    assert_eq!(icons::resolve("box").master, "extra");
    assert_eq!(icons::resolve("lit").accent, Some(0), "the icon's own accent");
    for unknown in ["nope", "broken", "", icons::PLACEHOLDER] {
        let found = icons::resolve(unknown);
        assert!(found.placeholder, "{unknown}");
        assert_eq!(found.master, icons::PLACEHOLDER);
    }
    assert_eq!(icons::accent_index("warm"), Some(0));
    assert_eq!(icons::accent_index(""), None);
    assert_eq!(icons::accent_index("cold"), None);

    let off = torno_theme::ColorVision::Off;
    let light = Look::themed(false, None, off);
    let dark = Look::themed(true, None, off);
    assert_eq!(icons::role_colour("line", light), Color32::from_rgb(200, 0, 0));
    assert_eq!(icons::role_colour("line", dark), Color32::from_rgb(0, 0, 200));
    assert_eq!(icons::role_colour("gap", dark), Color32::TRANSPARENT);
    assert_eq!(icons::role_colour("unknown", dark), Color32::from_rgb(255, 0, 255));
    assert_eq!(icons::primary("lit", false, off), Color32::from_rgb(250, 100, 0));
    assert_eq!(icons::primary("square", false, off), Color32::from_rgb(0, 200, 0));

    // A pixel in the middle and one outside the square.
    let picture = icons::render(SET.doc_for("square", 64).unwrap(), light, 64).unwrap();
    assert_eq!(picture.pixel(32, 32).map(|p| (p.red(), p.green(), p.alpha())), Some((200, 0, 255)));
    assert_eq!(picture.pixel(2, 2).map(|p| p.alpha()), Some(0));
    // Small slots take the small drawing: the circle leaves the square's corner empty.
    let small = icons::render(SET.doc_for("square", 24).unwrap(), light, 64).unwrap();
    assert_eq!(small.pixel(10, 10).map(|p| p.alpha()), Some(0));
    assert!(SET.doc_for("nope", 32).is_some(), "the placeholder stands in");
    assert!(icons::render(SET.doc_for("square", 64).unwrap(), light, 0).is_none());

    // Painting an icon draws a textured rectangle in the slot.
    let out = frame(&ctx, |ui| icons::paint_icon(ui.painter(), slot, "square", 1.0));
    let textured = shapes(&out).into_iter().any(|s| {
        matches!(&s, Shape::Rect(r) if r.brush.is_some() && slot.expand(1.0).contains_rect(r.rect))
            || matches!(&s, Shape::Mesh(m) if m.texture_id != egui::TextureId::default())
    });
    assert!(textured);
    icons::clear_texture_cache(&ctx);

    // Icons added while running.
    assert!(icons::resolve("added").placeholder);
    icons::add("added", SMALL).unwrap();
    assert!(!icons::resolve("added").placeholder, "the cached miss is forgotten");
    icons::add("added", SQUARE).unwrap();
    assert!(icons::add("square", SMALL).is_err());
    assert!(icons::add("", SMALL).is_err());
    assert!(icons::add(icons::PLACEHOLDER, SMALL).is_err());
    assert!(icons::add("huge", &" ".repeat(icons::MAX_ADDED_BYTES + 1)).is_err());
}

#[test]
fn the_svg_subset_is_enforced_without_panics() {
    let bad = [
        "<svg><rect x=\"0\" y=\"0\" width=\"4\" height=\"4\"/></svg>",
        "<svg><path fill=\"#010101\"/></svg>",
        "<svg><path d=\"M0 0 l 4 4\" fill=\"#010101\"/></svg>",
        "<svg><path d=\"M0 0 L4 4\" fill=\"#123456\"/></svg>",
        "<svg><path d=\"M0 0 L4 4\" fill=\"white\"/></svg>",
        "<svg><g clip-path=\"url(#none)\"></g></svg>",
        "<svg><circle cx=\"1\" cy=\"1\" r=\"-1\"/></svg>",
        "<svg><g></svg>",
        "<svg></g></svg>",
        "<svg><path d=\"M",
        "<svg><path d=\"M 1e999 0 L 0 1e999\" fill=\"#010101\"/></svg>",
    ];
    for src in bad {
        // Refused, or at least not a crash when drawn.
        if let Ok(doc) = SET.parse(src) {
            let _ = icons::render(&doc, Look::themed(true, None, torno_theme::ColorVision::Off), 16);
        }
    }
    for src in bad.iter().take(6) {
        assert!(SET.parse(src).is_err(), "{src}");
    }
    let deep = format!("<svg>{}{}</svg>", "<g>".repeat(5_000), "</g>".repeat(5_000));
    assert!(SET.parse(&deep).is_err());
    let good = r##"<svg><defs><mask id="m"><path d="M0 0 L64 0 L64 64 Z" fill="white"/></mask><clipPath id="c"><circle cx="32" cy="32" r="30"/></clipPath></defs><g clip-path="url(#c)" opacity="0.5"><path d="M0 0 C 10 0 20 10 20 20 Q 30 30 40 20 A 5 5 0 0 1 50 20 Z" fill="none" stroke="currentColor" stroke-width="2" stroke-dasharray="4 2 1" mask="url(#m)" fill-rule="evenodd"/></g></svg>"##;
    let doc = SET.parse(good).unwrap();
    assert!(icons::render(&doc, Look::themed(false, None, torno_theme::ColorVision::Off), 32).is_some());
}
