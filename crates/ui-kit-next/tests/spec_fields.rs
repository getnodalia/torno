// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the value fields, sliders, dropdowns and pickers of `torno-ui-kit` through
//! its public API and the widget registry, with hostile values.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::float_cmp)]

extern crate torno_ui_kit_next as torno_ui_kit;

use egui::{Context, Event, Key, Modifiers, Pos2, Rect, vec2};
use torno_ui_kit::{self as kit, Count, Expressions, Picked, SearchChoice, SearchOption, SearchPicker, Slider};
use torno_ui_registry as registry;

fn run(ctx: &Context, events: Vec<Event>, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    registry::clear_handles();
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 900.0))), events, focused: true, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| kit::scope(ui, &mut draw));
    out.textures_delta.clear();
    out
}

fn context() -> Context {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    run(&ctx, vec![], |_| {});
    kit::type_face::install_weight_families(&ctx);
    run(&ctx, vec![], |_| {});
    ctx
}

fn settle(ctx: &Context, mut draw: impl FnMut(&mut egui::Ui)) {
    run(ctx, vec![], &mut draw);
    run(ctx, vec![], &mut draw);
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn click_at(ctx: &Context, pos: Pos2, mut draw: impl FnMut(&mut egui::Ui)) {
    run(ctx, vec![Event::PointerMoved(pos), button(pos, true)], &mut draw);
    run(ctx, vec![button(pos, false)], &mut draw);
    run(ctx, vec![], &mut draw);
}

fn click(ctx: &Context, handle: &str, mut draw: impl FnMut(&mut egui::Ui)) {
    settle(ctx, &mut draw);
    let pos = registry::handle_at(handle).unwrap_or_else(|| panic!("no handle {handle}: {:?}", registry::handles("")));
    click_at(ctx, pos, draw);
}

fn press(ctx: &Context, key: Key, mut draw: impl FnMut(&mut egui::Ui)) {
    let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    run(ctx, vec![event(true)], &mut draw);
    run(ctx, vec![event(false)], &mut draw);
}

fn type_text(ctx: &Context, text: &str, mut draw: impl FnMut(&mut egui::Ui)) {
    run(ctx, vec![Event::Text(text.to_owned())], &mut draw);
    run(ctx, vec![], &mut draw);
}

/// Sums of numbers, "mm" and "deg" as units.
struct Sums;

impl Expressions for Sums {
    fn is_literal(&self, text: &str) -> bool {
        text.trim_start_matches(['+', '-', '−']).starts_with(|c: char| c.is_ascii_digit())
    }
    fn is_unit(&self, unit: &str) -> bool {
        unit == "mm" || unit == "deg"
    }
    fn complete(&self, _ui: &mut egui::Ui, _response: &egui::Response, _text: &mut String) -> bool {
        false
    }
    fn unit_scale(&self, units: &str) -> (f64, &'static str) {
        if units == "in" { (1.0 / 25.4, "in") } else { (1.0, "mm") }
    }
    fn length_number(&self, mm: f64, _unit: &str, decimals: u8) -> String {
        format!("{mm:.*}", usize::from(decimals))
    }
    fn parse_length_mm(&self, text: &str, scale: f64) -> Option<f64> {
        kit::parse_number(text).map(|v| v / scale)
    }
}

#[test]
fn numbers_are_read_strictly() {
    assert_eq!(kit::parse_number(" 1 234,5 "), Some(1234.5));
    assert_eq!(kit::parse_number("\u{2212}3"), Some(-3.0));
    assert_eq!(kit::parse_number("2e3"), Some(2000.0));
    for bad in ["", "  ", "1.2,3", "1,,2", "inf", "-inf", "nan", "1e999", "12mm", "+", "--1", "é"] {
        assert_eq!(kit::parse_number(bad), None, "{bad:?}");
    }
    assert_eq!(kit::parse_number(&"9".repeat(100_000)), None);
}

#[test]
fn dragged_numbers_stay_finite_and_tidy() {
    for (raw, to) in [(1.4, 1.0), (1.6, 2.0), (3.6, 5.0), (8.0, 10.0), (120.0, 100.0), (0.004, 0.005)] {
        assert!((kit::snap_to_125(raw) - to).abs() < 1e-12, "{raw}");
    }
    for hostile in [f64::NAN, f64::INFINITY, -5.0, 0.0] {
        assert!(kit::snap_to_125(hostile).is_finite());
        assert!(kit::scrub_step(hostile).is_finite());
    }
    assert_eq!(kit::scrub_step(5.0), 0.01);
    assert_eq!(kit::scrub_step(50.0), 0.1);
    assert_eq!(kit::scrub_step(1e30), 1e6);
    assert!((kit::scrubbed(10.0, 3.0, 0.1, false) - 10.3).abs() < 1e-9);
    assert_eq!(kit::scrubbed(1.0, -500.0, 0.1, true), 0.0);
    assert_eq!(kit::scrubbed(9.999e11, 1e12, 1e6, false), 9.999e11);
    assert!(kit::scrubbed(1.0, f32::NAN, 0.1, false).is_finite());
    assert!(kit::scrubbed(1.0, f32::INFINITY, 0.1, false).is_finite());
    assert_eq!(kit::scrubbed(1.0, 1.0, 0.0, false), 1.0);
    let literal = kit::literal(&Sums, " -2,50 mm ").unwrap();
    assert_eq!((literal.number, literal.unit.as_str(), literal.comma), (-2.5, " mm", true));
    assert_eq!(kit::scrub_text(-0.0001, 0.01, &literal), "0,00 mm");
    assert_eq!(kit::scrub_text(3.0, 100.0, &literal), "3 mm");
    for bad in ["width", "2 parsec", "1e3", "2000000000000 mm", "", "1.2.3"] {
        assert_eq!(kit::literal(&Sums, bad), None, "{bad:?}");
    }
}

#[test]
fn the_language_is_installed_and_scrubbing_has_one_owner() {
    let ctx = context();
    assert!(kit::expressions(&ctx).is_none());
    kit::install_expressions(&ctx, std::sync::Arc::new(Sums));
    assert!(kit::expressions(&ctx).is_some());
    let (a, b) = (egui::Id::unique("a"), egui::Id::unique("b"));
    kit::set_scrubbing(&ctx, a, true);
    kit::set_scrubbing(&ctx, b, false);
    assert!(kit::is_scrubbing(&ctx));
    kit::set_scrubbing(&ctx, a, false);
    assert!(!kit::is_scrubbing(&ctx));
    kit::set_viewport_half_height(&ctx, f64::NAN);
}

/// Every field of the package, with whatever values are given.
fn every_field(ui: &mut egui::Ui, number: f64, text: &str, index: usize) {
    let mut value = number;
    let mut words = text.to_owned();
    let mut vector = [number; 3];
    let mut selected = index;
    let id = |name: &str| egui::Id::unique(("spec", name));
    kit::field(ui, &mut words);
    kit::hint_field(ui, &mut words, "Hint");
    kit::checked_field(ui, &mut words, "", true);
    kit::text_field(ui, &mut words, "Hint");
    kit::text_field_reserving(ui, &mut words, "", f32::NAN);
    kit::text_field_reserving(ui, &mut words, "", 1e30);
    kit::multiline_text_field(ui, "Notes", id("notes"), &mut words);
    kit::text_area(ui, "Area", id("area"), &mut words, usize::MAX, 10);
    kit::text_area(ui, "Area", id("area0"), &mut words, 0, 0);
    kit::password_field(ui, id("password"), &mut words, "");
    kit::message_field(ui, id("message"), &mut words, "");
    kit::read_only_text(ui, text);
    kit::value_pair(ui, "Pair", [&mut text.to_owned(), &mut text.to_owned()], ["X", "Y"], None);
    kit::placement_field(ui, id("place"), &mut words, "");
    let size = kit::placement_field_content_size(ui, text);
    assert!(size.x.is_finite() && size.y.is_finite());
    kit::canvas_value_field(ui, id("canvas"), &mut words, true, "");
    kit::cell_editor(ui, id("cell"), &mut words, "", true);
    kit::wide_cell_editor(ui, id("wide"), &mut words, "", false, f32::NAN, ("note", true));
    kit::search_field(ui, id("search"), &mut words, "");
    kit::menu_filter(ui, id("filter"), &mut words, "");
    kit::library_cell(ui, id("library"), &mut words, "Pick", |_| {});
    kit::inline_name(ui, Rect::NOTHING, id("inline"), &mut words);
    kit::selection_field(ui, text, kit::Selection { active: true, filled: true, ..Default::default() });
    kit::number_field(ui, &mut value, 0.0..=10.0, number, text);
    let reversed_unit = (10.0, 0.0);
    kit::number_field(ui, &mut value, reversed_unit.0..=reversed_unit.1, 1.0, "");
    kit::number_field(ui, &mut value, f64::NAN..=f64::NAN, 1.0, "");
    kit::number_field_preserving(ui, &mut value, 0.0..=10.0, 1.0, "");
    kit::compact_number_field(ui, &mut value, f64::NEG_INFINITY..=f64::INFINITY, 1.0, "");
    kit::vector3_field(ui, &mut vector, -1.0..=1.0, "mm");
    kit::number_fields(ui, &mut [] as &mut [f64], 0.0..=1.0, 1.0, "");
    kit::track_number(ui, &mut value, number, usize::MAX);
    kit::fraction_field(ui, &mut value);
    kit::scalar_field(ui, &mut value, 0.0..=1.0);
    kit::mixed_scalar_field(ui, &mut value, 0.0..=1.0, Some("Mixed"));
    kit::length_field(ui, &mut value, text, u8::MAX);
    let reversed_len = (10.0, -10.0);
    kit::bounded_length_field(ui, &mut value, "mm", 3, reversed_len.0..=reversed_len.1, number);
    kit::angle_field(ui, &mut value);
    let crossed = (5, 1);
    kit::whole_number_field(ui, &mut (index as u64), crossed.0..=crossed.1, "");
    let eval = |_: &str| Some(number);
    kit::count_field(ui, &mut words, &Count { min: i64::MIN, max: i64::MAX, eval: &eval });
    kit::slider(ui, &mut value, 0.0..=1.0, Slider::default());
    kit::slider(ui, &mut value, 5.0..=5.0, Slider { step: Some(number), off_endpoint: true, ..Slider::default() });
    let reversed_slider = (1.0, 0.0);
    kit::mixed_slider(ui, &mut value, reversed_slider.0..=reversed_slider.1, Some("Mixed"));
    kit::dropdown(ui, "empty", &mut selected, &[]);
    kit::dropdown(ui, "one", &mut selected, &["a"]);
    kit::dropdown_icons(ui, "icons", &mut selected, &[("nothing", text)]);
    kit::compact_dropdown_menu(ui, "compact", text, |_| {});
}

#[test]
fn no_field_fails_on_hostile_values_with_or_without_a_language() {
    let long = "é\u{202e}\n".repeat(5_000);
    for language in [false, true] {
        let ctx = context();
        if language {
            kit::install_expressions(&ctx, std::sync::Arc::new(Sums));
        }
        for (number, text, index) in [(f64::NAN, "", 0), (f64::INFINITY, "nan", usize::MAX), (-f64::MAX, long.as_str(), 7), (1e300, "1e999", 1)] {
            for width in [500.0, 1.0] {
                for _ in 0..2 {
                    run(&ctx, vec![], |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.set_max_width(width);
                            every_field(ui, number, text, index);
                        });
                    });
                }
            }
        }
    }
}

