// SPDX-License-Identifier: MIT OR Apache-2.0
//! What value fields tell the host that moves the keyboard among them.

use egui::{Context, Id};

/// A value box and the number of characters in it.
type Field = (Id, usize);

#[derive(Clone, Default)]
struct Board {
    /// The fields of the collection running now.
    collecting: Option<Vec<Field>>,
    /// The field that last reported focus.
    editor: Option<Id>,
    /// The on-canvas field and the pass it was drawn in.
    canvas: Option<(Field, u64)>,
}

fn id() -> Id {
    Id::unique("torno-kit/value-focus")
}

fn read(ctx: &Context) -> Board {
    ctx.data(|d| d.get_temp(id())).unwrap_or_default()
}

fn write<R>(ctx: &Context, change: impl FnOnce(&mut Board) -> R) -> R {
    ctx.data_mut(|d| change(d.get_temp_mut_or_default::<Board>(id())))
}

/// Runs `draw` and returns its answer with the expression fields drawn while it ran.
pub fn value_fields(ctx: &Context, draw: impl FnOnce() -> bool) -> (bool, Vec<Field>) {
    let outer = write(ctx, |b| b.collecting.replace(Vec::new()));
    let answer = draw();
    let fields = write(ctx, |b| std::mem::replace(&mut b.collecting, outer)).unwrap_or_default();
    (answer, fields)
}

/// The most recent field, while inside [`value_fields`].
pub fn last_value_field(ctx: &Context) -> Option<Id> {
    read(ctx).collecting.and_then(|fields| fields.last().map(|f| f.0))
}

/// Whether the field that last reported focus still has it.
pub fn editor_has_focus(ctx: &Context) -> bool {
    read(ctx).editor.is_some_and(|field| ctx.memory(|m| m.has_focus(field)))
}

/// The on-canvas value field, if it was drawn in this pass.
pub fn canvas_value_focus(ctx: &Context) -> Option<Field> {
    let pass = ctx.cumulative_pass_nr();
    read(ctx).canvas.filter(|(_, at)| *at == pass).map(|(field, _)| field)
}

/// An enabled expression field reports itself; outside a collection nothing is kept of the list.
pub(crate) fn report_field(ctx: &Context, field: Id, chars: usize, focused: bool) {
    write(ctx, |b| {
        if let Some(fields) = &mut b.collecting {
            fields.push((field, chars));
        }
        if focused {
            b.editor = Some(field);
        }
    });
}

pub(crate) fn report_canvas_field(ctx: &Context, field: Id, chars: usize) {
    let pass = ctx.cumulative_pass_nr();
    write(ctx, |b| {
        b.canvas = Some(((field, chars), pass));
        // A box over the canvas holds the keyboard while things are picked, so it is not an
        // editor that takes the picking away.
        if b.editor == Some(field) {
            b.editor = None;
        }
    });
}

/// A focused field that is not one of the value fields.
pub(crate) fn report_editor(ctx: &Context, field: Id) {
    write(ctx, |b| b.editor = Some(field));
}
