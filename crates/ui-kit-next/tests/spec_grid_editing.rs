// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the data grid of `torno-ui-kit` through its public API: the keys, editing,
//! the clipboard, filling, refusals and hostile data.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

extern crate torno_ui_kit_next as torno_ui_kit;

use std::borrow::Cow;

use egui::{Context, Event, Key, Modifiers, Pos2, Rect, vec2};
use torno_ui_kit::{self as kit, CellKind, Edit, Gesture, Grid, GridColumn, GridOutput, GridSource, RowRef};
use torno_ui_registry as registry;

#[derive(Default)]
struct Sheet {
    rows: Vec<[String; 4]>,
    keys: Vec<String>,
    grows: bool,
    /// Every output that had something to say.
    outputs: Vec<GridOutput>,
    copied: Vec<String>,
}

impl Sheet {
    fn new(count: usize) -> Self {
        let rows = (0..count).map(|i| [format!("name{i}"), format!("{i}"), "false".to_owned(), format!("note{i}")]).collect();
        Self { rows, keys: (0..count).map(|i| format!("r{i}")).collect(), ..Self::default() }
    }

    fn cell(&self, row: usize, col: usize) -> &str {
        &self.rows[row][col]
    }

    fn apply(&mut self, edits: &[Edit]) {
        let mut added = Vec::new();
        for edit in edits {
            let row = match edit.row() {
                RowRef::Existing(key) => self.keys.iter().position(|k| k == key),
                RowRef::New(n) => {
                    while added.len() <= *n {
                        let at = self.rows.len();
                        self.rows.push(Default::default());
                        self.keys.push(format!("r{at}"));
                        added.push(at);
                    }
                    Some(added[*n])
                }
            };
            if let Some(cell) = row.and_then(|row| self.rows.get_mut(row)).and_then(|cells| cells.get_mut(edit.col())) {
                edit.text().clone_into(cell);
            }
        }
    }

    fn edits(&self) -> Vec<Edit> {
        self.outputs.iter().flat_map(|out| out.edits.clone()).collect()
    }

    fn gestures(&self) -> Vec<Gesture> {
        self.outputs.iter().filter_map(|out| out.gesture).collect()
    }
}

impl GridSource for Sheet {
    fn columns(&self) -> Vec<GridColumn> {
        vec![
            GridColumn::new("name", "Name", 1.0, CellKind::Text),
            GridColumn::new("value", "Value", 1.0, CellKind::Number { unit: "mm".to_owned() }),
            GridColumn::new("on", "On", 1.0, CellKind::Check),
            GridColumn::new("note", "Note", 1.0, CellKind::ReadOnly),
        ]
    }

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn row_key(&self, row: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.keys.get(row).map_or("", String::as_str))
    }

    fn text(&self, row: usize, col: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.rows.get(row).and_then(|cells| cells.get(col)).map_or("", String::as_str))
    }

    fn set_cell(&mut self, _row: usize, col: usize, text: &str) -> Result<(), String> {
        if col == 1 && !text.is_empty() && !text.parse::<f64>().is_ok_and(f64::is_finite) {
            return Err("not a number".to_owned());
        }
        Ok(())
    }

    fn add_row(&self) -> Option<Cow<'_, str>> {
        self.grows.then_some(Cow::Borrowed("Add row"))
    }
}

fn frame_with(ctx: &Context, sheet: &mut Sheet, modifiers: Modifiers, events: Vec<Event>) {
    registry::clear_handles();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 600.0))),
        focused: true,
        events: std::iter::once(Event::ModifiersChanged(modifiers)).chain(events).collect(),
        ..Default::default()
    };
    let mut output = GridOutput::default();
    let mut out = ctx.run_ui(input, |ui| {
        kit::scope(ui, |ui| {
            output = Grid::new("g").empty("Nothing").show(ui, sheet);
        });
    });
    out.textures_delta.clear();
    for command in &out.platform_output.commands {
        if let egui::OutputCommand::CopyText(text) = command {
            sheet.copied.push(text.clone());
        }
    }
    sheet.apply(&output.edits);
    if output.gesture.is_some() || output.cancelled.is_some() || output.refused.is_some() || output.notice.is_some() || output.add_row {
        sheet.outputs.push(output);
    }
}

