// SPDX-License-Identifier: MIT OR Apache-2.0
//! Assistant conversation bubbles, prose styling, tool-call status/frames, approvals, and empty states.

use std::f32::consts::TAU;

use egui::{
    Align, CornerRadius, FontId, Frame, InnerResponse, Label, Layout, Margin, Response, RichText, Sense, Shape, Stroke, TextStyle, TextWrapMode, Ui,
    Vec2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::{AssistantTone, banner, wide};
use crate::{Container, checks, icons, type_face};

const MESSAGE_WIDTH: f32 = 0.86;
const EMPTY_COLUMN: f32 = 300.0;
const SPINNER_STEPS: usize = 24;

/// Execution state of an assistant tool call indicator.
#[derive(Clone, Copy)]
pub enum AssistantToolState {
    Pending,
    Running,
    Done,
    Failed,
}

fn prose<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
    ui.visuals_mut().override_text_color = Some(t.form_ink);
    add(ui)
}

/// Renders a padded control strip inside the assistant panel.
pub fn assistant_controls<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    Frame::NONE.inner_margin(Margin::symmetric(t.space_12 as i8, t.space_8 as i8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width().max(0.0));
        add(ui)
    })
}

/// Renders a right-aligned user message bubble capped to 86% of the available width.
pub fn assistant_bubble<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let side = t.space_12;
    let room = ui.available_width().max(0.0);
    let corners = CornerRadius { se: t.radius_sm / 2, ..CornerRadius::same(t.radius_xl) };
    let frame = Frame::NONE.fill(t.accent_soft).corner_radius(corners).inner_margin(Margin::symmetric(side as i8, t.space_8 as i8));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(room * (1.0 - MESSAGE_WIDTH));
        Container::show_backing(ui, frame, |ui| {
            let width = (room * MESSAGE_WIDTH - 2.0 * side).max(0.0);
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = t.space_6;
                prose(ui, add)
            })
            .inner
        })
    })
    .inner
}

/// Scopes body typography and wrapping for assistant prose replies.
pub fn assistant_prose<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(TextStyle::Body, FontId::proportional(t.font_label));
        prose(ui, add)
    })
    .inner
}

/// Renders a circular pending / running / done / failed tool status indicator.
pub fn assistant_tool_status(ui: &mut Ui, state: AssistantToolState) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.space_14), Sense::hover());
    let center = rect.center();
    let radius = rect.width() / 2.0;
    let ring = (radius - t.space_2).max(0.0);
    match state {
        AssistantToolState::Pending => {
            ui.painter().circle_stroke(center, ring, Stroke::new(1.0, t.form_dim));
        }
        AssistantToolState::Running => {
            let turn = (ui.input(|i| i.time) / 2.0).fract() as f32;
            let arc: Vec<_> = (0..=SPINNER_STEPS)
                .map(|step| {
                    let angle = (turn + 0.75 * step as f32 / SPINNER_STEPS as f32) * TAU;
                    center + Vec2::angled(angle) * ring
                })
                .collect();
            ui.painter().add(Shape::line(arc, Stroke::new(t.space_2, t.form_primary)));
            ui.ctx().request_repaint();
        }
        AssistantToolState::Done => {
            ui.painter().circle_filled(center, radius, t.form_success_fill);
            checks::paint_check_glyph(ui.painter(), rect, false, t.form_success);
        }
        AssistantToolState::Failed => {
            ui.painter().circle_filled(center, radius, t.form_error_fill);
            icons::paint_ink(ui.painter(), rect, "close", t.form_error);
        }
    }
    response
}

/// Renders an outer container frame for one or more assistant tool rows.
pub fn assistant_tool_frame<R>(ui: &mut Ui, failed: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let gap = ui.spacing().item_spacing.y;
    let ground = if failed { t.form_error_fill } else { t.dialog_footer };
    wide(ui, Frame::NONE.fill(ground).corner_radius(t.radius_lg).inner_margin(t.space_4), gap, add)
}

/// Renders a single tool-call row inside [`assistant_tool_frame`].
pub fn assistant_tool_row<R>(ui: &mut Ui, failed: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let mut frame = Frame::NONE.corner_radius(t.control_radius);
    if failed {
        frame = frame.fill(t.form_error_fill);
    }
    Container::show_backing(ui, frame, add)
}

/// Renders a detail/code payload box beneath an expanded tool row.
pub fn assistant_tool_detail<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let margin = Margin::symmetric(t.space_8 as i8, t.space_6 as i8);
    Container::show_backing(ui, Frame::NONE.fill(t.control_fill).corner_radius(t.control_radius).inner_margin(margin), add)
}

/// Renders an accent-tinted approval card with shield icon and publishes `assistant:approval`.
pub fn assistant_approval<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let card = wide(ui, Frame::NONE.fill(t.accent_soft).corner_radius(t.radius_xl).inner_margin(t.space_12), t.space_8, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = t.space_8;
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(t.space_16), Sense::hover());
            icons::paint_ink(ui.painter(), icon, "shield", t.selected_ink);
            ui.add(Label::new(RichText::new(title).font(type_face::semibold(t.font_label)).color(t.form_ink)).wrap());
        });
        body(ui)
    });
    publish_rect("assistant:approval", card.response.rect);
    card
}

/// Renders a right-to-left wrapping action bar for assistant approval/message buttons.
pub fn assistant_actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    ui.allocate_ui_with_layout(vec2(ui.available_width(), t.control_height), Layout::right_to_left(Align::Center).with_main_wrap(true), add)
}

/// Renders the centered empty-conversation state with icon disc, heading, description, and actions.
pub fn assistant_empty<R>(ui: &mut Ui, title: &str, body: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let width = ui.available_width().clamp(0.0, EMPTY_COLUMN);
    ui.vertical_centered(|ui| {
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = t.space_8;
        let (disc, _) = ui.allocate_exact_size(Vec2::splat(t.control_height + t.space_16), Sense::hover());
        ui.painter().circle_filled(disc.center(), disc.width() / 2.0, t.accent_soft);
        icons::paint_ink(ui.painter(), disc.shrink(t.space_8), "assistant", t.selected_ink);
        ui.add(Label::new(RichText::new(title).font(type_face::semibold(t.font_heading)).color(t.form_ink)).wrap());
        ui.add(Label::new(RichText::new(body).size(t.font_label).color(t.form_dim)).wrap());
        add(ui)
    })
    .inner
}

/// Renders a full-width tone-colored assistant banner.
pub fn assistant_banner<R>(ui: &mut Ui, tone: AssistantTone, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    banner(ui, tone, add)
}
