//! What a conversation with the assistant is made of. What is said and what the buttons do is up
//! to the caller.
#[cfg(any(not(target_arch = "wasm32"), test))]
mod composer;
#[cfg(any(not(target_arch = "wasm32"), test))]
mod messages;

#[cfg(any(not(target_arch = "wasm32"), test))]
pub use composer::*;
#[cfg(any(not(target_arch = "wasm32"), test))]
pub use messages::*;

use crate::Container;
use egui::{Align2, Color32, FontId, Frame, InnerResponse, Margin, Response, Role, Sense, Ui, WidgetInfo, vec2};
use torno_theme::{TabAccent, Tokens};

/// What something is about, told with a color.
#[derive(Clone, Copy)]
pub enum AssistantTone {
    Neutral,
    Working,
    Success,
    Warning,
    Error,
}

impl AssistantTone {
    fn ink(self) -> Color32 {
        let t = Tokens::get();
        match self {
            Self::Neutral => t.form_dim,
            Self::Working => t.selected_ink,
            Self::Success => t.form_success,
            Self::Warning => t.warning,
            Self::Error => t.form_error,
        }
    }

    fn ground(self) -> Color32 {
        let t = Tokens::get();
        match self {
            Self::Neutral => t.dialog_footer,
            Self::Working => t.accent_soft,
            Self::Success => t.form_success_fill,
            Self::Warning => t.warning.gamma_multiply(0.12),
            Self::Error => t.form_error_fill,
        }
    }
}

/// A state in a word or two.
pub fn assistant_badge(ui: &mut Ui, label: &str, tone: AssistantTone) -> Response {
    chip(ui, label, tone.ink(), tone.ground())
}

/// A fact in a word or two, in the color of the workspace.
pub fn workspace_chip(ui: &mut Ui, label: &str) -> Response {
    let accent = TabAccent::current(ui.ctx());
    chip(ui, label, accent.ink, accent.soft)
}

fn chip(ui: &mut Ui, label: &str, ink: Color32, ground: Color32) -> Response {
    let t = Tokens::get();
    let text = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(t.font_caption), ink);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + t.space_12, t.form_close_size - t.space_4), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_xl, ground);
    ui.painter().galley(Align2::CENTER_CENTER.anchor_size(rect.center(), text.size()).min, text, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), label));
    response
}

/// The title of the conversation, over a line.
pub fn assistant_header<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let air = ((t.form_header_height - t.form_close_size) / 2.0) as i8;
    let margin = Margin { left: t.space_12 as i8, right: t.space_8 as i8, top: air, bottom: air };
    let header = Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_min_size(vec2(ui.available_width().max(0.0), t.form_close_size));
        add(ui)
    });
    let rect = header.response.rect;
    t.secondary_hline(ui.painter(), rect.x_range(), rect.bottom(), t.dialog_rule);
    header
}

/// Something to know before going on, over all the width.
pub fn banner<R>(ui: &mut Ui, tone: AssistantTone, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    wide(ui, Frame::NONE.fill(tone.ground()).corner_radius(t.radius_lg).inner_margin(t.space_10), t.space_8, add)
}

/// A frame as wide as there is room, with `gap` between what is in it.
fn wide<R>(ui: &mut Ui, frame: Frame, gap: f32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    Container::show_backing(ui, frame, |ui| {
        ui.set_min_width(ui.available_width().max(0.0));
        ui.spacing_mut().item_spacing.y = gap;
        add(ui)
    })
}

#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;