/// A box that floats over the canvas is compact: the app reserves 24 points for it, frame
/// included, and places the next click beside it. A taller box takes that click.
#[test]
fn canvas_value_boxes_leave_the_canvas_click_alone() {
    let ctx = context();
    let mut words = String::from("12.345");
    let mut heights = [0.0_f32; 3];
    settle(&ctx, |ui| {
        heights[0] = kit::placement_field(ui, egui::Id::unique("place"), &mut words, "Radius").rect.height();
        heights[1] = kit::canvas_value_field(ui, egui::Id::unique("canvas"), &mut words, true, "Radius").rect.height();
        heights[2] = kit::placement_field_content_size(ui, &words).y;
    });
    // The owner's frame adds up to two points above and two below.
    for height in heights {
        assert!(height > 0.0 && height <= 20.0, "{heights:?}");
    }
}

/// Text shown line by line (the licences) can be read by a screen reader, each line as it is.
#[test]
fn every_shown_line_of_a_text_is_readable() {
    let ctx = context();
    ctx.enable_accesskit();
    let draw = |ui: &mut egui::Ui| kit::text_lines(ui, "licences", "Third-party software\n\nsecond line");
    run(&ctx, vec![], draw);
    let out = run(&ctx, vec![], draw);
    let update = out.platform_output.accesskit_update.expect("accessibility is on");
    for line in ["Third-party software", "second line"] {
        assert!(update.nodes.iter().any(|(_, n)| n.label() == Some(line) || n.value() == Some(line)), "{line}: not readable");
    }
}

