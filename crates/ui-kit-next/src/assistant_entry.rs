// SPDX-License-Identifier: MIT OR Apache-2.0
//! Title-bar assistant entry button painting (icon + status dot, spinner arc, or waiting badge).

use std::f32::consts::TAU;

use egui::{FontId, Rect, Response, Shape, Stroke, Ui, Vec2, vec2};
use torno_theme::Tokens;

use crate::icons;

const RADIUS: f32 = 4.0;
const RIM: f32 = 1.5;
const SPINNER_POINTS: usize = 20;
const TURNS_PER_SECOND: f64 = 0.5;

/// Live status indicator painted on the title-bar assistant entry button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantEntryState {
    Quiet,
    Ready,
    Busy,
    NeedsAuth,
    Stopped,
    Waiting(usize),
}

/// Paints the title-bar assistant button face and status overlay into `response.rect`.
pub fn assistant_entry(ui: &Ui, response: &Response, state: AssistantEntryState, open: bool, animate: bool) {
    let t = Tokens::get();
    let painter = ui.painter();
    let place = response.rect;

    let touched = if open {
        Some(t.app_bar_hover_strong)
    } else if response.hovered() || response.has_focus() {
        Some(t.app_bar_hover_button)
    } else {
        None
    };
    if let Some(fill) = touched {
        painter.rect_filled(place.shrink(t.space_3), t.radius_sm, fill);
    }

    let icon = place.shrink(t.space_6 + 1.0);
    icons::paint_app_bar(painter, icon, "assistant", 1.0);

    let behind = touched.map_or(t.app_bar, |fill| t.app_bar.blend(fill));
    let at = icon.right_top() + vec2(-t.space_2, t.space_3);

    match state {
        AssistantEntryState::Quiet => {}
        AssistantEntryState::Ready => {
            painter.circle(at, RADIUS + RIM / 2.0, t.agent_ok, Stroke::new(RIM, behind));
        }
        AssistantEntryState::NeedsAuth => {
            painter.circle(at, RADIUS + RIM / 2.0, t.warning, Stroke::new(RIM, behind));
        }
        AssistantEntryState::Stopped => {
            painter.circle(at, RADIUS + RIM / 2.0, t.error, Stroke::new(RIM, behind));
        }
        AssistantEntryState::Busy => {
            let turn = if animate {
                ui.ctx().request_repaint();
                (ui.input(|i| i.time) * TURNS_PER_SECOND).fract() as f32
            } else {
                0.0
            };
            let arc: Vec<_> =
                (0..=SPINNER_POINTS).map(|step| at + Vec2::angled((turn + 0.75 * step as f32 / SPINNER_POINTS as f32) * TAU) * RADIUS).collect();
            painter.circle_filled(at, RADIUS + 2.0, behind);
            painter.add(Shape::line(arc, Stroke::new(2.0, t.agent_busy)));
        }
        AssistantEntryState::Waiting(count) => {
            let ink = t.app_bar;
            let words = painter.layout_no_wrap(count.to_string(), FontId::proportional(t.font_badge), ink);
            let height = t.space_14;
            let badge = Rect::from_center_size(at, vec2((words.size().x + t.space_6).max(height), height));
            painter.rect_filled(badge.expand(RIM), height / 2.0 + RIM, behind);
            painter.rect_filled(badge, height / 2.0, t.warning);
            painter.galley(badge.center() - words.size() / 2.0, words, ink);
        }
    }
}
