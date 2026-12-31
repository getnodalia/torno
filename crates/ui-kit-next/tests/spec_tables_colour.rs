// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the tables, the TSV of the grid and the colour fields of `torno-ui-kit`
//! through its public API and the widget registry, with hostile input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::float_cmp)]

extern crate torno_ui_kit_next as torno_ui_kit;

use std::cmp::Ordering;

use egui::{Context, Event, Modifiers, Pos2, Rect, pos2, vec2};
use torno_ui_kit::{self as kit, Column, Sort};
use torno_ui_registry as registry;

fn run_sized(ctx: &Context, width: f32, ppp: f32, events: Vec<Event>, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    registry::clear_handles();
    ctx.set_pixels_per_point(ppp);
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0))), events, focused: true, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| kit::scope(ui, &mut draw));
    out.textures_delta.clear();
    out
}

fn run(ctx: &Context, events: Vec<Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    run_sized(ctx, 500.0, 1.0, events, draw)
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

#[test]
fn natural_order_compares_digit_runs_by_value() {
    let sorted = ["Alpha", "alpha", "Beta", "d1", "d2", "d02", "d10", "p100", "p99999999999999999999999", "width", "x", "x1"];
    let mut shuffled: Vec<&str> = sorted.iter().rev().copied().collect();
    shuffled.sort_by(|a, b| kit::natural_cmp(a, b));
    assert_eq!(shuffled, sorted);
    let long = "1".repeat(100_000);
    assert_eq!(kit::natural_cmp(&long, &long), Ordering::Equal);
    assert_eq!(kit::natural_cmp("", ""), Ordering::Equal);
    assert_eq!(kit::natural_cmp("é10", "é9"), Ordering::Greater);

    let mut items = ["b10", "a", "b9"];
    let mut sort = Sort::default();
    sort.apply(&mut items, |s| s);
    assert_eq!(items, ["b10", "a", "b9"]);
    sort = sort.next();
    sort.apply(&mut items, |s| s);
    assert_eq!(items, ["a", "b9", "b10"]);
    sort = sort.next();
    sort.apply(&mut items, |s| s);
    assert_eq!(items, ["b10", "b9", "a"]);
    assert_eq!(sort.next(), Sort::Listed);
}

fn table(ui: &mut egui::Ui, rows: usize, added: &mut bool) {
    let columns = [Column::new("Name", 1.0).flex(), Column::new("Value", 2.0), Column::new("Actions", 0.0).icon_only()];
    kit::table_custom(ui, "spec", &columns, "Nothing here", |ui, table| {
        table.headers(ui, |_, _| false);
        for i in 0..rows {
            let key = format!("k{i}");
            table.row(ui, &key, i == 0, |row| {
                row.cell(|ui| {
                    ui.label(&key);
                });
                row.cell(|ui| {
                    ui.label("v");
                });
                row.cell(|ui| {
                    kit::bin_button(ui, "Delete it");
                });
                row.cell(|ui| {
                    ui.label("one cell too many");
                });
            });
        }
        *added |= table.add_prompt(ui, "Add row", "").clicked();
    });
}

#[test]
fn a_table_publishes_its_names_and_adds_a_row() {
    let ctx = context();
    let mut added = false;
    let mut draw = |ui: &mut egui::Ui| table(ui, 2, &mut added);
    settle(&ctx, &mut draw);
    for name in ["dialog:table:spec:viewport", "dialog:column:spec:Name", "dialog:table:spec:k0", "dialog:table:spec:k1:cell:Value"] {
        assert!(registry::rect_of(name).is_some(), "{name}: {:?}", registry::rects(""));
    }
    assert!(registry::handle_at("dialog:button:Actions:×").is_some());
    click(&ctx, "dialog:table:spec:add", &mut draw);
    assert!(added);
}

#[test]
fn a_table_that_fits_never_scrolls_sideways() {
    let ctx = context();
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        for width in [260.0, 301.0, 333.0, 400.0, 517.0] {
            for _ in 0..3 {
                run_sized(&ctx, width, ppp, vec![], |ui| table(ui, 3, &mut false));
            }
            let view = registry::rect_of("dialog:table:spec:viewport").unwrap();
            let content = registry::count_of("dialog:table:spec:content_width").unwrap();
            assert!(content <= f64::from(view.width()) + 0.01, "{content} in {} at {width} x {ppp}", view.width());
        }
    }
}

