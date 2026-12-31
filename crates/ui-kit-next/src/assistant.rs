// SPDX-License-Identifier: MIT OR Apache-2.0
//! Assistant panel chrome: status badges, workspace chips, headers, banners, composer, and messages.

#[cfg(any(not(target_arch = "wasm32"), test))]
mod composer;
#[cfg(any(not(target_arch = "wasm32"), test))]
mod messages;

use egui::{Align2, Color32, FontId, Frame, InnerResponse, Margin, Response, Role, Sense, Ui, WidgetInfo, vec2};
use torno_theme::{TabAccent, Tokens};

#[cfg(any(not(target_arch = "wasm32"), test))]
pub use composer::{assistant_composer, assistant_composer_footer, assistant_hint_galley, assistant_input_laid_out, assistant_send};
#[cfg(any(not(target_arch = "wasm32"), test))]
pub use messages::{
    AssistantToolState, assistant_actions, assistant_approval, assistant_banner, assistant_bubble, assistant_controls, assistant_empty,
    assistant_prose, assistant_tool_detail, assistant_tool_frame, assistant_tool_row, assistant_tool_status,
};

use crate::Container;

/// Semantic tone for assistant badges and banners.
#[derive(Clone, Copy)]
pub enum AssistantTone {
    Neutral,
    Working,
    Success,
    Warning,
    Error,
}

impl AssistantTone {
    pub(crate) fn ink(self) -> Color32 {
        let t = Tokens::get();
        match self {
            Self::Neutral => t.form_dim,
            Self::Working => t.selected_ink,
            Self::Success => t.form_success,
            Self::Warning => t.warning,
            Self::Error => t.form_error,
        }
    }

    pub(crate) fn ground(self) -> Color32 {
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

pub(crate) fn wide<R>(ui: &mut Ui, frame: Frame, gap: f32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    Container::show_backing(ui, frame, |ui| {
        ui.set_min_width(ui.available_width().max(0.0));
        ui.spacing_mut().item_spacing.y = gap;
        add(ui)
    })
}

fn chip(ui: &mut Ui, label: &str, ink: Color32, ground: Color32) -> Response {
    let t = Tokens::get();
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(t.font_caption), ink);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + t.space_12, t.form_close_size - t.space_4), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_xl, ground);
    let at = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size()).min;
    ui.painter().galley(at, galley, ink);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, label));
    response
}

/// Renders a pill badge colored by `tone`.
pub fn assistant_badge(ui: &mut Ui, label: &str, tone: AssistantTone) -> Response {
    chip(ui, label, tone.ink(), tone.ground())
}

/// Renders a workspace-accented pill chip.
pub fn workspace_chip(ui: &mut Ui, label: &str) -> Response {
    let accent = TabAccent::current(ui.ctx());
    chip(ui, label, accent.ink, accent.soft)
}

/// Renders a standard height assistant header band with bottom hairline divider.
pub fn assistant_header<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    let air = ((t.form_header_height - t.form_close_size) / 2.0) as i8;
    let margin = Margin { left: t.space_12 as i8, right: t.space_8 as i8, top: air, bottom: air };
    let drawn = Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_min_size(vec2(ui.available_width().max(0.0), t.form_close_size));
        add(ui)
    });
    let rect = drawn.response.rect;
    t.secondary_hline(ui.painter(), rect.x_range(), rect.bottom(), t.dialog_rule);
    drawn
}

/// Renders a full-width tone-colored banner card.
pub fn banner<R>(ui: &mut Ui, tone: AssistantTone, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let t = Tokens::get();
    wide(ui, Frame::NONE.fill(tone.ground()).corner_radius(t.radius_lg).inner_margin(t.space_10), t.space_8, add)
}

#[cfg(test)]
mod tests {
    use egui::{CentralPanel, Context, Event, PointerButton, Pos2, RawInput, Rect, vec2};
    use torno_theme::Tokens;

    use super::*;

