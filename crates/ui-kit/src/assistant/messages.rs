//! What is said, what the assistant does and what it asks for.
use super::{AssistantTone, banner, wide};
use crate::{Container, checks, icons, type_face};
use egui::{
    Align, CornerRadius, FontId, Frame, InnerResponse, Label, Layout, Margin, Response, RichText, Sense, Shape, Stroke, TextStyle, TextWrapMode, Ui,
    Vec2, vec2,
};
use std::f32::consts::TAU;
use torno_theme::Tokens;

/// How much of the width a message of the person takes.
const MESSAGE_WIDTH: f32 = 0.86;

/// What is under the header, in line with the messages.
pub fn assistant_controls<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    Frame::NONE.inner_margin(Margin::symmetric(t.space_12 as i8, t.space_8 as i8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width().max(0.0));
        add(ui)
    })
}

/// A message of the person: at the right, with a corner towards who wrote it.
pub fn assistant_bubble<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let side = t.space_12;
    let room = ui.available_width().max(0.0);
    let corners = CornerRadius { se: t.radius_sm / 2, ..CornerRadius::same(t.radius_xl) };
    let frame = Frame::NONE.fill(t.accent_soft).corner_radius(corners).inner_margin(Margin::symmetric(side as i8, t.space_8 as i8));
    let line = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(room * (1.0 - MESSAGE_WIDTH));
        Container::show_backing(ui, frame, |ui| {
            let width = (room * MESSAGE_WIDTH - 2.0 * side).max(0.0);
            let column = ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = t.space_6;
                prose(ui, add)
            });
            column.inner
        })
    });
    line.inner
}

/// What the assistant says, straight on the page.
pub fn assistant_prose<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(TextStyle::Body, FontId::proportional(Tokens::get().font_label));
        prose(ui, add)
    })
    .inner
}

fn prose<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
    ui.visuals_mut().override_text_color = Some(Tokens::get().form_ink);
    add(ui)
}

/// How far a step of the assistant is.
#[derive(Clone, Copy)]
pub enum AssistantToolState {
    Pending,
    Running,
    Done,
    Failed,
}

/// The mark of a step. Its shape tells the state, not only its color.
pub fn assistant_tool_status(ui: &mut Ui, state: AssistantToolState) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.space_14), Sense::hover());
    let (center, radius) = (rect.center(), rect.width() / 2.0);
    let ring = radius - t.space_2;
    match state {
        AssistantToolState::Pending => {
            ui.painter().circle_stroke(center, ring, Stroke::new(1.0, t.form_dim));
        }
        AssistantToolState::Running => {
            // Three quarters of a ring, once around in two seconds.
            let turn = (ui.input(|input| input.time) / 2.0).fract() as f32;
            let arc = (0..=24_u8).map(|step| center + ring * Vec2::angled(TAU * (turn + 0.75 * f32::from(step) / 24.0))).collect();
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

/// Some steps together.
pub fn assistant_tool_frame<R>(ui: &mut Ui, failed: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let gap = ui.spacing().item_spacing.y;
    let ground = if failed { t.form_error_fill } else { t.dialog_footer };
    wide(ui, Frame::NONE.fill(ground).corner_radius(t.radius_lg).inner_margin(t.space_4), gap, add)
}

/// A step. One that failed is seen among the others.
pub fn assistant_tool_row<R>(ui: &mut Ui, failed: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let frame = Frame::NONE.corner_radius(t.control_radius);
    Container::show_backing(ui, if failed { frame.fill(t.form_error_fill) } else { frame }, add)
}

/// What a step was given or gave back.
pub fn assistant_tool_detail<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let margin = Margin::symmetric(t.space_8 as i8, t.space_6 as i8);
    Container::show_backing(ui, Frame::NONE.fill(t.control_fill).corner_radius(t.control_radius).inner_margin(margin), add)
}

/// Something that the person has to allow: what it is, over what there is to know and choose.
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
    torno_ui_registry::publish_rect("assistant:approval", card.response.rect);
    card
}

/// The buttons of a card, from the right, in as many lines as they need.
pub fn assistant_actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let line = vec2(ui.available_width(), Tokens::get().control_height);
    ui.allocate_ui_with_layout(line, Layout::right_to_left(Align::Center).with_main_wrap(true), add)
}

/// A conversation that can't start yet, or has not: what to do, in a narrow column.
pub fn assistant_empty<R>(ui: &mut Ui, title: &str, body: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    const COLUMN: f32 = 300.0;
    let t = Tokens::get();
    let width = ui.available_width().clamp(0.0, COLUMN);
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

/// A notice among the messages.
pub fn assistant_banner<R>(ui: &mut Ui, tone: AssistantTone, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    banner(ui, tone, add)
}
