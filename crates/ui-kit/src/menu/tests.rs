use super::row::one_line;
use super::*;
use crate::Icon;
use crate::test_support::{context, frame, key, pointer};
use egui::{Color32, Event, FontId, Key, Order, RawInput, Rect, Shape, TextureId, pos2};
use std::cell::Cell;

const PICTURE: TextureId = TextureId::User(41);
const LONG: &str = "Portaherramientas_de_torno_version_definitiva_7.torno";

/// Every shape of one pass of `add`.
fn shapes(ctx: &Context, input: RawInput, add: impl FnMut(&mut Ui)) -> Vec<Shape> {
    let mut output = ctx.run_ui(input, add);
    output.textures_delta.clear();
    output.shapes.into_iter().map(|clipped| clipped.shape).collect()
}

fn shows_picture(shapes: &[Shape]) -> bool {
    shapes.iter().any(|shape| matches!(shape, Shape::Mesh(mesh) if mesh.texture_id == PICTURE))
}

#[test]
fn a_row_that_can_be_ticked_keeps_its_picture() {
    let item = Item { icon: ItemIcon::texture(PICTURE), ..Item::action("grid", "Grid", "") };
    for on in [true, false] {
        let drawn = shapes(&context(), RawInput::default(), |ui| {
            MenuItem { checked: Some(on), ..MenuItem::from_item(&item, false) }.show(ui);
        });
        assert!(shows_picture(&drawn), "ticked {on}");
        let ticks = drawn.iter().filter(|shape| matches!(shape, Shape::Path(_))).count();
        assert_eq!(ticks, usize::from(on));
    }
}

#[test]
fn an_items_picture_reads_as_its_name_or_as_nothing() {
    let named = ItemIcon::from("delete");
    assert!(named == "delete" && matches!(named.as_icon(), Icon::Kit("delete")));
    assert_eq!(serde_json::json!(named), "delete");
    for own in [ItemIcon::texture(PICTURE), ItemIcon::paint(|_, _, _| {})] {
        assert_eq!((serde_json::json!(own), own.len()), (serde_json::json!(""), 0));
    }
    let mut called = false;
    let drawn = shapes(&context(), RawInput::default(), |ui| {
        MenuItem::new("own", "Own", ItemIcon::texture(PICTURE).as_icon()).show(ui);
        called = true;
    });
    assert!(called && shows_picture(&drawn));
}

#[test]
fn an_item_is_turned_off_for_a_reason_and_not_back_on() {
    let item = Item::action("a", "A", "");
    assert!(item.enabled && item.clone().off_because(None).enabled);
    let off = item.off_because(Some("No body".to_owned())).on(true);
    assert_eq!((off.enabled, off.tip.as_deref()), (false, Some("No body")));
    assert!(Item::sep().is_sep() && Item::heading("Views").is_heading() && !Item::sep().is_heading());
}

#[test]
fn text_too_long_for_its_line_is_cut_to_its_room() {
    shapes(&context(), RawInput::default(), |ui| {
        let line = |text, room| one_line(ui.painter(), text, FontId::monospace(11.0), Color32::PLACEHOLDER, room);
        let (cut, whole) = (line(LONG, 90.0), line("a.torno", 90.0));
        assert!(cut.elided && cut.size().x <= 90.5 && cut.rows.len() == 1);
        assert!(!whole.elided && whole.size().x < 90.0);
        assert!(line(LONG, -5.0).size().x.is_finite(), "no room at all is not an error");
    });
}

/// Two files can differ past what the row shows of their names.
#[test]
fn a_note_that_was_cut_is_said_whole_on_hover() {
    for (note, said) in [(LONG, true), ("a.torno", false)] {
        let ctx = context();
        ctx.global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
        let mut drawn = Vec::new();
        for pass in 0..5 {
            let events = if pass == 0 { vec![Event::PointerMoved(pos2(100.0, 14.0))] } else { Vec::new() };
            let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 200.0)));
            drawn = shapes(&ctx, RawInput { events, screen_rect, time: Some(f64::from(pass)), ..Default::default() }, |ui| {
                MenuItem { shortcut: note, ..MenuItem::new("part", "Part", "") }.show(ui);
            });
        }
        let tip = ctx.memory(|memory| memory.areas().visible_layer_ids().iter().any(|layer| layer.order == Order::Tooltip));
        let whole = drawn.iter().filter(|shape| matches!(shape, Shape::Text(text) if text.galley.text() == note && !text.galley.elided)).count();
        assert_eq!((tip, whole > 0), (said, true), "{note}");
    }
}