fn frame(ctx: &Context, sheet: &mut Sheet, events: Vec<Event>) {
    frame_with(ctx, sheet, Modifiers::NONE, events);
}

fn context() -> Context {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    frame(&ctx, &mut Sheet::new(0), vec![]);
    kit::type_face::install_weight_families(&ctx);
    frame(&ctx, &mut Sheet::new(0), vec![]);
    ctx
}

fn settle(ctx: &Context, sheet: &mut Sheet) {
    frame(ctx, sheet, vec![]);
    frame(ctx, sheet, vec![]);
}

fn at(name: &str) -> Pos2 {
    registry::rect_of(name).unwrap_or_else(|| panic!("no rect {name}")).center()
}

fn pointer(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers }
}

fn click_with(ctx: &Context, sheet: &mut Sheet, name: &str, modifiers: Modifiers) {
    settle(ctx, sheet);
    let pos = at(name);
    // Well after any earlier click, so that two clicks are never a double click by accident.
    for _ in 0..40 {
        frame(ctx, sheet, vec![]);
    }
    frame_with(ctx, sheet, modifiers, vec![Event::PointerMoved(pos), pointer(pos, true, modifiers)]);
    frame_with(ctx, sheet, modifiers, vec![pointer(pos, false, modifiers)]);
    frame(ctx, sheet, vec![]);
}

fn click(ctx: &Context, sheet: &mut Sheet, name: &str) {
    click_with(ctx, sheet, name, Modifiers::NONE);
}

fn press_with(ctx: &Context, sheet: &mut Sheet, key: Key, modifiers: Modifiers) {
    let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    frame_with(ctx, sheet, modifiers, vec![event(true)]);
    frame_with(ctx, sheet, modifiers, vec![event(false)]);
    frame(ctx, sheet, vec![]);
}

fn press(ctx: &Context, sheet: &mut Sheet, key: Key) {
    press_with(ctx, sheet, key, Modifiers::NONE);
}

fn command() -> Modifiers {
    Modifiers { ctrl: true, command: true, ..Modifiers::NONE }
}

fn type_text(ctx: &Context, sheet: &mut Sheet, text: &str) {
    frame(ctx, sheet, vec![Event::Text(text.to_owned())]);
    frame(ctx, sheet, vec![]);
}

fn send(ctx: &Context, sheet: &mut Sheet, event: Event) {
    frame(ctx, sheet, vec![event]);
    frame(ctx, sheet, vec![]);
}

fn state() -> egui::Id {
    Grid::state_of("g")
}

fn selection(ctx: &Context) -> Option<(usize, usize, usize, usize)> {
    Grid::selection(ctx, state())
}

#[test]
fn keys_move_the_cursor_and_the_range() {
    let ctx = context();
    let mut sheet = Sheet::new(5);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    assert_eq!(selection(&ctx), Some((0, 0, 0, 0)));
    press(&ctx, &mut sheet, Key::ArrowDown);
    press(&ctx, &mut sheet, Key::ArrowRight);
    assert_eq!(selection(&ctx), Some((1, 1, 1, 1)));
    press_with(&ctx, &mut sheet, Key::ArrowDown, Modifiers::SHIFT);
    assert_eq!(selection(&ctx), Some((1, 2, 1, 1)));
    press(&ctx, &mut sheet, Key::Escape);
    assert_eq!(selection(&ctx), Some((2, 2, 1, 1)));
    press_with(&ctx, &mut sheet, Key::ArrowDown, command());
    assert_eq!(selection(&ctx), Some((4, 4, 1, 1)));
    press(&ctx, &mut sheet, Key::End);
    assert_eq!(selection(&ctx), Some((4, 4, 3, 3)));
    press_with(&ctx, &mut sheet, Key::Home, command());
    assert_eq!(selection(&ctx), Some((0, 0, 0, 0)));
    press_with(&ctx, &mut sheet, Key::A, command());
    assert_eq!(selection(&ctx), Some((0, 4, 0, 3)));
    press(&ctx, &mut sheet, Key::Escape);
    // Tab wraps to the next row, Shift+Tab back.
    press_with(&ctx, &mut sheet, Key::Home, command());
    for _ in 0..4 {
        press(&ctx, &mut sheet, Key::Tab);
    }
    assert_eq!(selection(&ctx), Some((1, 1, 0, 0)));
    press_with(&ctx, &mut sheet, Key::Tab, Modifiers::SHIFT);
    assert_eq!(selection(&ctx), Some((0, 0, 3, 3)));
    press(&ctx, &mut sheet, Key::Enter);
    assert_eq!(selection(&ctx), Some((1, 1, 3, 3)));
}

