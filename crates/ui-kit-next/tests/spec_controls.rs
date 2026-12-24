// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the basic controls and forms of `torno-ui-kit` (buttons, footers,
//! checkboxes, chips, form rows, segmented values, sections, settings layout, text and report
//! widgets, suggestions and shortcuts) through its public API and the widget registry.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_controls.rs: the same tests against the new crate, under
// the name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;

use std::cell::Cell;
use std::sync::Once;

use egui::{Color32, Context, Key, Modifiers, Pos2, Rect, Shape, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit::{
    self as kit, Action, Button, CheckStatus, Footer, PairButton, Segments, SettingsBadgeTone, SettingsChip, StatusTip, StatusTone, Text,
};
use torno_ui_registry as registry;

// ---------------------------------------------------------------------------------------------
// Harness

static CATALOG: torno_ui_text::Catalog =
    torno_ui_text::Catalog::new("en", "English", r#"{"spec.width": "Width", "spec.run": "Run it", "spec.on": "Switched on"}"#);
static LANGUAGES: [&torno_ui_text::Catalog; 1] = [&CATALOG];

fn input(width: f32, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0))), events, focused: true, ..Default::default() }
}

fn context() -> Context {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        torno_ui_text::install(&LANGUAGES);
    });
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    run(&ctx, 500.0, vec![], |_| {});
    kit::type_face::install_weight_families(&ctx);
    run(&ctx, 500.0, vec![], |_| {});
    ctx
}

/// One frame: the registry is cleared, as the host does, then `draw` runs.
fn run(ctx: &Context, width: f32, events: Vec<egui::Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    registry::clear_handles();
    let mut out = ctx.run_ui(input(width, events), draw);
    out.textures_delta.clear();
    out
}