/// A value that copies itself keeps its spoken name and also carries the value it shows.
#[test]
fn a_copyable_value_is_readable_by_the_value_it_shows() {
    let ctx = context();
    ctx.enable_accesskit();
    let draw = |ui: &mut egui::Ui| {
        kit::copy_cell(ui, "(1.00, 2.00) mm", "Centre: (1.00, 2.00) mm", false, "Copy");
    };
    run(&ctx, vec![], draw);
    let out = run(&ctx, vec![], draw);
    let update = out.platform_output.accesskit_update.expect("accessibility is on");
    let found = update.nodes.iter().find(|(_, n)| n.value() == Some("(1.00, 2.00) mm")).expect("a node with the value");
    assert_eq!(found.1.label(), Some("Centre: (1.00, 2.00) mm"));
}

/// A selection box is named after its row and carries what is picked as its value.
#[test]
fn a_selection_box_is_named_after_its_row() {
    let ctx = context();
    ctx.enable_accesskit();
    let draw = |ui: &mut egui::Ui| {
        kit::row(ui, "Bodies", |ui| {
            kit::selection_field(ui, "2 selected", kit::Selection { active: false, filled: true, ..Default::default() });
        });
    };
    run(&ctx, vec![], draw);
    let out = run(&ctx, vec![], draw);
    let update = out.platform_output.accesskit_update.expect("accessibility is on");
    let found = update.nodes.iter().find(|(_, n)| n.role() == egui::accesskit::Role::Button && n.label() == Some("Bodies"));
    assert_eq!(found.and_then(|(_, n)| n.value()), Some("2 selected"));
}

