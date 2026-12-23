//! Lists of things known by a name, such as stored files: the name takes the room that the
//! other cells of its row leave.
use crate::metrics::dimension;
use crate::table::{Column, Table, TableRow, table_custom};
use crate::{BackingTooltipExt as _, paint_text};
use egui::{Align, FontId, Layout, Rect, Response, Role, Sense, TextWrapMode, Ui, UiBuilder, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect};

/// More cells than this in a row are ignored.
const MAX_CELLS: usize = 16;
/// The room a cell is laid out in to know its width.
const UNLIMITED: f32 = 4096.0;

/// Shows the rows that `add` gives. The first of `columns` is the name; the others are as wide
/// as their widest cell. That is known once the rows are drawn, so a pass where it changes is
/// thrown away and drawn again.
pub fn name_list(ui: &mut Ui, id: &str, columns: &[&str], empty: &str, add: impl FnOnce(&mut NameList<'_, '_>)) {
    let key = ui.scope_id().with(("name_list", id));
    let known: Vec<f32> = ui.data(|data| data.get_temp(key)).unwrap_or_default();
    let grid: Vec<Column<'_>> = columns
        .iter()
        .take(MAX_CELLS)
        .enumerate()
        .map(|(index, title)| match index {
            0 => Column::new(title, 1.0).flex().min_content_width(Tokens::get().form_label_width),
            _ => Column::new(title, 0.0).min_content_width(known.get(index).copied().unwrap_or_default()),
        })
        .collect();
    let mut needed = vec![0.0; grid.len()];
    table_custom(ui, id, &grid, empty, |ui, table| add(&mut NameList { ui, table, needed: &mut needed }));
    let same = |(now, before): (&f32, &f32)| (now - before).abs() <= 0.5;
    if needed.len() != known.len() || !needed.iter().zip(&known).all(same) {
        ui.data_mut(|data| data.insert_temp(key, needed));
        ui.ctx().request_discard("the cells of a name list changed their width");
    }
}

/// Where [`name_list`] takes its rows.
pub struct NameList<'a, 'b> {
    ui: &'a mut Ui,
    table: &'a mut Table<'b>,
    needed: &'a mut [f32],
}

impl NameList<'_, '_> {
    /// A row, known to tools by `key`. `add` fills its cells from left to right.
    pub fn row(&mut self, key: &str, add: impl FnOnce(&mut NameRow<'_, '_>)) -> Response {
        let needed = &mut *self.needed;
        self.table.row(self.ui, key, false, |row| add(&mut NameRow { row, needed, next: 0 }))
    }
}

/// A row of a [`NameList`].
pub struct NameRow<'a, 'b> {
    row: &'a mut TableRow<'b>,
    needed: &'a mut [f32],
    next: usize,
}

impl NameRow<'_, '_> {
    /// The next cell is this name.
    pub fn name(&mut self, name: &str) -> Response {
        self.cell(|ui| name_text(ui, name))
    }

    /// The next cell is what `add` draws.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let index = self.next;
        self.next += 1;
        if index == 0 {
            return self.row.cell(add);
        }
        let mut width = 0.0;
        let inner = self.row.cell(|ui| {
            // Free of the column's present width, which could only cut it and never let it grow.
            // The cell clips what does not fit until the column has its width.
            let place = ui.max_rect();
            let free = Rect::from_min_size(place.min, vec2(UNLIMITED, place.height()));
            let whole = |ui: &mut Ui| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                let inner = add(ui);
                width = dimension(ui.min_rect().width()).min(UNLIMITED).ceil();
                inner
            };
            ui.scope_builder(UiBuilder::new().max_rect(free).layout(Layout::left_to_right(Align::Center)), whole).inner
        });
        if let Some(needed) = self.needed.get_mut(index) {
            *needed = needed.max(width);
        }
        inner
    }
}

/// A name in one line, with the whole of it as its tooltip when it is cut.
fn name_text(ui: &mut Ui, name: &str) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_label);
    let size = vec2(dimension(ui.available_width()), crate::row_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let whole = ui.painter().layout_no_wrap(name.to_owned(), font.clone(), t.form_ink);
    let cut = whole.size().x > rect.width() || whole.rows.len() > 1;
    paint_text(ui, rect, name, font, t.form_ink, false);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), name));
    let handle = format!("dialog:name:{name}");
    publish_rect(&handle, rect);
    publish_count(&format!("{handle}:cut"), f64::from(u8::from(cut)));
    if cut { response.backing_on_hover_text(name) } else { response }
}
