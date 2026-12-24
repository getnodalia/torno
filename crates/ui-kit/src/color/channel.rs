//! One number of a color: its letter over a field, with two buttons to go step by step.
use crate::{BackingTooltipExt as _, dimension, icons};
use egui::{Align2, DragValue, Rect, RichText, Role, Sense, Ui, WidgetInfo, vec2};
use std::time::Duration;
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::tr;

/// How long a button is held until it goes on by itself, and how long each step takes then.
const HOLD: f64 = 0.4;
const STEP: f64 = 0.05;

#[derive(Clone, Copy)]
pub(super) struct Channel {
    /// The letter.
    pub name: &'static str,
    /// The id of its whole name.
    pub meaning: &'static str,
    pub max: f64,
    /// What a button adds.
    pub step: f64,
    /// What a point of a drag adds.
    pub speed: f64,
    pub decimals: usize,
}

impl Channel {
    pub const fn whole(name: &'static str, meaning: &'static str, max: f64) -> Self {
        Self { name, meaning, max, step: 1.0, speed: 0.5, decimals: 0 }
    }

    /// Whether `value` was changed.
    fn show(self, ui: &mut Ui, value: &mut f64) -> bool {
        let t = Tokens::get();
        ui.spacing_mut().item_spacing = vec2(t.space_2, t.space_3);
        let name = tr(self.meaning);
        ui.label(RichText::new(self.name).size(t.font_small).color(t.form_dim)).backing_on_hover_text(name);
        ui.horizontal(|ui| {
            let decimals = self.decimals;
            let field = DragValue::new(value).range(0.0..=self.max).speed(self.speed);
            let field = field.custom_parser(crate::parse_number).custom_formatter(move |value, _| format!("{value:.decimals$}"));
            let width = dimension(ui.available_width() - t.space_14 - t.space_2);
            let field = ui.add_sized(vec2(width, t.control_height), field);
            field.widget_info(|| WidgetInfo { label: Some(name.to_owned()), ..WidgetInfo::drag_value(ui.is_enabled(), *value) });
            publish_target(&format!("color:channel:{}", self.name), field.rect);
            let steps = self.buttons(ui);
            if steps != 0.0 {
                let from = if value.is_finite() { *value } else { 0.0 };
                *value = (from + steps * self.step).clamp(0.0, self.max);
            }
            field.changed() || steps != 0.0
        })
        .inner
    }

    /// The two buttons, one over the other. Gives the steps to take in this frame.
    fn buttons(self, ui: &mut Ui) -> f64 {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(vec2(t.space_14, t.control_height), Sense::hover());
        let (up, down) = rect.split_top_bottom_at_fraction(0.5);
        self.button(ui, up, "up", "color.step_up") - self.button(ui, down, "down", "color.step_down")
    }

    fn button(self, ui: &Ui, rect: Rect, end: &str, label: &str) -> f64 {
        let t = Tokens::get();
        let id = ui.scope_id().with(("channel_step", self.name, end));
        // egui forgets a press that is only a click when it lasts. A drag is held for as long as
        // it takes.
        let response = ui.interact(rect, id, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr(label)));
        publish_target(&format!("color:spin:{}:{end}", self.name), rect);
        let held = response.is_pointer_button_down_on();
        let lit = held || response.hovered();
        if lit {
            ui.painter().rect_filled(rect, t.radius_sm, t.hover);
        }
        let ink = if lit { t.form_ink } else { t.form_dim };
        let icon = Align2::CENTER_CENTER.anchor_size(rect.center(), egui::Vec2::splat(rect.size().min_elem()));
        if end == "up" {
            icons::paint_ink_flipped(ui.painter(), icon, "chevron", ink);
        } else {
            icons::paint_ink(ui.painter(), icon, "chevron", ink);
        }

        let next = id.with("next");
        if !held {
            ui.data_mut(|data| data.remove::<f64>(next));
            return 0.0;
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f64(STEP));
        let now = ui.input(|input| input.time);
        let wait = match ui.data(|data| data.get_temp::<f64>(next)) {
            None => HOLD,
            Some(next) if now >= next => STEP,
            Some(_) => return 0.0,
        };
        ui.data_mut(|data| data.insert_temp(next, now + wait));
        1.0
    }
}

/// Three channels side by side. Whether any of `values` was changed.
pub(super) fn row(ui: &mut Ui, channels: [Channel; 3], values: &mut [f64; 3]) -> bool {
    let mut changed = false;
    ui.columns(3, |columns| {
        for ((ui, channel), value) in columns.iter_mut().zip(channels).zip(values) {
            changed |= channel.show(ui, value);
        }
    });
    changed
}