/// Two quiet frames, so that widths and ids have settled.
fn settle(ctx: &Context, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    run(ctx, 500.0, vec![], &mut draw);
    run(ctx, 500.0, vec![], &mut draw)
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// Draw, click where `handle` was published, and draw once more with the click.
fn click(ctx: &Context, handle: &str, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    settle(ctx, &mut draw);
    let at = registry::handle_at(handle).unwrap_or_else(|| panic!("no handle {handle}: {:?}", names("")));
    click_at(ctx, at, draw)
}

fn click_at(ctx: &Context, at: Pos2, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    run(ctx, 500.0, vec![egui::Event::PointerMoved(at), button(at, true)], &mut draw);
    run(ctx, 500.0, vec![button(at, false)], &mut draw)
}

/// Press and release a key over two frames.
fn press(ctx: &Context, key: Key, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    let out = run(ctx, 500.0, vec![event(true)], &mut draw);
    run(ctx, 500.0, vec![event(false)], &mut draw);
    out
}

fn names(prefix: &str) -> Vec<String> {
    registry::handles(prefix).into_iter().map(|(n, _)| n).collect()
}

fn has(handle: &str) -> bool {
    registry::handle_at(handle).is_some()
}

/// A name published as a rect only (no handle).
fn rect(name: &str) -> Rect {
    assert!(registry::handle_at(name).is_none(), "{name} is a rect, not a handle");
    registry::rect_of(name).unwrap_or_else(|| panic!("no rect {name}: {:?}", registry::rects("")))
}

fn drawn(name: &str) -> bool {
    registry::rect_of(name).is_some()
}

/// [`click`] for a name published as a rect only.
fn click_rect(ctx: &Context, name: &str, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    settle(ctx, &mut draw);
    let at = rect(name).center();
    click_at(ctx, at, draw)
}

fn flat(out: &egui::FullOutput) -> Vec<Shape> {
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

fn painted_text(out: &egui::FullOutput) -> Vec<String> {
    flat(out).into_iter().filter_map(|s| if let Shape::Text(t) = s { Some(t.galley.text().to_owned()) } else { None }).collect()
}

// ---------------------------------------------------------------------------------------------
// Buttons

#[test]
fn buttons_publish_their_handles_and_answer_clicks_and_keys() {
    let ctx = context();
    let mut hits = Vec::new();
    let draw = |ui: &mut egui::Ui, hits: &mut Vec<&'static str>| {
        if kit::button(ui, "Plain", Button::Normal).clicked() {
            hits.push("plain");
        }
        if kit::button(ui, "spec.run", Button::Enabled(false)).clicked() {
            hits.push("disabled");
        }
        if kit::primary_button(ui, "spec.run").clicked() {
            hits.push("primary");
        }
        if kit::text_button(ui, "spec.on", true).clicked() {
            hits.push("text");
        }
        if kit::wide_form_button(ui, "Wide", true, true).clicked() {
            hits.push("wide");
        }
    };
    click(&ctx, "dialog:button::Plain", |ui| draw(ui, &mut hits));
    assert!(has("dialog:button:spec.run"), "{:?}", names(""));
    assert!(has("dialog:action:spec.on"), "{:?}", names(""));
    click(&ctx, "dialog:button:spec.run", |ui| draw(ui, &mut hits));
    click(&ctx, "dialog:action:spec.on", |ui| draw(ui, &mut hits));
    assert_eq!(hits, ["plain", "primary", "text"]);

    // The disabled button and the text of a translated one.
    let out = settle(&ctx, |ui| draw(ui, &mut hits));
    let text = painted_text(&out);
    assert_eq!(text.iter().filter(|t| *t == "Run it").count(), 2, "{text:?}");
    assert!(text.contains(&"spec.on".to_owned()), "text_button shows its label as given: {text:?}");

    // Tab reaches a button and Space and Enter press it.
    let ctx = context();
    let mut count = 0;
    let mut one = |ui: &mut egui::Ui| {
        if kit::button(ui, "Only", Button::Primary).clicked() {
            count += 1;
        }
    };
    settle(&ctx, &mut one);
    press(&ctx, Key::Tab, &mut one);
    press(&ctx, Key::Space, &mut one);
    press(&ctx, Key::Enter, &mut one);
    assert_eq!(count, 2);
}

#[test]
fn a_labelled_form_row_names_the_buttons_inside_it_and_a_pair_shares_the_width() {
    let ctx = context();
    let mut rects = Vec::new();
    let mut answer = (false, false);
    let mut draw = |ui: &mut egui::Ui| {
        rects.clear();
        kit::scope(ui, |ui| {
            kit::row(ui, "Export", |ui| {
                kit::button(ui, "Now", Button::Small);
            });
        });
        let pair = [PairButton { key: "a", label: "Fit", icon: None }, PairButton { key: "b", label: "A much longer label", icon: None }];
        let got = kit::button_pair(ui, "view", [true, false], pair);
        answer = (answer.0 || got.0, answer.1 || got.1);
        rects.extend([registry::rect_of("view:a"), registry::rect_of("view:b")]);
    };
    click(&ctx, "view:b", &mut draw);
    assert!(has("dialog:button:Export:Now"), "{:?}", names("dialog:button"));
    assert_eq!(answer, (false, true));
    let (a, b) = (rects[0].unwrap(), rects[1].unwrap());
    assert!((a.width() - b.width()).abs() < 0.5 && a.right() < b.left(), "{a:?} {b:?}");
}

#[test]
fn icon_buttons_take_the_rect_they_are_given() {
    let ctx = context();
    let at = Rect::from_min_size(pos2(40.0, 40.0), vec2(28.0, 28.0));
    let mut got = None;
    let mut clicks = 0;
    let mut draw = |ui: &mut egui::Ui| {
        let response = kit::icon_button_at(ui, at, "close", "spec.run");
        clicks += usize::from(response.clicked());
        got = Some(response.rect);
    };
    settle(&ctx, &mut draw);
    click_at(&ctx, at.center(), &mut draw);
    assert_eq!((got, clicks), (Some(at), 1));
    assert_eq!([kit::MOVE_UP, kit::MOVE_DOWN], ["▲", "▼"]);
}

// ---------------------------------------------------------------------------------------------
// Footer

fn footer(ui: &mut egui::Ui, ok_enabled: bool, nothing: bool, seen: &mut Vec<Action>) {
    ui.set_width(360.0);
    let options = Footer { apply: Some("Apply"), status: Some("3 faces"), nothing_to_apply: nothing, ..Default::default() };
    let action = kit::footer(ui, "OK", "Cancel", ok_enabled, options);
    if action != Action::None {
        seen.push(action);
    }
}

#[test]
fn the_footer_answers_clicks_and_keys_and_counts_what_is_live() {
    assert_eq!(Action::default(), Action::None);
    let ctx = context();
    let mut seen = Vec::new();
    click(&ctx, "dialog:ok", |ui| footer(ui, true, false, &mut seen));
    assert!(rect("dialog:footer").contains_rect(rect("dialog:footer:actions")));
    for name in ["dialog:ok", "dialog:cancel", "dialog:apply"] {
        assert!(has(name) && drawn(name), "{name}: {:?}", names("dialog:"));
    }
    assert!(has("dialog:OK") && has("dialog:Cancel"), "{:?}", names("dialog:"));
    assert_eq!(registry::count_of("dialog:ok:enabled"), Some(1.0));
    assert_eq!(registry::count_of("dialog:apply:enabled"), Some(1.0));
    let x = |n: &str| registry::handle_at(n).unwrap().x;
    assert!(x("dialog:cancel") < x("dialog:apply") && x("dialog:apply") < x("dialog:ok"));
    click(&ctx, "dialog:cancel", |ui| footer(ui, true, false, &mut seen));
    click(&ctx, "dialog:apply", |ui| footer(ui, true, false, &mut seen));
    press(&ctx, Key::Enter, |ui| footer(ui, true, false, &mut seen));
    // Each click left focus on its button; drop it so Enter is the card's.
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    seen.truncate(3);
    press(&ctx, Key::Enter, |ui| footer(ui, true, false, &mut seen));
    press(&ctx, Key::Escape, |ui| footer(ui, true, false, &mut seen));
    assert_eq!(seen, [Action::Ok, Action::Cancel, Action::Apply, Action::Ok, Action::Cancel]);

    // Disabled OK: neither OK, Apply nor Enter; Cancel stays.
    let ctx = context();
    let mut seen = Vec::new();
    click(&ctx, "dialog:ok", |ui| footer(ui, false, false, &mut seen));
    click(&ctx, "dialog:apply", |ui| footer(ui, false, false, &mut seen));
    assert_eq!(registry::count_of("dialog:ok:enabled"), Some(0.0));
    assert_eq!(registry::count_of("dialog:apply:enabled"), Some(0.0));
    let ctx = context();
    press(&ctx, Key::Enter, |ui| footer(ui, false, false, &mut seen));
    press(&ctx, Key::Escape, |ui| footer(ui, false, false, &mut seen));
    assert_eq!(seen, [Action::Cancel]);

    // Nothing to apply: Apply alone is dead.
    let ctx = context();
    let mut seen = Vec::new();
    click(&ctx, "dialog:apply", |ui| footer(ui, true, true, &mut seen));
    assert_eq!(registry::count_of("dialog:apply:enabled"), Some(0.0));
    assert_eq!(registry::count_of("dialog:ok:enabled"), Some(1.0));
    assert_eq!(seen, []);
}

#[test]
fn empty_footer_labels_leave_their_buttons_out() {
    let ctx = context();
    settle(&ctx, |ui| {
        kit::footer(ui, "", "Close", true, Footer::default());
    });
    assert!(has("dialog:cancel"));
    assert!(!has("dialog:ok") && !has("dialog:apply"), "{:?}", names("dialog:"));
    assert_eq!(registry::count_of("dialog:ok:enabled"), Some(0.0));
}

#[test]
fn keyboard_answers_of_a_card() {
    let ctx = context();
    let mut seen = Vec::new();
    for (key, enabled) in [(Key::Escape, false), (Key::Enter, false), (Key::Enter, true)] {
        press(&ctx, key, |ui| {
            let action = kit::keyboard(ui.ctx(), enabled);
            if action != Action::None {
                seen.push(action);
            }
        });
    }
    assert_eq!(seen, [Action::Cancel, Action::Ok]);
}

#[test]
fn heading_answers_sit_right_to_left_from_the_edge_and_can_be_clicked() {
    let ctx = context();
    let mut seen = Vec::new();
    for which in [Action::Ok, Action::Apply, Action::Cancel] {
        let spot = Cell::new(Pos2::ZERO);
        let mut draw = |ui: &mut egui::Ui| {
            let band = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 32.0));
            let mut actions = kit::HeaderActions::new(ui, band, 392.0, "OK", Some("Apply"), "Cancel");
            let [ok, apply, cancel] = [Action::Ok, Action::Apply, Action::Cancel].map(|a| actions.rect(a).unwrap());
            assert!(cancel.right() <= apply.left() && apply.right() <= ok.left() && ok.right() <= 392.5);
            assert!((actions.left(392.0) - cancel.left()).abs() < 0.5);
            assert!(actions.rect(Action::None).is_none());
            spot.set(actions.rect(which).unwrap().center());
            let action = actions.show(ui, true);
            if action != Action::None {
                seen.push(action);
            }
        };
        settle(&ctx, &mut draw);
        assert!(rect("dialog:header:actions").width() > 0.0);
        click_at(&ctx, spot.get(), &mut draw);
    }
    assert_eq!(seen, [Action::Ok, Action::Apply, Action::Cancel]);
}

