// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared focus and popup tracking for the viewport details card.

use egui::{Context, Id, Rect, Response, Ui};

#[derive(Clone, Default)]
struct Shown {
    fields: Vec<(Id, Rect)>,
    controls: Vec<Id>,
    popups: Vec<Id>,
}

fn key() -> Id {
    Id::unique("details_shown")
}

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|m| m.focused())
}

fn is_in(ctx: &Context, id: Id, rect: Rect) -> bool {
    ctx.read_response(id).is_some_and(|resp| rect.contains(resp.rect.center()))
}

/// Resets tracked details widgets for the current frame.
pub(crate) fn begin(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(key(), Shown::default()));
}

/// Records an interactive control rendered inside the details card.
pub(crate) fn control(ui: &Ui, id: Id) {
    if ui.is_visible() && ui.is_enabled() {
        ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Shown>(key()).controls.push(id));
    }
}

/// Records a dropdown popup triggered from inside the details card.
pub(crate) fn popup(ctx: &Context, button: &Response) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Shown>(key()).popups.push(button.id.with("popup")));
}

/// Records an editable field rendered inside the details card, optionally focusing and scrolling to it.
pub(crate) fn field(ui: &Ui, field: &Response, wanted: bool) {
    if wanted {
        ui.scroll_to_rect(field.rect, None);
    }
    if !ui.is_visible() || !ui.is_enabled() || !ui.is_rect_visible(field.rect) {
        return;
    }
    if wanted {
        field.request_focus();
    }
    let ctx = ui.ctx();
    let editor = focused(ctx).filter(|id| *id != field.id && is_in(ctx, *id, field.rect));
    ctx.data_mut(|d| {
        let shown = d.get_temp_mut_or_default::<Shown>(key());
        shown.fields.push((field.id, field.rect));
        if let Some(editor_id) = editor {
            shown.fields.push((editor_id, field.rect));
        }
    });
}

/// Closes all dropdown popups opened from the details card.
pub fn dismiss_details_popups(ctx: &Context) {
    let popups = ctx.data(|d| d.get_temp::<Shown>(key())).map(|s| s.popups).unwrap_or_default();
    for id in popups {
        egui::Popup::close_id(ctx, id);
    }
}

/// Returns true if keyboard focus currently rests on a details control.
pub fn details_control_owns_focus(ctx: &Context) -> bool {
    let Some(id) = focused(ctx) else {
        return false;
    };
    ctx.data(|d| d.get_temp::<Shown>(key())).is_some_and(|s| s.controls.contains(&id))
}

/// Returns true if keyboard focus currently rests on a details input field (or its inline editor).
pub fn details_field_owns_focus(ctx: &Context) -> bool {
    let Some(id) = focused(ctx) else {
        return false;
    };
    ctx.data(|d| d.get_temp::<Shown>(key())).is_some_and(|s| s.fields.iter().any(|&(field_id, rect)| field_id == id || is_in(ctx, id, rect)))
}

/// Returns true if a details field owns focus or just surrendered it on Escape this frame.
pub fn details_field_owned_escape(ctx: &Context) -> bool {
    if details_field_owns_focus(ctx) {
        return true;
    }
    if focused(ctx).is_some() {
        return false;
    }
    ctx.data(|d| d.get_temp::<Shown>(key())).is_some_and(|s| s.fields.iter().any(|&(id, _)| ctx.memory(|m| m.had_focus_last_frame(id))))
}
