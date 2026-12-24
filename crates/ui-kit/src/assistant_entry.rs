//! The assistant's button in the title bar, with a mark that tells how the assistant is.
use crate::icons;
use egui::{Color32, FontId, Pos2, Rect, Response, Shape, Stroke, Ui, Vec2, vec2};
use std::f32::consts::TAU;
use torno_theme::Tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantEntryState {
    Quiet,
    Ready,
    Busy,
    NeedsAuth,
    Stopped,
    /// This many answers are waited for.
    Waiting(usize),
}

/// Draws the button in the place `response` has; what it does is its owner's matter.
pub fn assistant_entry(ui: &Ui, response: &Response, state: AssistantEntryState, open: bool, animate: bool) {
    let t = Tokens::get();
    let place = response.rect;
    let touched = if open { Some(t.app_bar_hover_strong) } else { (response.hovered() || response.has_focus()).then_some(t.app_bar_hover_button) };
    if let Some(fill) = touched {
        ui.painter().rect_filled(place.shrink(t.space_3), t.radius_sm, fill);
    }
    let icon = place.shrink(t.space_6 + 1.0);
    icons::paint_app_bar(ui.painter(), icon, "assistant", 1.0);
    let mark = Mark {
        ui,
        t: &t,
        // The mark stands out from the icon under it by a rim of what is behind both.
        behind: touched.map_or(t.app_bar, |fill| t.app_bar.blend(fill)),
        at: icon.right_top() + vec2(-t.space_2, t.space_3),
    };
    match state {
        AssistantEntryState::Quiet => {}
        AssistantEntryState::Ready => mark.dot(t.agent_ok),
        AssistantEntryState::NeedsAuth => mark.dot(t.warning),
        AssistantEntryState::Stopped => mark.dot(t.error),
        AssistantEntryState::Busy => mark.turning(animate),
        AssistantEntryState::Waiting(count) => mark.count(count),
    }
}

struct Mark<'a> {
    ui: &'a Ui,
    t: &'a Tokens,
    behind: Color32,
    at: Pos2,
}

impl Mark<'_> {
    const RADIUS: f32 = 4.0;
    const RIM: f32 = 1.5;

    fn dot(&self, color: Color32) {
        self.ui.painter().circle(self.at, Self::RADIUS + Self::RIM / 2.0, color, Stroke::new(Self::RIM, self.behind));
    }

    /// Three quarters of a ring that go round while the assistant works.
    fn turning(&self, animate: bool) {
        const POINTS: usize = 20;
        const TURNS_PER_SECOND: f64 = 0.5;
        let turn = if animate {
            self.ui.ctx().request_repaint();
            (self.ui.input(|input| input.time) * TURNS_PER_SECOND).fract() as f32
        } else {
            0.0
        };
        let arc = (0..=POINTS).map(|i| self.at + Vec2::angled((turn + 0.75 * i as f32 / POINTS as f32) * TAU) * Self::RADIUS);
        self.ui.painter().circle_filled(self.at, Self::RADIUS + 2.0, self.behind);
        self.ui.painter().add(Shape::line(arc.collect(), Stroke::new(2.0, self.t.agent_busy)));
    }

    fn count(&self, count: usize) {
        let ink = self.t.app_bar;
        let words = self.ui.painter().layout_no_wrap(count.to_string(), FontId::proportional(self.t.font_badge), ink);
        let height = self.t.space_14;
        let badge = Rect::from_center_size(self.at, vec2((words.size().x + self.t.space_6).max(height), height));
        self.ui.painter().rect_filled(badge.expand(Self::RIM), height / 2.0 + Self::RIM, self.behind);
        self.ui.painter().rect_filled(badge, height / 2.0, self.t.warning);
        self.ui.painter().galley(badge.center() - words.size() / 2.0, words, ink);
    }
}