// ---------------------------------------------------------------------------------------------
// Checkboxes and choices

#[test]
fn a_checkbox_toggles_from_its_box_its_label_and_the_keyboard() {
    let ctx = context();
    let mut on = false;
    let mut changes = 0;
    let spot = Cell::new(Rect::NOTHING);
    let mut draw = |ui: &mut egui::Ui| {
        let response = kit::checkbox(ui, "Snap", &mut on);
        changes += usize::from(response.changed());
        spot.set(response.rect);
        assert!(response.rect.height() >= ui.spacing().interact_size.y - 0.5);
    };
    settle(&ctx, &mut draw);
    let left = pos2(spot.get().left() + 6.0, spot.get().center().y);
    click_at(&ctx, left, &mut draw);
    let right = pos2(spot.get().right() - 3.0, spot.get().center().y);
    click_at(&ctx, right, &mut draw);
    press(&ctx, Key::Tab, &mut draw);
    press(&ctx, Key::Space, &mut draw);
    assert_eq!((on, changes), (true, 3));
}

#[test]
fn a_mixed_checkbox_turns_everything_on() {
    let ctx = context();
    let mut value = true;
    let mut rect = Rect::NOTHING;
    let mut mixed = true;
    let mut draw = |ui: &mut egui::Ui| {
        let response = kit::checkbox_indeterminate(ui, "All", &mut value, mixed);
        if response.changed() {
            mixed = false;
        }
        rect = response.rect;
    };
    settle(&ctx, &mut draw);
    let at = pos2(10.0, 12.0);
    click_at(&ctx, at, &mut draw);
    assert!(value && !mixed, "a click from mixed turns it on");
}

#[test]
fn a_bare_checkbox_at_a_rect() {
    let ctx = context();
    let at = Rect::from_min_size(pos2(100.0, 100.0), vec2(20.0, 20.0));
    let mut on = true;
    let mut draw = |ui: &mut egui::Ui| {
        assert_eq!(kit::checkbox_at(ui, at, "Visible", &mut on).rect, at);
    };
    settle(&ctx, &mut draw);
    click_at(&ctx, at.center(), &mut draw);
    assert!(!on);
}

#[test]
fn a_grid_of_checkboxes_uses_as_many_columns_as_fit() {
    let ctx = context();
    let mut values = [false; 4];
    let draw = |ui: &mut egui::Ui, values: &mut [bool; 4], width: f32| {
        ui.set_width(width);
        let [a, b, c, d] = values;
        let mut items = [("spec.on", a), ("Two", b), ("Three", c), ("Four", d)];
        kit::checkbox_grid(ui, &mut items, 2);
    };
    click(&ctx, "dialog:Three", |ui| draw(ui, &mut values, 300.0));
    assert_eq!(values, [false, false, true, false]);
    assert!(has("dialog:spec.on"), "{:?}", names("dialog:"));
    assert!(registry::rect_of("dialog:checkbox:Two").is_some());
    let at = |n: &str| registry::handle_at(n).unwrap();
    assert!((at("dialog:spec.on").y - at("dialog:Two").y).abs() < 0.5 && at("dialog:spec.on").x < at("dialog:Two").x);
    assert!(at("dialog:Three").y > at("dialog:Two").y);
    // Too narrow for two: one column.
    settle(&ctx, |ui| draw(ui, &mut values, 90.0));
    let at = |n: &str| registry::handle_at(n).unwrap();
    assert!(at("dialog:Two").y > at("dialog:spec.on").y && (at("dialog:Two").x - at("dialog:spec.on").x).abs() < 40.0);
}

#[test]
fn options_rows_and_emphasis() {
    let ctx = context();
    let mut a = false;
    click(&ctx, "dialog:First", |ui| {
        kit::options(ui, "opts", &mut [("First", &mut a)]);
    });
    assert!(a && has("dialog:section:Options"), "{:?}", names("dialog:"));

    let mut clicks = 0;
    click(&ctx, "sketch_palette:toggle:grid", |ui| {
        ui.set_width(200.0);
        clicks += usize::from(kit::checkbox_row(ui, "grid", "spec.on", false));
    });
    assert_eq!(clicks, 1);

    let labels = kit::EmphasisLabels { bold: "Bold", italic: "Italic", no_bold: "This face has no bold" };
    let (mut bold, mut italic) = (true, false);
    click(&ctx, "dialog:Italic", |ui| kit::text_emphasis(ui, &mut bold, &mut italic, true, &labels));
    assert_eq!((bold, italic), (true, true));
    click(&ctx, "dialog:Bold", |ui| kit::text_emphasis(ui, &mut bold, &mut italic, true, &labels));
    assert_eq!((bold, italic), (false, true));
    // No bold face: bold is forced off and cannot be switched on.
    bold = true;
    click(&ctx, "dialog:Bold", |ui| kit::text_emphasis(ui, &mut bold, &mut italic, false, &labels));
    assert!(!bold);
    assert!(registry::rect_of("dialog:emphasis:Bold").is_some());
}

#[test]
fn tool_choices_chips_and_pickers_report_the_key_clicked() {
    let ctx = context();
    let choices = [
        kit::ToolChoice { key: "line", icon: "close", label: "Line", enabled: true },
        kit::ToolChoice { key: "arc", icon: "close", label: "Arc", enabled: true },
        kit::ToolChoice { key: "off", icon: "close", label: "Off", enabled: false },
    ];
    let mut picked = Vec::new();
    for key in ["arc", "off"] {
        click(&ctx, &format!("sketch_palette:feature:{key}"), |ui| {
            if let Some(key) = kit::tool_choices(ui, "Tool", "line", &choices) {
                picked.push(key.to_owned());
            }
        });
    }
    assert_eq!(picked, ["arc"]);

    let mut hits = 0;
    click(&ctx, "dialog:list:m6", |ui| hits += usize::from(kit::list_picker(ui, "m6", "M6", false).clicked()));
    click(&ctx, "dialog:list:chip", |ui| hits += usize::from(kit::choice_chip(ui, "chip", "Fine", true).clicked()));
    click(&ctx, "prefs:toolbar_tab:solid", |ui| hits += usize::from(kit::settings_tab_chip(ui, "solid", "Solid", "close", false)));
    assert_eq!(hits, 3);

    // Selecting a chip does not move anything.
    let width = |selected| {
        let mut w = 0.0;
        settle(&ctx, |ui| w = kit::choice_chip(ui, "w", "A longer choice", selected).rect.width());
        w
    };
    assert!((width(false) - width(true)).abs() < 0.01);
}

