// SPDX-License-Identifier: MIT OR Apache-2.0
//! Session, summary, popup, and focus presentation state for viewport status indicators.

use egui::{Context, Id};

use super::StatusItem;
use crate::details_focus::{details_control_owns_focus, details_field_owns_focus, dismiss_details_popups};

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|m| m.focused())
}

fn surrender_focus(ctx: &Context) {
    if let Some(id) = focused(ctx) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// Persistent UI presentation state shared by viewport status rows, summaries, and details cards.
#[derive(Default)]
pub struct StatusPresentation {
    pub open_key: Option<String>,
    pub focus_field: Option<String>,
    pub selected_record: Option<String>,
    pub live_details: bool,
    session: Option<u64>,
    summary: Vec<String>,
    pub(super) popup: Option<Id>,
    suspended: bool,
    card: Option<(String, u64)>,
    controls: Vec<Id>,
    opener: Option<Id>,
    returning: bool,
}

impl StatusPresentation {
    /// Resets transient popups, cards, and focus when switching to a different document session.
    pub fn reconcile_session(&mut self, ctx: &Context, uid: u64) {
        if let Some(prev) = self.session
            && prev != uid
        {
            dismiss_details_popups(ctx);
            if let Some(popup) = self.popup {
                egui::Popup::close_id(ctx, popup);
            }
            if self.owns_focus(ctx) || details_field_owns_focus(ctx) {
                surrender_focus(ctx);
            }
            *self = Self::default();
        }
        self.session = Some(uid);
    }

    /// Releases stale popups, cards, and focus when the set of summarized status IDs changes.
    pub fn reconcile_summary(&mut self, ctx: &Context, members: Vec<String>) {
        if self.summary != members {
            if self.owns_focus(ctx) {
                surrender_focus(ctx);
            }
            self.drop_details(ctx);
            if let Some(popup) = self.popup {
                egui::Popup::close_id(ctx, popup);
            }
            self.controls.clear();
            self.returning = false;
            self.card = None;
            self.summary = members;
        }
    }

    /// Suspends or resumes summary interaction while another modal or overlay owns the viewport.
    pub fn suspend_summary(&mut self, ctx: &Context, suspended: bool) {
        self.suspended = suspended;
        if suspended {
            if self.live_details {
                dismiss_details_popups(ctx);
            }
            self.release_details_focus(ctx);
            self.focus_field = None;
            self.returning = false;
            if !self.summary.is_empty() {
                if let Some(popup) = self.popup {
                    egui::Popup::close_id(ctx, popup);
                }
                if self.owns_focus(ctx) {
                    surrender_focus(ctx);
                }
                self.controls.clear();
            }
        }
    }

    /// Returns true if keyboard focus currently rests on a status control or open details control.
    pub fn owns_focus(&self, ctx: &Context) -> bool {
        let on_control = focused(ctx).is_some_and(|id| self.controls.contains(&id));
        on_control || (self.open_key.is_some() && details_control_owns_focus(ctx))
    }

    /// Closes the details card and schedules keyboard focus to return to its opener next frame.
    pub fn close_details(&mut self) {
        self.card = None;
        self.focus_field = None;
        self.open_key = None;
        self.returning = true;
    }

    /// Dismisses the details card and its popups immediately without scheduling focus return.
    pub fn drop_details(&mut self, ctx: &Context) {
        dismiss_details_popups(ctx);
        self.release_details_focus(ctx);
        self.open_key = None;
        self.focus_field = None;
    }

    fn release_details_focus(&self, ctx: &Context) {
        if self.open_key.is_some() && (details_field_owns_focus(ctx) || details_control_owns_focus(ctx)) {
            surrender_focus(ctx);
        }
    }

    pub(super) fn suspended(&self) -> bool {
        self.suspended
    }

    pub(super) fn shows(&self, item: &StatusItem) -> bool {
        item.has_key && self.open_key.as_deref() == Some(item.id.as_str())
    }

    pub(super) fn begin(&mut self, items: &[StatusItem]) {
        self.controls.clear();
        if let Some(open) = &self.open_key
            && !items.iter().any(|item| item.has_key && item.id == *open)
        {
            self.open_key = None;
        }
    }

    pub(super) fn owns(&mut self, id: Id) {
        self.controls.push(id);
    }

    pub(super) fn return_to(&mut self, id: Id) {
        self.opener = Some(id);
    }

    pub(super) fn give_back(&mut self, ctx: &Context, control: Id) {
        if self.returning && self.opener == Some(control) && !egui::Popup::is_any_open(ctx) {
            ctx.memory_mut(|m| m.request_focus(control));
            self.returning = false;
        }
    }

    pub(super) fn forget_lost_return(&mut self) {
        if self.returning && self.opener.is_none_or(|id| !self.controls.contains(&id)) {
            self.returning = false;
            self.opener = None;
        }
    }

    pub(super) fn card_opened(&mut self, ctx: &Context, id: &str) -> bool {
        let now = ctx.cumulative_frame_nr();
        match &self.card {
            Some((open_id, frame)) if open_id == id => *frame == now,
            _ => {
                self.card = Some((id.to_owned(), now));
                true
            }
        }
    }

    pub(super) fn card_closed(&mut self) {
        self.card = None;
    }
}
