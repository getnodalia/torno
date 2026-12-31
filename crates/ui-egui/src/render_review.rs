// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modal review-and-apply composition used before replacing saved render workspace settings.

use egui::{Context, Frame, Id, Margin, Ui};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::tr;

use crate::confirm::Confirm;
use crate::ui_kit::{Action, Container, FinishKind, Sphere, Text, checkbox, list_frame, sphere_thumbnail, text};

const PREVIEW_DIAMETER: f32 = 40.0;

/// Data and labels for a confirmation dialog that reviews what an apply action replaces and preserves.
pub struct ReviewAndApply<'a> {
    pub title: &'a str,
    pub name: &'a str,
    pub subtitle: &'a str,
    pub replaces_label: &'a str,
    pub replaces: &'a str,
    pub kept_label: &'a str,
    pub kept: &'a str,
    pub acknowledgement: &'a str,
    pub acknowledge_handle: &'a str,
    pub apply: &'a str,
    pub secondary: Option<&'a str>,
    pub notice: Option<&'a str>,
}

impl ReviewAndApply<'_> {
    /// Presents the review dialog and returns `(closed, action)` from the confirm host.
    pub fn show(&self, ctx: &Context, valid: bool, acknowledged: &mut bool, content: impl FnOnce(&mut Ui)) -> (bool, Action) {
        Confirm::new(Id::unique("render_review_apply"), "inspect", self.title)
            .actions(self.apply, tr("ui.cancel"), self.secondary)
            .secondary_left()
            .show(ctx, valid && *acknowledged, |ui| self.content(ui, acknowledged, content))
    }

    /// Renders the structured review body inside `ui` (summary card, optional notice, custom
    /// controls, replaces/kept impact rows, and acknowledgement toggle).
    pub fn content(&self, ui: &mut Ui, acknowledged: &mut bool, content: impl FnOnce(&mut Ui)) {
        let t = Tokens::get();

        list_frame(ui, "review:card", |ui| {
            ui.horizontal(|ui| {
                let sample = Sphere { color: t.body, kind: FinishKind::Satin, opacity: None };
                let _ = sphere_thumbnail(ui, "review:sphere", sample, PREVIEW_DIAMETER);
                ui.vertical(|ui| {
                    text(ui, self.name, Text::Heading("review:name"));
                    text(ui, self.subtitle, Text::Note("review:subtitle"));
                });
            });
        });

        if let Some(notice) = self.notice {
            let banner_frame = Frame::NONE.fill(t.accent_soft).corner_radius(t.control_radius).inner_margin(Margin::same(t.space_8 as i8));
            Container::show_backing(ui, banner_frame, |ui| {
                text(ui, notice, Text::Note("review:physical"));
            });
        }

        content(ui);

        let label_column_width = t.space_16 * 4.0;
        for (label, value, key) in [(self.replaces_label, self.replaces, "review:replaces"), (self.kept_label, self.kept, "review:kept")] {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(label_column_width);
                    text(ui, label, Text::Inline);
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    text(ui, value, Text::Note(key));
                });
            });
        }

        let ack = checkbox(ui, self.acknowledgement, acknowledged);
        publish_target(self.acknowledge_handle, ack.rect);
    }
}
