//! Which of the fields for values has the keyboard, or should have it.
use egui::{Context, Id};

/// A field and the length of its text, to select all of it.
type Field = (Id, usize);

/// Where the fields leave word of themselves.
pub(super) fn drawn_key() -> Id {
    Id::unique("torno_value_fields")
}

pub(super) fn focused_key() -> Id {
    Id::unique("torno_focused_editor")
}

pub(super) fn canvas_key() -> Id {
    Id::unique("torno_canvas_value_focus")
}

/// Runs `draw` and returns its answer with the fields it drew, in order.
pub fn value_fields(ctx: &Context, draw: impl FnOnce() -> bool) -> (bool, Vec<Field>) {
    ctx.data_mut(|data| data.insert_temp(drawn_key(), Vec::<Field>::new()));
    let answer = draw();
    (answer, ctx.data_mut(|data| data.remove_temp(drawn_key())).unwrap_or_default())
}

/// The last field drawn so far inside [`value_fields`].
pub fn last_value_field(ctx: &Context) -> Option<Id> {
    let drawn: Vec<Field> = ctx.data(|data| data.get_temp(drawn_key()))?;
    drawn.last().map(|(id, _)| *id)
}

/// Whether the keyboard is in a field. A form with one that is shows no other as active.
pub fn editor_has_focus(ctx: &Context) -> bool {
    let editor: Option<Id> = ctx.data(|data| data.get_temp(focused_key()));
    editor.is_some() && ctx.memory(|memory| memory.focused()) == editor
}

/// The field over the model that takes the keyboard after a pick, if it was drawn in this pass.
pub fn canvas_value_focus(ctx: &Context) -> Option<Field> {
    let (pass, id, length): (u64, Id, usize) = ctx.data(|data| data.get_temp(canvas_key()))?;
    (pass == ctx.cumulative_pass_nr()).then_some((id, length))
}