#[test]
fn typing_replaces_and_enter_keeps_and_moves_down() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    type_text(&ctx, &mut sheet, "a");
    assert_eq!(Grid::editing(&ctx, state()), Some(("r0".to_owned(), 0, "a".to_owned())));
    type_text(&ctx, &mut sheet, "bc");
    press(&ctx, &mut sheet, Key::Enter);
    assert_eq!(sheet.cell(0, 0), "abc");
    assert_eq!(sheet.gestures(), vec![Gesture::Commit]);
    assert!(sheet.outputs.iter().all(|out| out.by_key));
    assert_eq!(Grid::editing(&ctx, state()), None);
    assert_eq!(selection(&ctx), Some((1, 1, 0, 0)));
    // The grid still has the keyboard.
    press(&ctx, &mut sheet, Key::ArrowDown);
    assert_eq!(selection(&ctx), Some((2, 2, 0, 0)));
}

#[test]
fn escape_drops_and_tab_keeps_and_moves_on() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    type_text(&ctx, &mut sheet, "zzz");
    press(&ctx, &mut sheet, Key::Escape);
    assert_eq!(sheet.cell(0, 0), "name0");
    assert!(sheet.outputs.iter().any(|out| out.cancelled == Some(("r0".to_owned(), 0))));
    assert_eq!(sheet.gestures(), vec![]);
    type_text(&ctx, &mut sheet, "new");
    press(&ctx, &mut sheet, Key::Tab);
    assert_eq!(sheet.cell(0, 0), "new");
    assert_eq!(selection(&ctx), Some((0, 0, 1, 1)));
}

#[test]
fn f2_edits_the_content_and_unchanged_text_is_no_edit() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    click(&ctx, &mut sheet, "grid:g:r1:name");
    press(&ctx, &mut sheet, Key::F2);
    assert_eq!(Grid::editing(&ctx, state()), Some(("r1".to_owned(), 0, "name1".to_owned())));
    press(&ctx, &mut sheet, Key::Enter);
    assert!(sheet.edits().is_empty());
    assert_eq!(Grid::editing(&ctx, state()), None);
}

#[test]
fn a_refused_value_stays_open_until_it_is_fixed_or_dropped() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    click(&ctx, &mut sheet, "grid:g:r0:value");
    type_text(&ctx, &mut sheet, "nan");
    press(&ctx, &mut sheet, Key::Enter);
    assert!(Grid::editing(&ctx, state()).is_some(), "the refused editor closed");
    assert!(sheet.edits().is_empty());
    assert!(sheet.outputs.iter().any(|out| out.refused.as_deref() == Some("not a number")));
    press(&ctx, &mut sheet, Key::Escape);
    assert_eq!(Grid::editing(&ctx, state()), None);
    assert_eq!(sheet.cell(0, 1), "0");
}

#[test]
fn pressing_another_cell_keeps_the_edit() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    type_text(&ctx, &mut sheet, "kept");
    click(&ctx, &mut sheet, "grid:g:r2:value");
    assert_eq!(sheet.cell(0, 0), "kept");
    assert_eq!(sheet.gestures(), vec![Gesture::Commit]);
    assert!(sheet.outputs.iter().all(|out| !out.by_key));
    assert_eq!(selection(&ctx), Some((2, 2, 1, 1)));
}