#[test]
fn a_toggle_icon_is_not_a_tab_stop() {
    let ctx = context();
    let on = Cell::new(false);
    let mut draw = |ui: &mut egui::Ui| {
        let mut value = on.get();
        kit::toggle_icon(ui, "Depth", "Flip", &mut value, "close");
        on.set(value);
    };
    settle(&ctx, &mut draw);
    press(&ctx, Key::Tab, &mut draw);
    press(&ctx, Key::Space, &mut draw);
    assert!(!on.get());
    click(&ctx, "dialog:Depth:Flip", &mut draw);
    assert!(on.get());
}

// ---------------------------------------------------------------------------------------------
// Forms

#[test]
fn rows_publish_their_parts_and_name_their_controls() {
    let ctx = context();
    let mut seen = Vec::new();
    let mut lefts = Vec::new();
    let out = settle(&ctx, |ui| {
        ui.set_width(320.0);
        seen.clear();
        lefts.clear();
        kit::scope(ui, |ui| {
            seen.push(kit::row_label(ui).to_owned());
            for name in ["spec.width", "Angle"] {
                kit::row(ui, name, |ui| {
                    seen.push(kit::row_label(ui).to_owned());
                    lefts.push(ui.cursor().left());
                    kit::named_control(ui, "Inner", |ui| seen.push(kit::row_label(ui).to_owned()));
                });
            }
        });
    });
    assert_eq!(seen, ["", "spec.width", "Inner", "Angle", "Inner"]);
    assert!((lefts[0] - lefts[1]).abs() < 0.5, "one control column: {lefts:?}");
    assert!(painted_text(&out).contains(&"Width".to_owned()));
    for name in ["dialog:row:spec.width", "dialog:label:spec.width", "dialog:control:spec.width", "dialog:row:Angle"] {
        assert!(drawn(name), "{name}: {:?}", names("dialog:"));
    }
    assert!(has("dialog:row:Angle"));
    let row = registry::rect_of("dialog:row:Angle").unwrap();
    let label = rect("dialog:label:Angle");
    let control = rect("dialog:control:Angle");
    assert!(label.right() <= control.left() && row.contains_rect(control.intersect(row)));
}

#[test]
fn a_control_in_a_row_is_published_under_the_rows_label() {
    let ctx = context();
    let mut on = false;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(320.0);
        kit::scope(ui, |ui| {
            kit::row(ui, "Through", |ui| {
                kit::checkbox(ui, "", &mut on);
            });
        });
    };
    click(&ctx, "dialog:Through", &mut draw);
    assert!(rect("dialog:control:Through").contains_rect(registry::rect_of("dialog:widget:Through").unwrap()));
    assert!(on);
}

#[test]
fn a_fixed_label_column_is_never_more_than_most_of_the_row() {
    let ctx = context();
    for (fixed, width) in [(100.0, 400.0), (380.0, 400.0)] {
        let mut left = 0.0;
        settle(&ctx, |ui| {
            ui.set_width(width);
            kit::settings_form(ui, fixed, |ui| {
                kit::row(ui, "L", |ui| left = ui.cursor().left() - ui.max_rect().left());
            });
        });
        let row = registry::rect_of("dialog:row:L").unwrap();
        let control = registry::rect_of("dialog:control:L").unwrap();
        let column = control.left() - row.left();
        assert!(column <= 0.6 * row.width() + 16.0, "{fixed}: column {column} of {}, {left}", row.width());
        assert!(column >= (0.6 * row.width()).min(fixed) - 0.5, "{fixed}: column {column}");
    }
}

#[test]
fn row_kinds_report_edits() {
    let ctx = context();
    // action_row
    let mut hits = 0;
    click(&ctx, "dialog:action:flip", |ui| {
        ui.set_width(300.0);
        kit::scope(ui, |ui| hits += usize::from(kit::action_row(ui, "flip", "Flip direction")));
    });
    assert_eq!(hits, 1);
    // text_row: focus, type, Enter.
    let mut value = String::new();
    let (mut entered, mut changed) = (false, false);
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(300.0);
        kit::scope(ui, |ui| {
            let (e, c) = kit::text_row(ui, "Name", &mut value, "type here");
            entered |= e;
            changed |= c;
        });
    };
    click_rect(&ctx, "dialog:control:Name", &mut draw);
    run(&ctx, 500.0, vec![egui::Event::Text("lid".into())], &mut draw);
    press(&ctx, Key::Enter, &mut draw);
    assert_eq!((value.as_str(), entered, changed), ("lid", true, true));
    // choice_row and value_row, status_line, captions and dividers draw and publish.
    let mut index = 1;
    let out = settle(&ctx, |ui| {
        ui.set_width(300.0);
        kit::scope(ui, |ui| {
            kit::choice_row(ui, "Kind", "kind", &mut index, &["One", "Two"]);
            kit::value_row(ui, "Area", "12 mm²");
            kit::status_line(ui, "spec.on", StatusTone::Warning);
            kit::caption(ui, "Area", "about");
            kit::warning_caption(ui, "Area", "careful");
            kit::divider(ui, "d1");
        });
    });
    let text = painted_text(&out);
    for wanted in ["Two", "12 mm²", "Switched on", "about", "careful"] {
        assert!(text.iter().any(|t| t == wanted), "{wanted}: {text:?}");
    }
    for name in ["dialog:status:spec.on", "dialog:caption:Area", "dialog:divider:d1"] {
        assert!(rect(name).is_positive() || drawn(name), "{name}");
    }
}

#[test]
fn inks_stay_readable() {
    for tokens in [Tokens::light(), Tokens::dark()] {
        let ink = kit::selection_ink(&tokens);
        assert!(ink == tokens.form_primary || ink == tokens.selected_ink);
        let readable = kit::ink_on(&tokens, Color32::BLACK, Color32::WHITE, 4.5);
        assert_eq!(readable, Color32::WHITE);
        let swapped = kit::ink_on(&tokens, Color32::BLACK, Color32::BLACK, 4.5);
        assert!(swapped == tokens.selected_ink || swapped == tokens.form_ink);
    }
}

// ---------------------------------------------------------------------------------------------
// Segmented values