#[test]
fn hostile_tables_are_drawn() {
    let ctx = context();
    let long = "w".repeat(10_000);
    for width in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30] {
        settle(&ctx, |ui| {
            let columns = [
                Column::new(&long, width).manual_width(Some(width)).min_content_width(width),
                Column::new("", width).flex(),
                Column::new("", 0.0).icon_only().min_content_width(width),
            ];
            kit::table_custom(ui, "hostile", &columns, "Empty", |ui, table| {
                table.headers(ui, |_, _| false);
                table.skip_rows(ui, 0);
                table.row_visible(ui, "", false, false, |row| {
                    row.cell(|_| {});
                });
            });
            kit::table_custom(ui, "none", &[], "Empty", |ui, table| {
                table.headers(ui, |_, _| false);
                table.row(ui, "r", true, |row| {
                    row.cell(|_| {});
                });
            });
        });
    }
    // More rows than any screen holds are only room.
    settle(&ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            kit::table_custom(ui, "huge", &[Column::new("A", 1.0)], "", |ui, table| table.skip_rows(ui, usize::MAX));
        });
    });
}

#[test]
fn a_dragged_column_width_is_kept_under_its_key() {
    let ctx = context();
    let key = egui::Id::unique("spec-widths");
    let draw = |ui: &mut egui::Ui| {
        let columns = [Column::new("A", 1.0), Column::new("B", 1.0)];
        kit::table_custom(ui, "resize", &columns, "", |ui, table| {
            table.headers_resizable(ui, key, |_, _| false);
        });
    };
    settle(&ctx, draw);
    let grip = registry::handle_at("dialog:column_divider:resize:0").unwrap();
    let before = registry::rect_of("dialog:column:resize:A").unwrap().width();
    run(&ctx, vec![Event::PointerMoved(grip), button(grip, true)], draw);
    let to = pos2(grip.x + 60.0, grip.y);
    run(&ctx, vec![Event::PointerMoved(to)], draw);
    run(&ctx, vec![button(to, false)], draw);
    settle(&ctx, draw);
    let after = registry::rect_of("dialog:column:resize:A").unwrap().width();
    assert!(after > before + 30.0, "{before} to {after}");
    let kept: Option<Vec<Option<f32>>> = ctx.data_mut(|d| d.get_persisted(key));
    assert!(kept.unwrap().first().copied().flatten().is_some());
    // A saved list of nonsense is taken as it can be.
    ctx.data_mut(|d| d.insert_persisted(key, vec![Some(f32::NAN); 1000]));
    settle(&ctx, draw);
    assert!(registry::rect_of("dialog:column:resize:A").unwrap().width().is_finite());
}

#[test]
fn tsv_quotes_what_it_must_and_reads_it_back() {
    let rows = vec![
        vec!["plain".to_owned(), "tab\there".to_owned(), "say \"hi\"".to_owned()],
        vec![String::new(), "two\r\nlines".to_owned(), "é".to_owned()],
    ];
    let text = kit::write_tsv(&rows);
    assert!(text.starts_with("plain\t\"tab\there\"\t\"say \"\"hi\"\"\"\r\n"));
    assert!(!text.ends_with('\n'));
    assert_eq!(kit::read_tsv(&text), rows);
    assert_eq!(kit::read_tsv("a\nb\rc\r\n"), [["a"], ["b"], ["c"]]);
    assert_eq!(kit::read_tsv("a\n\nb"), [["a"], [""], ["b"]]);
    assert_eq!(kit::read_tsv("a\t"), [["a", ""]]);
    assert_eq!(kit::read_tsv("5\" pipe\tx"), [["5\" pipe", "x"]]);
    assert_eq!(kit::read_tsv("\"open\tand\nmore"), [["open\tand\nmore"]]);
    assert!(kit::read_tsv("").is_empty());
    assert!(kit::write_tsv(&[]).is_empty());
}