#[test]
fn a_double_click_edits_with_all_selected() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    settle(&ctx, &mut sheet);
    let pos = at("grid:g:r0:name");
    for _ in 0..2 {
        frame(&ctx, &mut sheet, vec![Event::PointerMoved(pos), pointer(pos, true, Modifiers::NONE)]);
        frame(&ctx, &mut sheet, vec![pointer(pos, false, Modifiers::NONE)]);
    }
    frame(&ctx, &mut sheet, vec![]);
    assert!(Grid::editing(&ctx, state()).is_some());
    type_text(&ctx, &mut sheet, "x");
    press(&ctx, &mut sheet, Key::Enter);
    assert_eq!(sheet.cell(0, 0), "x");
}

#[test]
fn space_toggles_a_tick_and_a_click_on_it_writes() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    click(&ctx, &mut sheet, "grid:g:r0:on");
    let after_click = sheet.cell(0, 2).to_owned();
    press(&ctx, &mut sheet, Key::Space);
    assert_ne!(sheet.cell(0, 2), after_click);
    assert!(sheet.gestures().iter().all(|gesture| *gesture == Gesture::Commit));
    assert!(matches!(sheet.cell(0, 2), "true" | "false"));
}

#[test]
fn delete_clears_the_range_but_not_what_cannot_be_written() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    click_with(&ctx, &mut sheet, "grid:g:r1:note", Modifiers::SHIFT);
    assert_eq!(selection(&ctx), Some((0, 1, 0, 3)));
    press(&ctx, &mut sheet, Key::Delete);
    assert_eq!(sheet.gestures(), vec![Gesture::Clear]);
    assert_eq!(sheet.edits().len(), 6);
    assert_eq!(sheet.cell(0, 0), "");
    assert_eq!(sheet.cell(1, 1), "");
    assert_eq!(sheet.cell(0, 3), "note0");
    assert_eq!(sheet.cell(2, 0), "name2");
}

#[test]
fn the_clipboard_copies_cuts_and_pastes() {
    let ctx = context();
    let mut sheet = Sheet::new(4);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    press_with(&ctx, &mut sheet, Key::ArrowRight, Modifiers::SHIFT);
    press_with(&ctx, &mut sheet, Key::ArrowDown, Modifiers::SHIFT);
    send(&ctx, &mut sheet, Event::Copy);
    assert_eq!(sheet.copied.last().map(String::as_str), Some("name0\t0\r\nname1\t1"));
    assert!(sheet.edits().is_empty());

    // One value fills the range.
    send(&ctx, &mut sheet, Event::Paste("7".to_owned()));
    assert_eq!(sheet.gestures(), vec![Gesture::Paste]);
    assert_eq!((sheet.cell(0, 0), sheet.cell(1, 1)), ("7", "7"));

    // A block goes from the first cell of the range, and becomes the range.
    press_with(&ctx, &mut sheet, Key::Home, command());
    send(&ctx, &mut sheet, Event::Paste("a\t1\r\nb\t2\r\nc\tbad\r\n".to_owned()));
    assert_eq!((sheet.cell(2, 0), sheet.cell(1, 1), sheet.cell(2, 1)), ("c", "2", "2"));
    assert_eq!(selection(&ctx), Some((0, 2, 0, 1)));
    assert_eq!(sheet.outputs.last().unwrap().refused.as_deref(), Some("not a number"));

    send(&ctx, &mut sheet, Event::Cut);
    assert_eq!(sheet.copied.last().map(String::as_str), Some("a\t1\r\nb\t2\r\nc\t2"));
    assert_eq!(sheet.cell(2, 0), "");
}