#[test]
fn drawing_alone_changes_no_value() {
    let ctx = context();
    let mut length = 1.000_000_000_1_f64;
    let mut preserved = 250.0;
    let mut slid = 7.0;
    let mut angle = 33.333_333_333_333_f64;
    let original = (length.to_bits(), angle.to_bits());
    for _ in 0..4 {
        run(&ctx, vec![], |ui| {
            kit::length_field(ui, &mut length, "mm", 3);
            kit::number_field_preserving(ui, &mut preserved, 0.0..=100.0, 1.0, "");
            kit::slider(ui, &mut slid, 0.0..=1.0, Slider { off_endpoint: true, ..Slider::default() });
            kit::angle_field(ui, &mut angle);
        });
    }
    assert_eq!((length.to_bits(), angle.to_bits()), original);
    assert_eq!((preserved, slid), (250.0, 7.0));
}

#[test]
fn a_field_accepts_with_enter_and_a_password_is_never_copied() {
    let ctx = context();
    let mut value = String::new();
    let mut accepted = false;
    let mut draw = |ui: &mut egui::Ui| {
        accepted |= kit::focused_field(ui, &mut value);
    };
    settle(&ctx, &mut draw);
    type_text(&ctx, "12 + 3", &mut draw);
    press(&ctx, Key::Enter, &mut draw);
    assert!(accepted);
    assert_eq!(value, "12 + 3");

    let ctx = context();
    let mut secret = "hunter2".to_owned();
    let id = egui::Id::unique("secret");
    let mut draw = |ui: &mut egui::Ui| {
        kit::password_field(ui, id, &mut secret, "");
    };
    settle(&ctx, &mut draw);
    ctx.memory_mut(|m| m.request_focus(id));
    settle(&ctx, &mut draw);
    let select_all = |pressed| Event::Key {
        key: Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers { ctrl: true, command: true, ..Modifiers::NONE },
    };
    run(&ctx, vec![select_all(true), select_all(false)], &mut draw);
    let out = run(&ctx, vec![Event::Copy], &mut draw);
    assert!(
        !out.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text.contains("hunter2"))),
        "the password reached the clipboard"
    );
}

