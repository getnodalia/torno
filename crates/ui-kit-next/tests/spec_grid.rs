// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box benchmark of the data grid of `torno-ui-kit` through its public API, and the one
//! property it rests on: only the rows in view are built.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_grid.rs: the same tests against the new crate, under the
// name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;
use std::borrow::Cow;

use egui::{Context, Pos2, Rect, pos2, vec2};
use torno_ui_kit::{self as kit, CellKind, Grid, GridColumn, GridSource};
use torno_ui_registry as registry;

struct Sheet {
    rows: Vec<[String; 4]>,
    keys: Vec<String>,
    drawn: usize,
}

impl Sheet {
    fn new(count: usize) -> Self {
        let rows = (0..count).map(|i| [format!("name{i}"), format!("{i} mm"), format!("width / {i}"), format!("note{i}")]).collect();
        Self { rows, keys: (0..count).map(|i| format!("r{i}")).collect(), drawn: 0 }
    }
}

impl GridSource for Sheet {
    fn columns(&self) -> Vec<GridColumn> {
        vec![
            GridColumn::new("name", "Name", 1.0, CellKind::Text),
            GridColumn::new("value", "Value", 1.0, CellKind::Number { unit: "mm".to_owned() }),
            GridColumn::new("expression", "Expression", 1.0, CellKind::Expression).flex(),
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

    fn drawn(&mut self, _ui: &egui::Ui, _row: usize, _col: usize, _response: &egui::Response, _editing: bool) {
        self.drawn += 1;
    }
}

const HEIGHT: f32 = 600.0;

fn frame(ctx: &Context, sheet: &mut Sheet) -> egui::FullOutput {
    registry::clear_handles();
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, HEIGHT))), focused: true, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            kit::scope(ui, |ui| {
                Grid::new("bench").show(ui, sheet);
            });
        });
    });
    out.textures_delta.clear();
    out
}

fn context() -> Context {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    frame(&ctx, &mut Sheet::new(0));
    kit::type_face::install_weight_families(&ctx);
    frame(&ctx, &mut Sheet::new(0));
    ctx
}

#[test]
fn only_the_rows_in_view_are_built() {
    let ctx = context();
    let mut sheet = Sheet::new(10_000);
    frame(&ctx, &mut sheet);
    sheet.drawn = 0;
    frame(&ctx, &mut sheet);
    let rows_in_view = (HEIGHT / kit::table_row_height()).ceil() as usize + 1;
    assert!(sheet.drawn >= 4 && sheet.drawn <= rows_in_view * 4, "{} cells for about {rows_in_view} rows", sheet.drawn);
    assert!(registry::rect_of("grid:bench:r0:value").is_some());
    assert!(registry::rect_of("grid:bench:r9999:value").is_none());
    assert!(registry::handle_at("grid:bench:r0:value").is_some());
    assert!(registry::rect_of("dialog:table:bench:r0:cell:Value").is_some());
    let cell = registry::rect_of("grid:bench:r0:name").unwrap();
    assert!(cell.contains(pos2(cell.left() + 1.0, cell.center().y)));
}

#[test]
#[ignore = "benchmark: prints timings"]
fn bench_grid() {
    for count in [100, 10_000, 100_000] {
        let ctx = context();
        let mut sheet = Sheet::new(count);
        for _ in 0..20 {
            frame(&ctx, &mut sheet);
        }
        let mut times: Vec<f64> = (0..500)
            .map(|_| {
                let start = std::time::Instant::now();
                let out = frame(&ctx, &mut sheet);
                let taken = start.elapsed().as_secs_f64() * 1e3;
                std::hint::black_box(out.shapes.len());
                taken
            })
            .collect();
        times.sort_by(f64::total_cmp);
        sheet.drawn = 0;
        let shapes = frame(&ctx, &mut sheet).shapes.len();
        println!(
            "grid of {count} rows by 4 in 700x600: median {:.3} ms, p95 {:.3} ms, {} cells built, {shapes} shapes",
            times[250], times[475], sheet.drawn
        );
    }
}