#[test]
fn a_paste_past_the_end_is_cut_off_or_adds_rows() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    click(&ctx, &mut sheet, "grid:g:r1:name");
    send(&ctx, &mut sheet, Event::Paste("a\r\nb\r\nc".to_owned()));
    assert_eq!(sheet.rows.len(), 2);
    assert_eq!(sheet.cell(1, 0), "a");
    assert!(sheet.outputs.last().unwrap().notice.is_some());

    let ctx = context();
    let mut sheet = Sheet::new(2);
    sheet.grows = true;
    click(&ctx, &mut sheet, "grid:g:r1:name");
    send(&ctx, &mut sheet, Event::Paste("a\r\nb\r\nc".to_owned()));
    assert_eq!(sheet.rows.len(), 4);
    assert_eq!((sheet.cell(2, 0), sheet.cell(3, 0)), ("b", "c"));
    assert!(sheet.outputs.iter().all(|out| out.notice.is_none()));
}

#[test]
fn a_huge_paste_is_bounded() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    sheet.grows = true;
    click(&ctx, &mut sheet, "grid:g:r0:name");
    send(&ctx, &mut sheet, Event::Paste("x\r\n".repeat(400_000)));
    assert!(sheet.rows.len() <= kit::MAX_PASTE_CELLS);
}

#[test]
fn command_d_fills_down_and_command_enter_writes_the_range() {
    let ctx = context();
    let mut sheet = Sheet::new(4);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    press_with(&ctx, &mut sheet, Key::ArrowDown, Modifiers::SHIFT);
    press_with(&ctx, &mut sheet, Key::ArrowDown, Modifiers::SHIFT);
    press_with(&ctx, &mut sheet, Key::D, command());
    assert_eq!(sheet.gestures(), vec![Gesture::Fill]);
    assert_eq!((sheet.cell(2, 0), sheet.cell(3, 0)), ("name0", "name3"));

    // A range of one row takes the row above.
    press_with(&ctx, &mut sheet, Key::Home, command());
    press_with(&ctx, &mut sheet, Key::ArrowDown, command());
    press_with(&ctx, &mut sheet, Key::D, command());
    assert_eq!(sheet.cell(3, 0), "name0");

    press_with(&ctx, &mut sheet, Key::Home, command());
    press_with(&ctx, &mut sheet, Key::ArrowDown, Modifiers::SHIFT);
    type_text(&ctx, &mut sheet, "all");
    press_with(&ctx, &mut sheet, Key::Enter, command());
    assert_eq!(sheet.gestures().last(), Some(&Gesture::CommitAll));
    assert_eq!((sheet.cell(0, 0), sheet.cell(1, 0)), ("all", "all"));
}

#[test]
fn a_failed_command_reopens_a_commit_by_key() {
    let ctx = context();
    let mut sheet = Sheet::new(2);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    type_text(&ctx, &mut sheet, "taken");
    press(&ctx, &mut sheet, Key::Enter);
    Grid::refuse(&ctx, state(), "the owner said no");
    settle(&ctx, &mut sheet);
    assert_eq!(Grid::editing(&ctx, state()), Some(("r0".to_owned(), 0, "taken".to_owned())));
    press(&ctx, &mut sheet, Key::Escape);
    assert_eq!(Grid::editing(&ctx, state()), None);
}

#[test]
fn select_moves_the_cursor_and_takes_the_keyboard() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    settle(&ctx, &mut sheet);
    Grid::select(&ctx, state(), "r2", 2, 1);
    settle(&ctx, &mut sheet);
    assert_eq!(selection(&ctx), Some((2, 2, 1, 1)));
    press(&ctx, &mut sheet, Key::ArrowUp);
    assert_eq!(selection(&ctx), Some((1, 1, 1, 1)));
    Grid::forget(&ctx, state());
    assert_eq!(selection(&ctx), None);
}

#[test]
fn the_cursor_follows_its_row_and_an_edit_of_a_gone_row_is_dropped() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    click(&ctx, &mut sheet, "grid:g:r2:name");
    sheet.rows.swap(0, 2);
    sheet.keys.swap(0, 2);
    settle(&ctx, &mut sheet);
    assert_eq!(selection(&ctx), Some((0, 0, 0, 0)));
    type_text(&ctx, &mut sheet, "half");
    sheet.rows.remove(0);
    sheet.keys.remove(0);
    settle(&ctx, &mut sheet);
    assert_eq!(Grid::editing(&ctx, state()), None);
    assert!(sheet.edits().is_empty());
}

