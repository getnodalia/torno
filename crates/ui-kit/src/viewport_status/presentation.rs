//! What stays from a frame to the next: the card that is open and who has the keyboard.
use super::StatusItem;
use crate::{details_control_owns_focus, details_field_owns_focus, dismiss_details_popups};
use egui::{Context, Id};

#[derive(Default)]
pub struct StatusPresentation {
    /// The item whose card is open.
    pub open_key: Option<String>,
    /// The field of the card that is to take the keyboard.
    pub focus_field: Option<String>,
    /// What is chosen in the card.
    pub selected_record: Option<String>,
    /// Whether the card has fields and not only a legend.
    pub live_details: bool,
    /// The design they are from: another one can have items with the same ids.
    session: Option<u64>,
    /// The items that are in one pill.
    summary: Vec<String>,
    /// The list of that pill.
    pub(super) popup: Option<Id>,
    /// Whether something over the view keeps the list and the card away.
    suspended: bool,
    /// The item of the card that was last drawn, and the frame it opened in.
    card: Option<(String, u64)>,
    /// The controls drawn in this frame.
    controls: Vec<Id>,
    /// The control the card was opened with.
    opener: Option<Id>,
    /// Whether the keyboard has to go back to it.
    returning: bool,
}

impl StatusPresentation {
    /// Starts over when the design is another.
    pub fn reconcile_session(&mut self, ctx: &Context, uid: u64) {
        if self.session.is_some_and(|session| session != uid) {
            dismiss_details_popups(ctx);
            self.close_list(ctx);
            if self.owns_focus(ctx) || details_field_owns_focus(ctx) {
                release_focus(ctx);
            }
            *self = Self::default();
        }
        self.session = Some(uid);
    }

    /// Closes everything when the items that share a pill are others.
    pub fn reconcile_summary(&mut self, ctx: &Context, members: Vec<String>) {
        if self.summary == members {
            return;
        }
        if self.owns_focus(ctx) {
            release_focus(ctx);
        }
        self.drop_details(ctx);
        self.close_list(ctx);
        self.controls.clear();
        (self.returning, self.card) = (false, None);
        self.summary = members;
    }

    /// Keeps the list and the card away while something is over the view. The keyboard does not go
    /// back to the pill: who is over it has it.
    pub fn suspend_summary(&mut self, ctx: &Context, suspended: bool) {
        self.suspended = suspended;
        if !suspended {
            return;
        }
        if self.live_details {
            dismiss_details_popups(ctx);
        }
        self.release_details_focus(ctx);
        (self.focus_field, self.returning) = (None, false);
        if !self.summary.is_empty() {
            self.close_list(ctx);
            if self.owns_focus(ctx) {
                release_focus(ctx);
            }
            self.controls.clear();
        }
    }

    pub(super) fn suspended(&self) -> bool {
        self.suspended
    }

    /// Whether the keyboard is on a pill or on its card.
    pub fn owns_focus(&self, ctx: &Context) -> bool {
        ctx.memory(|memory| memory.focused()).is_some_and(|id| self.controls.contains(&id))
            || (self.open_key.is_some() && details_control_owns_focus(ctx))
    }

    /// Closes the card and gives the keyboard back to what opened it.
    pub fn close_details(&mut self) {
        self.card_closed();
        self.open_key = None;
        self.returning = true;
    }

    /// Closes the card with its menus, and leaves the keyboard to no one.
    pub fn drop_details(&mut self, ctx: &Context) {
        dismiss_details_popups(ctx);
        self.release_details_focus(ctx);
        (self.open_key, self.focus_field) = (None, None);
    }

    fn release_details_focus(&self, ctx: &Context) {
        if self.open_key.is_some() && (details_field_owns_focus(ctx) || details_control_owns_focus(ctx)) {
            release_focus(ctx);
        }
    }

    fn close_list(&mut self, ctx: &Context) {
        if let Some(id) = self.popup.take() {
            egui::Popup::close_id(ctx, id);
        }
    }

    /// Starts a frame that shows `items`.
    pub(super) fn begin(&mut self, items: &[StatusItem]) {
        self.controls.clear();
        if !items.iter().any(|item| item.has_key && self.shows(item)) {
            self.open_key = None;
        }
    }

    pub(super) fn owns(&mut self, control: Id) {
        self.controls.push(control);
    }

    pub(super) fn shows(&self, item: &StatusItem) -> bool {
        self.open_key.as_ref() == Some(&item.id)
    }

    pub(super) fn return_to(&mut self, control: Id) {
        self.opener = Some(control);
    }

    /// Gives the keyboard back to `control` if it opened the card that was closed.
    pub(super) fn give_back(&mut self, ctx: &Context, control: Id) {
        if self.returning && self.opener == Some(control) && !egui::Popup::is_any_open(ctx) {
            ctx.memory_mut(|memory| memory.request_focus(control));
            self.returning = false;
        }
    }

    /// What opened the card can be gone with its item.
    pub(super) fn forget_lost_return(&mut self) {
        if self.returning && self.opener.is_none_or(|id| !self.controls.contains(&id)) {
            (self.returning, self.opener) = (false, None);
        }
    }

    /// Notes that the card of `id` is drawn. Tells whether it opened in this frame.
    pub(super) fn card_opened(&mut self, ctx: &Context, id: &str) -> bool {
        let now = ctx.cumulative_frame_nr();
        match &self.card {
            Some((item, opened)) if item == id => *opened == now,
            _ => {
                self.card = Some((id.to_owned(), now));
                true
            }
        }
    }

    pub(super) fn card_closed(&mut self) {
        (self.card, self.focus_field) = (None, None);
    }
}

fn release_focus(ctx: &Context) {
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
}