/// After a pick with the pointer the box lets go of the keyboard, so a value typed next and its
/// Enter go to the window, not back into the list.
#[test]
fn a_dropdown_picked_with_the_pointer_does_not_keep_the_keyboard() {
    let ctx = context();
    let mut selected = 0;
    let mut draw = |ui: &mut egui::Ui| {
        kit::row(ui, "Mode", |ui| kit::dropdown(ui, "mode", &mut selected, &["Join", "Cut"]));
    };
    settle(&ctx, &mut draw);
    let box_at = registry::rects("").into_iter().find(|(name, _)| name.contains("Mode")).map(|(_, rect)| rect.center());
    click_at(&ctx, box_at.expect("the box published a rect"), &mut draw);
    click(&ctx, "dialog:Mode:Cut", &mut draw);
    settle(&ctx, &mut draw);
    assert_eq!(ctx.memory(|memory| memory.focused()), None);
    press(&ctx, Key::Enter, &mut draw);
    settle(&ctx, &mut draw);
    assert!(registry::handle_at("dialog:Mode:Join").is_none(), "Enter opened the list again");
}

/// A whole number in Preferences steps by one with the arrows beside it.
#[test]
fn a_whole_number_setting_steps_with_its_arrows() {
    let ctx = context();
    let mut rows = 50_u16;
    let mut draw = |ui: &mut egui::Ui| {
        kit::row(ui, "Rows", |ui| kit::settings_whole_number(ui, &mut rows, 5..=200));
    };
    click(&ctx, "dialog:Rows down", &mut draw);
    click(&ctx, "dialog:Rows up", &mut draw);
    click(&ctx, "dialog:Rows up", &mut draw);
    assert_eq!(rows, 51);
}

#[test]
fn a_dropdown_picks_by_its_published_name() {
    let ctx = context();
    let mut selected = 0;
    let mut draw = |ui: &mut egui::Ui| {
        kit::row(ui, "Mode", |ui| kit::dropdown(ui, "mode", &mut selected, &["Join", "Cut"]));
    };
    settle(&ctx, &mut draw);
    let box_at = registry::rects("").into_iter().find(|(name, _)| name.contains("Mode")).map(|(_, rect)| rect.center());
    click_at(&ctx, box_at.expect("the box published a rect"), &mut draw);
    click(&ctx, "dialog:Mode:Cut", &mut draw);
    assert_eq!(selected, 1);
}