    fn run_in(width: f32, input: RawInput, add: impl FnMut(&mut Ui)) {
        let ctx = Context::default();
        let mut add = add;
        let mut out = ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width + 40.0, 400.0))), ..input }, |ui| {
            CentralPanel::default().show(ui, |ui| {
                ui.set_width(width);
                add(ui);
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn assistant_bubble_stays_right_aligned_at_narrow_and_wide_widths() {
        for width in [220.0_f32, 280.0, 440.0, 740.0] {
            let mut left = 0.0;
            let mut avail = 0.0;
            let mut rect = Rect::NOTHING;
            run_in(width, RawInput::default(), |ui| {
                left = ui.min_rect().left();
                avail = ui.available_width();
                let bubble = assistant_bubble(ui, |ui| {
                    ui.label("Create a mounting bracket with four M5 holes.");
                });
                rect = bubble.response.rect;
            });
            assert!((rect.right() - (left + avail)).abs() <= 1.0, "width={width} rect={rect:?}");
            assert!(rect.width() <= avail * 0.86 + 1.0, "width={width} rect={rect:?}");
        }
    }

    #[test]
    fn assistant_bubble_stacks_message_and_file_summary_without_squeezing_either() {
        let t = Tokens::get();
        for width in [280.0_f32, 440.0, 740.0] {
            let mut first = Rect::NOTHING;
            let mut second = Rect::NOTHING;
            let mut bubble_rect = Rect::NOTHING;
            run_in(width, RawInput::default(), |ui| {
                let bubble = assistant_bubble(ui, |ui| {
                    first = ui.label("Update the boss wall thickness.").rect;
                    second = ui.label("Attached: housing.step (12 KB)").rect;
                });
                bubble_rect = bubble.response.rect;
            });
            assert!(second.top() >= first.bottom(), "width={width}");
            assert!((second.left() - first.left()).abs() <= 1.0, "width={width}");
            assert!(second.width() > 3.0 * t.control_height, "width={width} second={second:?}");
            assert!(bubble_rect.height() < 4.0 * t.control_height, "width={width} bubble={bubble_rect:?}");
        }
    }

    #[test]
    fn assistant_send_only_activates_when_enabled() {
        for enabled in [false, true] {
            let ctx = Context::default();
            let mut rect = Rect::NOTHING;
            let mut out = ctx.run_ui(RawInput::default(), |ui| {
                CentralPanel::default().show(ui, |ui| {
                    rect = assistant_send(ui, enabled, false, "Send").rect;
                });
            });
            out.textures_delta.clear();
            let mut out = ctx.run_ui(
                RawInput {
                    events: vec![
                        Event::PointerMoved(rect.center()),
                        Event::PointerButton { pos: rect.center(), button: PointerButton::Primary, pressed: true, modifiers: Default::default() },
                    ],
                    ..Default::default()
                },
                |ui| {
                    CentralPanel::default().show(ui, |ui| {
                        assistant_send(ui, enabled, false, "Send");
                    });
                },
            );
            out.textures_delta.clear();
            let mut clicked = false;
            let mut out = ctx.run_ui(
                RawInput {
                    events: vec![
                        Event::PointerMoved(rect.center()),
                        Event::PointerButton { pos: rect.center(), button: PointerButton::Primary, pressed: false, modifiers: Default::default() },
                    ],
                    ..Default::default()
                },
                |ui| {
                    CentralPanel::default().show(ui, |ui| {
                        clicked = assistant_send(ui, enabled, false, "Send").clicked();
                    });
                },
            );
            out.textures_delta.clear();
            assert_eq!(clicked, enabled);
        }
    }

    #[test]
    fn assistant_header_and_badge_share_reference_control_heights() {
        let t = Tokens::get();
        let mut header_h = 0.0;
        let mut badge_h = 0.0;
        run_in(360.0, RawInput::default(), |ui| {
            header_h = assistant_header(ui, |ui| {
                badge_h = assistant_badge(ui, "Ready", AssistantTone::Success).rect.height();
            })
            .response
            .rect
            .height();
        });
        assert!((header_h - t.form_header_height).abs() <= 1.0);
        assert!((badge_h - (t.form_close_size - t.space_4)).abs() <= 1.0);
    }
}