#[test]
fn a_segmented_value_publishes_each_choice_and_reports_the_click() {
    let ctx = context();
    let mut index = 0;
    let mut clicks = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(360.0);
        kit::scope(ui, |ui| {
            kit::row(ui, "Mode", |ui| clicks += usize::from(kit::segmented(ui, &mut index, &["Add", "Cut"], Segments::default())));
        });
    };
    click(&ctx, "dialog:Mode:Cut", &mut draw);
    assert!(has("dialog:Mode") && registry::rect_of("dialog:segments:Mode").is_some(), "{:?}", names("dialog:"));
    let width = |n: &str| registry::rect_of(n).unwrap().width();
    assert!((width("dialog:Mode:Add") - width("dialog:Mode:Cut")).abs() < 0.5, "equal shares");
    assert_eq!((index, clicks), (1, 1));
}

#[test]
fn a_disabled_value_cannot_be_picked_and_extra_targets_are_published() {
    let ctx = context();
    let mut index = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(360.0);
        let config = Segments { disabled_reasons: &[None, Some("no solid")], targets: &["pick:a", "pick:b"], ..Default::default() };
        kit::segmented(ui, &mut index, &["A", "B"], config);
    };
    click(&ctx, "pick:b", &mut draw);
    assert!(has("pick:a"), "{:?}", names(""));
    assert_eq!(index, 0);
}

#[test]
fn words_that_do_not_fit_become_a_dropdown() {
    let ctx = context();
    let mut index = 0;
    let options = ["The first long choice", "The second long choice", "The third long choice"];
    settle(&ctx, |ui| {
        ui.set_width(150.0);
        kit::segmented(ui, &mut index, &options, Segments::default());
    });
    assert!(!names("dialog:").iter().any(|n| n.ends_with("The second long choice")), "{:?}", names("dialog:"));
    // With a reason list the segments stay.
    settle(&ctx, |ui| {
        ui.set_width(150.0);
        kit::segmented(ui, &mut index, &options, Segments { disabled_reasons: &[None, None, None], ..Default::default() });
    });
    assert!(names("dialog:").iter().any(|n| n.ends_with("The second long choice")), "{:?}", names("dialog:"));
}

#[test]
fn icon_segments_publish_row_and_bare_keys() {
    let ctx = context();
    let segments =
        [kit::IconSegment { key: "new", icon: "close", tip: "New body".into() }, kit::IconSegment { key: "join", icon: "close", tip: "Join".into() }];
    let mut index = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(240.0);
        kit::scope(ui, |ui| {
            kit::row(ui, "Operation", |ui| {
                kit::segmented_icons(ui, &mut index, &segments, &[]);
            });
        });
    };
    click(&ctx, "join", &mut draw);
    assert!(has("dialog:Operation:new"), "{:?}", names(""));
    assert_eq!(index, 1);
}

// ---------------------------------------------------------------------------------------------
// Sections

#[test]
fn a_section_folds_remembers_and_shows_its_count() {
    let ctx = context();
    let shown = Cell::new(false);
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(260.0);
        shown.set(kit::section_count(ui, "faces", "spec.on", false, Some(3), |_| ()).is_some());
    };
    settle(&ctx, &mut draw);
    assert!(has("dialog:section:spec.on"), "{:?}", names("dialog:"));
    let heading = registry::rect_of("dialog:section:spec.on").unwrap();
    assert!(heading.contains_rect(rect("dialog:section:spec.on:count")));
    click(&ctx, "dialog:section:spec.on", &mut draw);
    settle(&ctx, &mut draw);
    assert!(shown.get(), "stays open");
    click(&ctx, "dialog:section:spec.on", &mut draw);
    settle(&ctx, &mut draw);
    assert!(!shown.get());
}

#[test]
fn the_default_state_the_keyboard_and_a_method_that_cannot_run() {
    let ctx = context();
    let mut bodies = [false; 3];
    let out = settle(&ctx, |ui| {
        ui.set_width(260.0);
        kit::section_heading(ui, "Heading");
        bodies[0] = kit::section(ui, "open", "Open", true, |_| ()).is_some();
        bodies[1] = kit::editor_section(ui, "closed", "Closed", false, |_| ()).is_some();
        bodies[2] = kit::method_section(ui, "m", "Method", "Offset", Some("needs a face"), |_| ()).is_some();
    });
    assert_eq!(bodies, [true, false, false]);
    assert!(rect("dialog:heading:Heading").is_positive());
    assert!(painted_text(&out).iter().any(|t| t == "needs a face"), "the reason shows even when closed");

    // Tab to the heading and open it from the keyboard.
    let ctx = context();
    let mut open = false;
    let mut draw = |ui: &mut egui::Ui| {
        open = kit::section_method(ui, "k", "Keys", false, "Auto", |_| ()).is_some();
    };
    settle(&ctx, &mut draw);
    press(&ctx, Key::Tab, &mut draw);
    press(&ctx, Key::Enter, &mut draw);
    settle(&ctx, &mut draw);
    assert!(open);
}

#[test]
fn a_search_fold_starts_closed_and_opens_on_click() {
    let ctx = context();
    let shown = Cell::new(false);
    let mut draw = |ui: &mut egui::Ui| {
        shown.set(kit::search_fold(ui, "Shortcuts", 4, |_| ()).is_some());
    };
    settle(&ctx, &mut draw);
    assert!(!shown.get());
    click(&ctx, "prefs:search:shortcuts", &mut draw);
    settle(&ctx, &mut draw);
    assert!(shown.get());
}

// ---------------------------------------------------------------------------------------------
// Settings page

#[test]
fn settings_blocks_keep_two_identical_controls_apart() {
    let ctx = context();
    let values = Cell::new([false, false]);
    let spot = Cell::new(Pos2::ZERO);
    let ids = Cell::new([egui::Id::NULL, egui::Id::NULL]);
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(460.0);
        assert!(!kit::settings_page_active(ui));
        kit::settings_page(ui, |ui| {
            assert!(kit::settings_page_active(ui));
            let mut now = values.get();
            let mut seen = ids.get();
            for (i, name) in ["First", "Second"].into_iter().enumerate() {
                kit::settings_block(ui, name, 120.0, |ui| {
                    assert_eq!(kit::row_label(ui), name);
                    let response = kit::checkbox(ui, "Same words", &mut now[i]);
                    seen[i] = response.id;
                    if i == 1 {
                        spot.set(response.rect.center());
                    }
                });
            }
            values.set(now);
            ids.set(seen);
        });
    };
    settle(&ctx, &mut draw);
    assert!(rect("dialog:row:First").bottom() <= rect("dialog:row:Second").top());
    assert_ne!(ids.get()[0], ids.get()[1]);
    click_at(&ctx, spot.get(), &mut draw);
    assert_eq!(values.get(), [false, true]);
}

