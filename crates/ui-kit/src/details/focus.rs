//! Which of what the details show has the keyboard, for who shares Escape and the focus with
//! them. It is noted as they are drawn and asked for in the next frame, before they are again.
use egui::{Context, Id, Popup, Rect, Response, Ui};

#[derive(Clone, Default)]
struct Shown {
    fields: Vec<(Id, Rect)>,
    controls: Vec<Id>,
    popups: Vec<Id>,
}

fn key() -> Id {
    Id::unique("details_shown")
}

fn shown(ctx: &Context) -> Shown {
    ctx.data(|data| data.get_temp(key())).unwrap_or_default()
}

fn note(ctx: &Context, add: impl FnOnce(&mut Shown)) {
    ctx.data_mut(|data| add(data.get_temp_mut_or_default(key())));
}

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|memory| memory.focused())
}

/// Forgets the last frame.
pub(super) fn begin(ctx: &Context) {
    note(ctx, |shown| *shown = Shown::default());
}

/// Notes a button or a choice.
pub(super) fn control(ui: &Ui, id: Id) {
    if ui.is_visible() && ui.is_enabled() {
        note(ui.ctx(), |shown| shown.controls.push(id));
    }
}

/// Notes the list that `button` opens.
pub(super) fn popup(ctx: &Context, button: &Response) {
    note(ctx, |shown| shown.popups.push(button.id.with("popup")));
}

/// Notes a field, and gives it the keyboard if `wanted`.
pub(super) fn field(ui: &Ui, field: &Response, wanted: bool) {
    if wanted {
        ui.scroll_to_rect(field.rect, None);
    }
    if !ui.is_visible() || !ui.is_enabled() || !ui.is_rect_visible(field.rect) {
        return;
    }
    if wanted {
        field.request_focus();
    }
    // The text of a number is a widget of its own while it is typed.
    let editor = focused(ui.ctx()).filter(|id| *id != field.id && is_in(ui.ctx(), *id, field.rect));
    note(ui.ctx(), |shown| shown.fields.extend([Some(field.id), editor].into_iter().flatten().map(|id| (id, field.rect))));
}

fn is_in(ctx: &Context, id: Id, rect: Rect) -> bool {
    ctx.read_response(id).is_some_and(|response| rect.contains(response.rect.center()))
}

/// Closes the lists of the details that are open.
pub fn dismiss_details_popups(ctx: &Context) {
    for popup in shown(ctx).popups {
        Popup::close_id(ctx, popup);
    }
}

/// Whether the keyboard is on a button of the details.
pub fn details_control_owns_focus(ctx: &Context) -> bool {
    focused(ctx).is_some_and(|id| shown(ctx).controls.contains(&id))
}

/// Whether the keyboard is on a field of the details.
pub fn details_field_owns_focus(ctx: &Context) -> bool {
    focused(ctx).is_some_and(|id| shown(ctx).fields.iter().any(|(field, rect)| *field == id || is_in(ctx, id, *rect)))
}

/// Whether an Escape in this frame is for a field of the details. It has already lost the
/// keyboard with it by the time anyone asks.
pub fn details_field_owned_escape(ctx: &Context) -> bool {
    details_field_owns_focus(ctx)
        || (focused(ctx).is_none() && shown(ctx).fields.iter().any(|(id, _)| ctx.memory(|memory| memory.had_focus_last_frame(*id))))
}