#[test]
fn an_empty_grid_takes_every_key_and_paste() {
    let ctx = context();
    let mut sheet = Sheet::new(1);
    click(&ctx, &mut sheet, "grid:g:r0:name");
    sheet.rows.clear();
    sheet.keys.clear();
    for key in [Key::ArrowDown, Key::End, Key::Tab, Key::Enter, Key::F2, Key::Space, Key::Delete] {
        press(&ctx, &mut sheet, key);
    }
    press_with(&ctx, &mut sheet, Key::A, command());
    press_with(&ctx, &mut sheet, Key::D, command());
    type_text(&ctx, &mut sheet, "x");
    send(&ctx, &mut sheet, Event::Paste("a\tb".to_owned()));
    send(&ctx, &mut sheet, Event::Cut);
    assert!(sheet.edits().is_empty());
}

#[test]
fn hostile_text_and_keys_of_the_source_are_shown() {
    let ctx = context();
    let mut sheet = Sheet::new(3);
    sheet.rows[0][0] = "é".repeat(100_000);
    sheet.rows[1][1] = "-inf".to_owned();
    sheet.rows[2][2] = "\u{0}\r\n\t".to_owned();
    sheet.keys = vec![String::new(), String::new(), ":::".to_owned()];
    settle(&ctx, &mut sheet);
    assert!(registry::rect_of("grid:g:::::name").is_some());
}

/// A grid with a list cell, a cell edited by one click, rows and columns that can be added.
#[derive(Default)]
struct Parts {
    kind: String,
    name: String,
    edits: Vec<Edit>,
    add_row: bool,
    menus: usize,
}

impl GridSource for Parts {
    fn columns(&self) -> Vec<GridColumn> {
        vec![
            GridColumn::new("kind", "Kind", 1.0, CellKind::Choice(vec!["Bolt".to_owned(), "Nut".to_owned()])),
            GridColumn::new("name", "Name", 1.0, CellKind::Text).edit_on_click(),
        ]
    }

    fn row_count(&self) -> usize {
        1
    }

    fn row_key(&self, _row: usize) -> Cow<'_, str> {
        Cow::Borrowed("only")
    }

    fn text(&self, _row: usize, col: usize) -> Cow<'_, str> {
        Cow::Borrowed(if col == 0 { &self.kind } else { &self.name })
    }

    fn add_row(&self) -> Option<Cow<'_, str>> {
        Some(Cow::Borrowed("Add part"))
    }

    fn can_add_column(&self) -> bool {
        true
    }

    fn add_column(&mut self, ui: &mut egui::Ui) {
        self.menus += 1;
        ui.label("Kinds of column");
    }
}

fn parts_frame(ctx: &Context, parts: &mut Parts, events: Vec<Event>) {
    registry::clear_handles();
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 500.0))), focused: true, events, ..Default::default() };
    let mut output = GridOutput::default();
    let mut out = ctx.run_ui(input, |ui| {
        kit::scope(ui, |ui| {
            output = Grid::new("parts").resizable(egui::Id::unique("parts-widths")).show(ui, parts);
        });
    });
    out.textures_delta.clear();
    for edit in &output.edits {
        let into = if edit.col() == 0 { &mut parts.kind } else { &mut parts.name };
        edit.text().clone_into(into);
    }
    parts.edits.extend(output.edits);
    parts.add_row |= output.add_row;
}

fn parts_click(ctx: &Context, parts: &mut Parts, handle: &str) {
    parts_frame(ctx, parts, vec![]);
    parts_frame(ctx, parts, vec![]);
    let pos = registry::handle_at(handle).unwrap_or_else(|| panic!("no handle {handle}: {:?}", registry::handles("")));
    for _ in 0..40 {
        parts_frame(ctx, parts, vec![]);
    }
    parts_frame(ctx, parts, vec![Event::PointerMoved(pos), pointer(pos, true, Modifiers::NONE)]);
    parts_frame(ctx, parts, vec![pointer(pos, false, Modifiers::NONE)]);
    parts_frame(ctx, parts, vec![]);
    parts_frame(ctx, parts, vec![]);
}