#[test]
fn help_chips_badges_and_bindings() {
    let ctx = context();
    click(&ctx, "prefs:help_icon", |ui| {
        kit::help_icon(ui, "What this does");
    });
    settle(&ctx, |ui| {
        kit::help_icon(ui, "What this does");
    });
    assert!(rect("prefs:help_icon:popover").is_positive(), "the popup stays open");

    let mut removed = 0;
    let chip = |ui: &mut egui::Ui, removed: &mut usize| {
        let response = kit::settings_chip(ui, "M6", SettingsChip { remove: Some("Remove M6"), ..Default::default() });
        *removed += usize::from(response.clicked());
    };
    let mut rect = Rect::NOTHING;
    settle(&ctx, |ui| {
        rect = kit::settings_chip(ui, "M6", SettingsChip { remove: Some("Remove M6"), ..Default::default() }).rect;
    });
    click_at(&ctx, rect.center(), |ui| chip(ui, &mut removed));
    assert_eq!(removed, 1, "the response returned is the close button's");

    let out = settle(&ctx, |ui| {
        ui.set_width(420.0);
        kit::settings_state_badge(ui, "Beta", SettingsBadgeTone::Warning);
        kit::settings_change_dot(ui, "changed");
        kit::settings_bindings(ui, &[(&["Ctrl", "K"], "Search commands"), (&["Esc"], "Close")]);
        kit::settings_precision_sample(ui, "0.001 mm");
        kit::settings_row_help(ui, "Units", "How lengths show", |ui| {
            ui.label("mm");
        });
        kit::settings_compound_field(ui, "Size", "width by height", |ui| {
            ui.label("2");
        });
        kit::settings_control_width(ui, 10_000.0, |ui| {
            assert!(ui.max_rect().width() <= 420.5);
        });
    });
    let text = painted_text(&out);
    for wanted in ["Beta", "Ctrl", "K", "Search commands", "Esc", "0.001 mm", "width by height"] {
        assert!(text.iter().any(|t| t == wanted), "{wanted}: {text:?}");
    }
}

#[test]
fn the_profile_button_publishes_its_parts() {
    let ctx = context();
    let mut clicks = 0;
    click_rect(&ctx, "prefs:profile:sidebar_card", |ui| {
        ui.set_width(240.0);
        clicks += usize::from(kit::settings_profile_button(ui, "Profile", "Default", true, "changed").clicked());
    });
    assert_eq!(clicks, 1);
    for part in ["icon", "label", "name", "chevron"] {
        rect(&format!("prefs:profile:{part}"));
    }
    assert!(has("prefs:profile:edited") && drawn("prefs:profile:edited"));
}

// ---------------------------------------------------------------------------------------------
// Text

#[test]
fn text_styles_publish_their_keys_and_cut_what_does_not_fit() {
    let ctx = context();
    let long = "a name much longer than the narrow column it has to live in, to be sure";
    let mut height = Vec::new();
    let out = settle(&ctx, |ui| {
        ui.set_width(160.0);
        height.clear();
        kit::text(ui, "hint", Text::Hint("h"));
        kit::text(ui, "note", Text::Note("n"));
        kit::text(ui, "report", Text::Report("r", false));
        kit::text(ui, "broken", Text::Error("e"));
        kit::text(ui, "head", Text::Heading("t"));
        height.push(kit::text(ui, long, Text::Inline).rect.height());
        height.push(kit::text(ui, long, Text::Cell).rect.height());
        height.push(kit::text(ui, "value", Text::Value("v", true)).rect.height());
        kit::name_cell_with_hint(ui, long, true, "a hint");
    });
    for name in ["dialog:hint:h", "dialog:report:r", "dialog:report:e", "dialog:report:t", "dialog:report:v"] {
        assert!(has(name), "{name}: {:?}", names("dialog:"));
    }
    rect("dialog:note:n");
    assert!(has(&format!("dialog:inline:{long}")) && has(&format!("dialog:cell:{long}")));
    assert!(height.iter().all(|h| *h < 40.0), "single rows: {height:?}");
    let rows: Vec<usize> = flat(&out)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) if t.galley.text() == long => Some(t.galley.rows.len()),
            _ => None,
        })
        .collect();
    assert!(rows.len() >= 3 && rows.iter().all(|r| *r == 1), "{rows:?}");
}

#[test]
fn copy_cell_copies_on_click_and_from_the_keyboard() {
    let ctx = context();
    let mut copied = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(200.0);
        copied += usize::from(kit::copy_cell(ui, "4.25 mm", "Copy distance", true, "Click to copy"));
    };
    let out = click(&ctx, "dialog:cell:4.25 mm", &mut draw);
    let wrote = |out: &egui::FullOutput| out.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "4.25 mm"));
    assert!(wrote(&out));
    press(&ctx, Key::Tab, &mut draw);
    let out = press(&ctx, Key::Enter, &mut draw);
    assert!(wrote(&out));
    assert_eq!(copied, 2);
}

#[test]
fn list_and_summary_rows_and_long_text() {
    let ctx = context();
    let hovered = Cell::new(false);
    let mut removed = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(220.0);
        let response = kit::list_row(ui, "f1", "Face 1");
        removed += usize::from(response.clicked());
        hovered.set(response.hovered());
    };
    settle(&ctx, &mut draw);
    let remove = registry::handle_at("dialog:list:f1:remove").unwrap();
    rect("dialog:list:f1");
    run(&ctx, 500.0, vec![egui::Event::PointerMoved(remove)], &mut draw);
    run(&ctx, 500.0, vec![], &mut draw);
    assert!(hovered.get(), "hovered anywhere on the row");
    click_at(&ctx, remove, &mut draw);
    assert_eq!(removed, 1);

    let mut enabled = false;
    let mut changed = false;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(320.0);
        changed |= kit::summary_row(ui, "Rule", "keeps holes", &mut enabled, 40.0, |ui| {
            ui.label("x");
        });
    };
    let out = settle(&ctx, &mut draw);
    assert!(rect("dialog:inline:Rule").bottom() <= rect("dialog:report:rule_report").top() + 0.5);
    let box_at = flat(&out)
        .iter()
        .find_map(|s| match s {
            Shape::Rect(r) if r.rect.width() < 20.0 && r.rect.width() > 8.0 => Some(r.rect.center()),
            _ => None,
        })
        .expect("a check box");
    click_at(&ctx, box_at, &mut draw);
    assert!(enabled && changed);

    let lines: String = (0..10_000).map(|i| format!("licence line {i}\n")).collect();
    let out = settle(&ctx, |ui| {
        ui.set_width(300.0);
        kit::text_lines(ui, "lic", &lines);
    });
    rect("dialog:lines:lic");
    let rows = painted_text(&out).iter().filter(|t| t.starts_with("licence line")).count();
    assert!((1..60).contains(&rows), "only the rows in view: {rows}");
}