#[test]
fn the_arrow_keys_go_round_the_rows_that_can_be_used() {
    let ctx = context();
    let mut selected = None;
    let mut press = |rows: &[bool], pressed| {
        let mut entered = false;
        shapes(&ctx, RawInput { events: key(pressed), ..Default::default() }, |ui| entered = Menu::navigate(ui.ctx(), rows, &mut selected));
        (selected, entered)
    };
    let rows = [false, true, false, true];
    assert_eq!(press(&rows, Key::ArrowUp), (Some(3), false), "from the end when nothing is selected");
    assert_eq!(press(&rows, Key::ArrowDown), (Some(1), false));
    assert_eq!(press(&rows, Key::ArrowDown), (Some(3), false));
    assert_eq!(press(&rows, Key::ArrowUp), (Some(1), false));
    assert_eq!(press(&rows, Key::Enter), (Some(1), true));
    assert_eq!(press(&[false], Key::ArrowDown), (None, false), "nothing to select");
    assert_eq!(press(&[], Key::ArrowUp), (None, false));
}

#[test]
fn a_flyout_goes_beside_its_row_and_stays_on_the_screen() {
    let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(900.0, 500.0));
    let size = vec2(180.0, 120.0);
    let place = |left: f32, top: f32, leftward| {
        let row = Rect::from_min_size(pos2(left, top), vec2(200.0, 30.0));
        (row, Rect::from_min_size(Menu::flyout_at(screen, row, size, leftward), size))
    };
    let (row, flyout) = place(300.0, 100.0, false);
    assert!(flyout.left() > row.right());
    assert_eq!(flyout.top() + Menu::frame().total_margin().top, row.top(), "the first rows are level");
    let (row, flyout) = place(300.0, 100.0, true);
    assert!(flyout.right() < row.left(), "it follows the flyout before it");
    let (row, flyout) = place(690.0, 100.0, false);
    assert!(flyout.right() < row.left(), "no room at the right");
    let (row, flyout) = place(20.0, 100.0, true);
    assert!(flyout.left() > row.right(), "no room at the left");
    for (left, top) in [(20.0, 480.0), (690.0, -40.0)] {
        assert!(screen.contains_rect(place(left, top, false).1));
    }
}

#[test]
fn only_a_row_that_can_be_used_takes_a_click() {
    for enabled in [true, false] {
        let ctx = context();
        let (at, clicked) = (Cell::new(pos2(0.0, 0.0)), Cell::new(false));
        let mut draw = |ui: &mut Ui| {
            let row = menu_frame(ui, |ui| button_enabled(ui, "Paste", "paste", enabled));
            at.set(row.rect.center());
            clicked.set(clicked.get() | row.clicked());
        };
        frame(&ctx, Vec::new(), &mut draw);
        for down in [true, false] {
            frame(&ctx, pointer(at.get(), down), &mut draw);
        }
        assert_eq!(clicked.get(), enabled);
    }
}

#[test]
fn a_list_longer_than_its_room_runs_from_its_ends() {
    let ctx = context();
    let id = Id::unique("reel");
    let first = Cell::new(0.0);
    let mut draw = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let top = ui.cursor().top();
        scroll_rows(ui, id, 200.0, 900.0, |ui| {
            first.set(ui.cursor().top());
            for row in 0..30 {
                button(ui, &format!("Row {row}"), "");
            }
        });
        assert!(ui.min_rect().bottom() - top <= 201.0, "it keeps to its room");
    };
    frame(&ctx, Vec::new(), &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    let start = first.get();
    let foot = torno_ui_registry::handle_at("menu:scroll_down").expect("a bar at the foot");
    for down in [true, false] {
        frame(&ctx, pointer(foot, down), &mut draw);
    }
    frame(&ctx, Vec::new(), &mut draw);
    assert!(start - first.get() > 80.0, "a click goes on by most of a page: {} from {start}", first.get());
}