#[test]
fn the_search_picker_takes_the_first_match_or_a_custom_value() {
    let values: Vec<String> = (0..5_000).map(|i| format!("model-{i}")).collect();
    let choices: Vec<SearchChoice<'_>> = values.iter().map(|v| SearchChoice { value: v, label: v, tip: "a model", group: Some("All") }).collect();
    let ctx = context();
    let mut picked: Option<Picked> = None;
    let mut draw = |ui: &mut egui::Ui| {
        let out = kit::search_picker(
            ui,
            SearchPicker {
                id: "models",
                handles: "spec:models",
                current: "model-3",
                current_value: "model-3",
                hint: "Search",
                choices: &choices,
                custom: true,
                note: None,
                open_group: None,
                enabled: true,
            },
        );
        picked = out.inner.or(picked.take());
    };
    click(&ctx, "spec:models", &mut draw);
    settle(&ctx, &mut draw);
    assert!(registry::handle_at("spec:models:search").is_some());
    assert!(registry::handle_at("spec:models:model-0").is_some());
    assert!(registry::handle_at("spec:models:model-4999").is_none(), "every row was laid out");
    type_text(&ctx, "model-4999", &mut draw);
    press(&ctx, Key::Enter, &mut draw);
    assert_eq!(picked, Some(Picked::Listed("model-4999".to_owned())));

    let mut picked: Option<Picked> = None;
    let mut draw = |ui: &mut egui::Ui| {
        let out = kit::search_picker(
            ui,
            SearchPicker {
                id: "models",
                handles: "spec:models",
                current: "",
                current_value: "",
                hint: "Search",
                choices: &choices,
                custom: true,
                note: Some("a note"),
                open_group: Some("nothing"),
                enabled: true,
            },
        );
        picked = out.inner.or(picked.take());
    };
    click(&ctx, "spec:models", &mut draw);
    settle(&ctx, &mut draw);
    type_text(&ctx, "my own", &mut draw);
    press(&ctx, Key::Enter, &mut draw);
    assert_eq!(picked, Some(Picked::Custom("my own".to_owned())));
}

#[test]
fn a_searchable_dropdown_filters_and_takes_a_typed_value() {
    let ctx = context();
    let options = [
        SearchOption { value: "a", label: "Alpha", handle: Some("spec:alpha") },
        SearchOption { value: "b", label: "Beta", handle: Some("spec:beta") },
    ];
    let mut filter = String::new();
    let mut picked = None;
    let mut draw = |ui: &mut egui::Ui| {
        let out = kit::row(ui, "Pick", |ui| kit::searchable_dropdown(ui, "spec", "Alpha", &mut filter, &options, Some("Use it"), None));
        picked = out.or(picked.take());
    };
    click(&ctx, "dialog:Pick", &mut draw);
    settle(&ctx, &mut draw);
    let search = registry::handles("").into_iter().find(|(name, _)| name == "dialog:Pick search").expect("a search box");
    click_at(&ctx, search.1, &mut draw);
    type_text(&ctx, "BET", &mut draw);
    assert!(registry::handle_at("spec:alpha").is_none());
    click(&ctx, "spec:beta", &mut draw);
    assert_eq!(picked.as_deref(), Some("b"));
}

/// Up and Down step or move within a value box over the canvas; they never leave it.
#[test]
fn canvas_value_boxes_keep_the_arrows() {
    let ctx = context();
    let mut words = String::from("10 mm");
    let id = egui::Id::unique("canvas-arrows");
    let mut focus = true;
    let mut draw = |ui: &mut egui::Ui| {
        let _ = ui.button("above");
        let response = kit::canvas_value_field(ui, id, &mut words, false, "");
        if std::mem::take(&mut focus) {
            response.request_focus();
        }
        let _ = ui.button("below");
    };
    settle(&ctx, &mut draw);
    for key in [Key::ArrowUp, Key::ArrowUp, Key::ArrowDown, Key::ArrowDown] {
        press(&ctx, key, &mut draw);
        settle(&ctx, &mut draw);
        assert!(ctx.memory(|m| m.has_focus(id)), "{key:?} left the box");
    }
}