// ---------------------------------------------------------------------------------------------
// Status

#[test]
fn check_markers_and_status_tips() {
    assert_eq!([CheckStatus::Ok, CheckStatus::Warning, CheckStatus::Error].map(CheckStatus::text_marker), ["✓", "!", "×"]);
    let tip = StatusTip { head: "Head".into(), error: Some("Bad".into()), warning: None, tail: "Tail".into() };
    assert_eq!(tip.plain(), "Head\nBad\nTail");
    let only = StatusTip { warning: Some("Warn".into()), ..Default::default() };
    assert_eq!(only.plain(), "Warn");
    assert_eq!(StatusTip::default().plain(), "");
    let ctx = context();
    let out = settle(&ctx, |ui| tip.show(ui));
    let text = painted_text(&out).join("\n");
    assert!(text.contains("Head") && text.contains("Bad") && text.contains("Tail"), "{text}");
}

#[test]
fn progress_steps_and_check_lines_publish_and_survive_bad_fractions() {
    let ctx = context();
    settle(&ctx, |ui| {
        ui.set_width(300.0);
        for (i, f) in [-1.0, 0.5, 2.0, f32::NAN, f32::INFINITY].into_iter().enumerate() {
            kit::progress(ui, &format!("p{i}"), f);
        }
        kit::steps(ui, "exp", &["Read", "Mesh", "Write"], 1, Some("12 of 40"));
        kit::completion_text(ui, "Done", true);
        kit::check_line(ui, "line:a", "Watertight", true);
        kit::check_status_line(ui, "line:b", "Manifold", CheckStatus::Error);
    });
    for name in [
        "dialog:progress:p3",
        "dialog:step:exp:0:done",
        "dialog:step:exp:1:current",
        "dialog:step:exp:2:next",
        "dialog:step_mark:exp:1",
        "line:a",
        "line:b",
    ] {
        rect(name);
    }
}

#[test]
fn a_progress_line_keeps_status_and_cancel_and_cuts_the_name() {
    let ctx = context();
    let mut cancels = 0;
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(300.0);
        let name = "a very long file name that cannot possibly fit beside the rest.step";
        cancels += usize::from(kit::progress_action(ui, "job", name, "40 %", 0.4, "Cancel").clicked());
    };
    click_rect(&ctx, "job:cancel", &mut draw);
    rect("job:name");
    assert_eq!(registry::count_of("job:name:cut"), Some(1.0));
    assert_eq!(cancels, 1);
}

// ---------------------------------------------------------------------------------------------
// Suggestions, reports and name lists

#[test]
fn a_suggestion_popup_publishes_its_rows_and_returns_the_one_clicked() {
    let ctx = context();
    let options: Vec<kit::PopupOption<'_>> = ["width", "wall", "wire"]
        .into_iter()
        .map(|text| kit::PopupOption { text, detail: "a parameter", kind: "length", color: Color32::WHITE })
        .collect();
    let id = egui::Id::unique("sugg");
    let anchor = Rect::from_min_size(pos2(20.0, 20.0), vec2(120.0, 24.0));
    let picked = Cell::new(None);
    let mut draw = |ui: &mut egui::Ui| {
        picked.set(picked.get().or(kit::popup_list(ui.ctx(), id, anchor, Some(0), &options, "Tab to accept")));
    };
    click(&ctx, "dialog:suggestion:1", &mut draw);
    assert_eq!(picked.get(), Some(1));
    settle(&ctx, &mut draw);
    for name in ["dialog:suggestions", "dialog:note:completion_detail", "dialog:note:completion_hint"] {
        rect(name);
    }
    let rows: Vec<Rect> = ctx.data(|d| d.get_temp(id.with("rows"))).expect("row rects for the host");
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.top() >= anchor.bottom()));
    assert!(ctx.memory(|m| m.focused()).is_none(), "never takes keyboard focus");
}

#[test]
fn report_widgets_publish_their_names() {
    let ctx = context();
    let out = settle(&ctx, |ui| {
        ui.set_width(320.0);
        kit::report_list(ui, "problems", 80.0, |ui| {
            ui.label("one");
        });
        kit::report_divider(ui, "problems:d");
        kit::path_chip(ui, "/tmp/part.step", |ui| {
            ui.label("open");
        });
        kit::report_header(ui, "Error", 3, "12:00", "report one", |_| {});
        kit::empty_box(ui, "none", "Nothing yet");
    });
    for name in ["dialog:list:problems", "dialog:list:problems:viewport"] {
        rect(name);
    }
    assert!(has("dialog:cell:report one"), "{:?}", names("dialog:"));
    assert!(registry::count_of("dialog:list:problems:content_width").is_some_and(|w| w > 0.0));
    let text = painted_text(&out);
    assert!(text.iter().any(|t| t.contains("×3")), "{text:?}");
    assert!(text.iter().any(|t| t == "Nothing yet"), "{text:?}");
}

#[test]
fn a_name_list_gives_the_spare_width_to_names_and_cuts_them() {
    let ctx = context();
    let long = "a component with a name far too long for the column it is listed in here";
    let mut widths = Vec::new();
    for _ in 0..3 {
        settle(&ctx, |ui| {
            ui.set_width(320.0);
            widths.clear();
            kit::name_list(ui, "parts", &["Name", "Qty"], "No parts", |list| {
                list.row("a", |row| {
                    widths.push(row.name("Bolt").rect.width());
                    row.cell(|ui| ui.label("4"));
                });
                list.row("b", |row| {
                    row.name(long);
                    row.cell(|ui| ui.label("12"));
                });
            });
        });
    }
    rect("dialog:name:Bolt");
    assert_eq!(registry::count_of("dialog:name:Bolt:cut"), Some(0.0));
    assert_eq!(registry::count_of(&format!("dialog:name:{long}:cut")), Some(1.0));
    let out = settle(&ctx, |ui| {
        kit::name_list(ui, "empty", &["Name"], "No parts", |_| {});
    });
    assert!(painted_text(&out).iter().any(|t| t == "No parts"));
}

