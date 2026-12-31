// SPDX-License-Identifier: MIT OR Apache-2.0
//! Command cards, docked/floating palettes, modal/modeless windows, headings, and paged sidebars.

mod feature;
mod heading;
mod pages;
mod window;

use std::time::Duration;

use egui::scroll_area::{ScrollAreaOutput, ScrollBarVisibility};
use egui::{Align, Color32, Context, Id, InnerResponse, Layout, Painter, Rect, ScrollArea, Sense, Ui};
use serde::{Deserialize, Serialize};
use torno_theme::{TabAccent, Tokens};

pub use feature::{FeatureOptions, Panel, Part};
pub use heading::{collapsible_header, header};
pub use pages::{PageListHooks, WindowPage, page_list};
pub use window::Window;

use crate::{BackingTooltipExt as _, Container, Edge, Surface};

/// Clamps `value` to `[low, high]`, returning `low` without panicking when `low > high`.
pub fn within(value: f32, low: f32, high: f32) -> f32 {
    if low <= high { value.clamp(low, high) } else { low }
}

/// Paints the hover/active highlight fill of a panel header strip.
pub fn panel_header_hover(painter: &Painter, rect: Rect) {
    let t = Tokens::get();
    let radius = t.radius_lg.saturating_sub(t.space_4 as u8);
    painter.rect_filled(rect, radius, TabAccent::current(painter.ctx()).soft);
}

/// Where command dialog action buttons (OK / Apply / Cancel) are placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogButtons {
    #[default]
    Bottom,
    Top,
}

impl DialogButtons {
    fn key() -> Id {
        Id::unique("torno_dialog_buttons")
    }

    /// Publishes this dialog button placement for the current frame.
    pub fn publish(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Self::key(), self));
    }

    /// Reads the last published placement, defaulting to [`DialogButtons::Bottom`].
    pub fn current(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp(Self::key())).unwrap_or_default()
    }
}

/// Live preview/compute feedback returned by a feature card body.
pub struct ComputeStatus {
    pub text: Option<String>,
    pub busy: bool,
    pub applying: bool,
}

fn spinner(ui: &Ui, place: Rect, state: &ComputeStatus) {
    let t = Tokens::get();
    egui::Spinner::new().size(t.space_14).paint_at(ui, place);
    let doing = state.text.as_deref().unwrap_or_else(|| torno_ui_text::tr_label("Updating the preview"));
    ui.interact(place, ui.scope_id().with("preview_state"), Sense::hover()).backing_on_hover_text(doing);
    ui.ctx().request_repaint_after(Duration::from_millis(100));
}

fn scroll_edges<R>(ui: &Ui, shown: &ScrollAreaOutput<R>) {
    let t = Tokens::get();
    let above = shown.state.clamped_offset().y;
    let below = shown.content_size.y - shown.inner_rect.height() - above;
    for (hidden, y) in [(above, shown.inner_rect.top()), (below, shown.inner_rect.bottom())] {
        if hidden > 0.5 {
            t.secondary_hline(ui.painter(), shown.inner_rect.x_range(), y, t.dialog_rule);
        }
    }
}

impl Panel<'_> {
    /// Renders a fixed-height pinned bottom strip inside the current viewport.
    pub fn pinned_footer<R>(ui: &mut Ui, key: &'static str, rows: usize, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let t = Tokens::get();
        let host = Container::new(ui.ctx(), Surface::Viewport);
        let height = t.control_height * rows.clamp(1, 8) as f32 + t.space_24 + t.space_8;
        let frame = host.edge_frame(Color32::TRANSPARENT);
        host.edge(key, Edge::Bottom).exact_size(height).resizable(false).frame(frame).show(ui, add)
    }

    /// Renders a horizontal strip with pinned right-side controls and a horizontally scrolling left list.
    pub fn strip_contents(ui: &mut Ui, right: impl FnOnce(&mut Ui), choices: impl FnOnce(&mut Ui)) {
        let t = Tokens::get();
        ui.spacing_mut().item_spacing.x = t.space_8;
        ui.horizontal_centered(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                right(ui);
                ScrollArea::horizontal().id_salt("strip_choices").scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), choices);
                });
            });
        });
    }
}