#[test]
fn tsv_never_reads_more_than_its_limit_of_cells() {
    for huge in ["\t".repeat(1_000_000), "\n".repeat(1_000_000), "a\tb\n".repeat(300_000), "\"".repeat(1_000_001)] {
        let cells: usize = kit::read_tsv(&huge).iter().map(Vec::len).sum();
        assert!(cells <= kit::MAX_PASTE_CELLS, "{cells}");
    }
}

#[test]
fn a_colour_field_opens_a_picker_that_takes_a_hex_code() {
    let ctx = context();
    let mut rgb: [u8; 3] = [10, 20, 30];
    let mut changed = false;
    let mut draw = |ui: &mut egui::Ui| {
        kit::row(ui, "Paint", |ui| changed |= kit::color_field(ui, &mut rgb).changed());
    };
    click(&ctx, "dialog:color:Paint", &mut draw);
    settle(&ctx, &mut draw);
    for name in ["color:popover", "color:sv", "color:hue", "color:copy", "color:format:Hex", "color:recent"] {
        assert!(registry::rect_of(name).is_some(), "{name}: {:?}", registry::rects(""));
    }
    click(&ctx, "color:format:Hex", &mut draw);
    click(&ctx, "color:hex", &mut draw);
    let select_all = |pressed| Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers { ctrl: true, command: true, ..Modifiers::NONE },
    };
    run(&ctx, vec![select_all(true), select_all(false)], &mut draw);
    run(&ctx, vec![Event::Text("#zz".to_owned())], &mut draw);
    run(&ctx, vec![select_all(true), select_all(false)], &mut draw);
    run(&ctx, vec![Event::Text("#c0ffee".to_owned())], &mut draw);
    settle(&ctx, &mut draw);
    assert!(changed);
    assert_eq!(rgb, [0xc0, 0xff, 0xee]);
}

#[test]
fn the_picker_in_place_changes_with_a_click_and_drawing_changes_nothing() {
    let ctx = context();
    let mut rgb: [u8; 3] = [128, 128, 128];
    let mut changed = false;
    let mut draw = |ui: &mut egui::Ui| changed |= kit::color_popover(ui, &mut rgb);
    for _ in 0..3 {
        run(&ctx, vec![], &mut draw);
    }
    let square = registry::rect_of("color:sv").unwrap();
    click_at(&ctx, square.right_top() + vec2(-1.0, 1.0), &mut draw);
    assert!(changed);
    assert_ne!(rgb, [128, 128, 128]);
}

#[test]
fn linear_colour_keeps_every_bit_it_was_given() {
    let ctx = context();
    let mut rgb = [f64::NAN, f64::INFINITY, -4.5];
    let mut fine = [0.123_456_789_012, 2.0, 1e9];
    let bits = |v: [f64; 3]| v.map(f64::to_bits);
    let before = (bits(rgb), bits(fine));
    for maximum in [f64::NAN, -1.0, f64::INFINITY, 1.0] {
        settle(&ctx, |ui| {
            kit::linear_color_field(ui, &mut rgb, maximum);
            kit::linear_color_field(ui, &mut fine, maximum);
        });
    }
    assert_eq!((bits(rgb), bits(fine)), before);
}

#[test]
fn colour_fields_take_hostile_opacity_and_mixed_values() {
    let ctx = context();
    for opacity in [f64::NAN, f64::INFINITY, -3.0, 7.0] {
        let mut rgb = [0, 0, 0];
        let mut value = opacity;
        settle(&ctx, |ui| {
            kit::color_field_with_opacity(ui, &mut rgb, &mut value);
            kit::mixed_color_field(ui, &mut rgb, Some(&mut 0.5), Some("Several"));
            kit::mixed_color_field(ui, &mut rgb, None, None);
        });
        assert_eq!(value.to_bits(), opacity.to_bits());
    }
}