#[test]
fn a_list_cell_writes_at_once_and_one_click_edits_where_asked() {
    let ctx = context();
    let mut parts = Parts { kind: "Bolt".to_owned(), name: "m3".to_owned(), ..Parts::default() };
    parts_click(&ctx, &mut parts, "grid:parts:only:kind");
    parts_click(&ctx, &mut parts, "dialog:Kind:Nut");
    assert_eq!(parts.kind, "Nut");
    assert_eq!(parts.edits.len(), 1);

    parts_click(&ctx, &mut parts, "grid:parts:only:name");
    assert!(Grid::editing(&ctx, Grid::state_of("parts")).is_some(), "one click did not edit");
    parts_frame(&ctx, &mut parts, vec![Event::Text("!".to_owned())]);
    for pressed in [true, false] {
        parts_frame(&ctx, &mut parts, vec![Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
    }
    assert!(parts.name.contains('!') && parts.name.len() == 3, "{}", parts.name);

    parts_click(&ctx, &mut parts, "dialog:table:parts:add");
    assert!(parts.add_row);
    parts_click(&ctx, &mut parts, "dialog:menu:Add Column");
    assert!(parts.menus > 0);
    assert!(registry::handle_at("dialog:column_divider:parts:0").is_some());
}

/// A source that draws its own text cells, as the parameters table does for names.
struct Drawn(Sheet);

impl GridSource for Drawn {
    fn columns(&self) -> Vec<GridColumn> {
        self.0.columns()
    }

    fn row_count(&self) -> usize {
        self.0.row_count()
    }

    fn row_key(&self, row: usize) -> Cow<'_, str> {
        self.0.row_key(row)
    }

    fn text(&self, row: usize, col: usize) -> Cow<'_, str> {
        self.0.text(row, col)
    }

    fn set_cell(&mut self, row: usize, col: usize, text: &str) -> Result<(), String> {
        self.0.set_cell(row, col, text)
    }

    fn draw(&mut self, ui: &mut egui::Ui, row: usize, col: usize) -> Option<egui::Response> {
        if col != 0 {
            return None;
        }
        let words = self.0.cell(row, col).to_owned();
        let response = ui.add(egui::Label::new(words).sense(egui::Sense::click()));
        registry::publish_handle(&format!("drawn:{row}"), response.rect.center());
        Some(response)
    }
}

/// A source may take over how a cell of any typed kind looks, and a double click on what it drew
/// still opens the cell.
#[test]
fn a_cell_the_source_draws_is_still_edited_by_a_double_click() {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut sheet = Drawn(Sheet::new(2));
    let mut output = GridOutput::default();
    let frame = |sheet: &mut Drawn, output: &mut GridOutput, events: Vec<Event>| {
        registry::clear_handles();
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 600.0))), focused: true, events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            kit::scope(ui, |ui| *output = Grid::new("g").show(ui, sheet));
        });
        out.textures_delta.clear();
        sheet.0.apply(&output.edits);
    };
    frame(&mut sheet, &mut output, vec![]);
    kit::type_face::install_weight_families(&ctx);
    for _ in 0..3 {
        frame(&mut sheet, &mut output, vec![]);
    }
    let pos = registry::handle_at("drawn:1").expect("the source draws the name cell");
    for _ in 0..2 {
        frame(&mut sheet, &mut output, vec![Event::PointerMoved(pos), pointer(pos, true, Modifiers::NONE)]);
        frame(&mut sheet, &mut output, vec![pointer(pos, false, Modifiers::NONE)]);
    }
    frame(&mut sheet, &mut output, vec![]);
    frame(&mut sheet, &mut output, vec![Event::Text("renamed".to_owned())]);
    let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    frame(&mut sheet, &mut output, vec![enter(true)]);
    frame(&mut sheet, &mut output, vec![enter(false)]);
    assert_eq!(sheet.0.cell(1, 0), "renamed");
}