// ---------------------------------------------------------------------------------------------
// Shortcuts and the search box

#[test]
fn chord_labels_follow_the_platform() {
    for (chord, mac) in [("Ctrl+S", "Cmd+S"), ("Alt+Shift+K", "Option+Shift+K"), ("Ctrl+Cmd+F", "Ctrl+Cmd+F"), ("F5", "F5")] {
        assert_eq!(kit::chord_label_for_platform(chord, false), chord);
        assert_eq!(kit::chord_label_for_platform(chord, true), mac);
    }
    assert_eq!(kit::chord_label("Ctrl+S"), kit::chord_label_for_platform("Ctrl+S", cfg!(target_os = "macos")));
}

#[test]
fn a_shortcut_takes_exactly_the_width_it_reports() {
    let ctx = context();
    for chord in ["Ctrl+Shift+K", "Ctrl++", "F1", ""] {
        let mut got = (0.0, 0.0);
        let out = settle(&ctx, |ui| {
            ui.horizontal(|ui| {
                let want = kit::shortcut_binding_width(ui, chord, "none");
                got = (want, kit::shortcut_binding(ui, chord, "none", false).rect.width());
            });
        });
        assert!((got.0 - got.1).abs() < 0.5, "{chord}: {got:?}");
        let text = painted_text(&out);
        if chord.is_empty() {
            assert!(text.iter().any(|t| t == "none"), "{text:?}");
        }
        if chord == "Ctrl++" {
            assert!(text.iter().any(|t| t == "+"), "a trailing plus is the plus key: {text:?}");
        }
    }
}

#[test]
fn the_search_box_takes_focus_limits_the_text_and_publishes_its_frame() {
    let ctx = context();
    let mut value = String::new();
    let id = egui::Id::unique("find");
    let mut focused = false;
    let mut draw = |ui: &mut egui::Ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(240.0, 30.0));
        let search = kit::SearchBox::frame(ui, rect, id, 6.0, Some("Search help"), "spec");
        assert!(search.magnifier.is_some());
        focused = search.editor(ui, &mut value, "spec.run", 4, 0.0).has_focus();
    };
    click_rect(&ctx, "spec:search:frame", &mut draw);
    run(&ctx, 500.0, vec![egui::Event::Text("abcdefg".into())], &mut draw);
    assert!(focused);
    assert_eq!(value, "abcd");

    let mut value = "x".to_owned();
    let mut draw = |ui: &mut egui::Ui| {
        ui.set_width(240.0);
        kit::preferences_search_field(ui, egui::Id::unique("prefs-find"), &mut value, "hint", "prefs");
    };
    click(&ctx, "prefs:search:clear", &mut draw);
    assert_eq!(value, "");
}

#[test]
fn the_text_menu_is_closed_until_asked_for() {
    let ctx = context();
    assert!(!kit::text_menu_open(&ctx, egui::Id::unique("field")));
}

// ---------------------------------------------------------------------------------------------
// Hostile sizes

#[test]
fn no_room_and_no_items_never_panic() {
    let ctx = context();
    let mut flag = false;
    let mut index = 9;
    for width in [0.0, 1.0, 5.0] {
        settle(&ctx, |ui| {
            ui.set_width(width);
            kit::checkbox(ui, "x", &mut flag);
            kit::checkbox_grid(ui, &mut [], 0);
            kit::segmented(ui, &mut index, &[], Segments::default());
            kit::segmented(ui, &mut index, &["a", "b"], Segments::default());
            kit::segmented_icons(ui, &mut index, &[], &[]);
            kit::footer(ui, "OK", "Cancel", true, Footer::default());
            kit::progress_action(ui, "k", "n", "s", 0.5, "c");
            kit::steps(ui, "s", &[], 7, None);
            kit::tool_choices(ui, "t", "", &[]);
            kit::settings_bindings(ui, &[]);
            kit::popup_list(ui.ctx(), egui::Id::unique("p"), Rect::ZERO, Some(5), &[], "");
            kit::name_list(ui, "n", &[], "e", |_| {});
            kit::settings_block(ui, "l", f32::NAN, |_| {});
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Benchmark: `cargo test -p torno-ui-kit --test spec_controls -- --ignored --nocapture`

#[test]
#[ignore = "benchmark: prints timings"]
fn bench_controls() {
    let ctx = context();
    let mut checks = [false; 24];
    let mut index = [0usize; 20];
    let labels: Vec<String> = (0..24).map(|i| format!("Option number {i}")).collect();
    let rows: Vec<String> = (0..20).map(|i| format!("Row label {i}")).collect();
    let mut form = |ui: &mut egui::Ui| {
        ui.set_width(380.0);
        kit::scope(ui, |ui| {
            for (row, index) in rows.iter().zip(&mut index) {
                kit::row(ui, row, |ui| {
                    kit::segmented(ui, index, &["New", "Join", "Cut"], Segments::default());
                });
            }
        });
        let mut items: Vec<(&str, &mut bool)> = labels.iter().map(String::as_str).zip(&mut checks).collect();
        kit::checkbox_grid(ui, &mut items, 3);
        kit::footer(ui, "OK", "Cancel", true, Footer::default());
    };
    let measure = |draw: &mut dyn FnMut(&mut egui::Ui)| {
        for _ in 0..20 {
            run(&ctx, 500.0, vec![], &mut *draw);
        }
        let mut times: Vec<f64> = (0..500)
            .map(|_| {
                let start = std::time::Instant::now();
                let out = run(&ctx, 500.0, vec![], &mut *draw);
                let taken = start.elapsed().as_secs_f64() * 1e3;
                std::hint::black_box(out.shapes.len());
                taken
            })
            .collect();
        times.sort_by(f64::total_cmp);
        let shapes = flat(&run(&ctx, 500.0, vec![], &mut *draw)).len();
        (times[250], times[475], shapes)
    };
    let (median, p95, shapes) = measure(&mut form);
    println!("form of 20 segmented rows, 24 checkboxes and a footer: median {median:.3} ms, p95 {p95:.3} ms, {shapes} shapes");
    let lines: String = (0..10_000).map(|i| format!("licence line {i}\n")).collect();
    let (median, p95, shapes) = measure(&mut |ui| {
        ui.set_width(380.0);
        kit::text_lines(ui, "bench", &lines);
    });
    println!("text_lines of 10000 lines: median {median:.3} ms, p95 {p95:.3} ms, {shapes} shapes");
}
