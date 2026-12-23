//! Cards and windows: what a command, a question or the Preferences are drawn in.
//!
//! One surface from top to bottom, without bands or rules: a [`heading`] with its icon on a
//! tinted tile, the body, and the actions at the right of the foot. A hairline shows only where
//! the body is scrolled under one of the other two.
use egui::{Align, Color32, Context, Id, Painter, Rect, Sense, Spinner, Ui, scroll_area::ScrollAreaOutput};
use torno_theme::{TabAccent, Tokens};

use crate::BackingTooltipExt as _;

mod feature;
mod heading;
mod pages;
mod window;

pub use feature::{FeatureOptions, Panel, Part};
pub use heading::{collapsible_header, header};
pub use pages::{PageListHooks, WindowPage, page_list};
pub use window::Window;

/// `value` kept in `low..=high`, or `low` when nothing lies between them: a card squeezed to
/// nothing gives such a range, and `f32::clamp` panics on it.
pub fn within(value: f32, low: f32, high: f32) -> f32 {
    if low <= high { value.clamp(low, high) } else { low }
}

/// The tint of a panel's heading under the pointer.
pub fn panel_header_hover(painter: &Painter, rect: Rect) {
    let t = Tokens::get();
    painter.rect_filled(rect, t.radius_lg.saturating_sub(t.space_4 as u8), TabAccent::current(painter.ctx()).soft);
}

/// Where a command card has its OK, Apply and Cancel (Preferences › Interface). The app
/// publishes the choice each frame, so every card follows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogButtons {
    /// Under the fields. Also what a value this version doesn't know reads as.
    #[default]
    Bottom,
    /// In the heading, where they stay while sections open and close.
    Top,
}

impl DialogButtons {
    fn key() -> Id {
        Id::unique("torno_dialog_buttons")
    }

    pub fn publish(self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(Self::key(), self));
    }

    pub fn current(ctx: &Context) -> Self {
        ctx.data(|data| data.get_temp(Self::key())).unwrap_or_default()
    }
}

/// What a command's preview is doing, known once its fields have been drawn.
pub struct ComputeStatus {
    pub text: Option<String>,
    pub busy: bool,
    pub applying: bool,
}

/// The mark of a preview being computed, in the middle of `place`; its tooltip says what it does.
fn spinner(ui: &Ui, place: Rect, state: &ComputeStatus) {
    Spinner::new().size(Tokens::get().space_14).paint_at(ui, place);
    let doing = state.text.as_deref().unwrap_or_else(|| torno_ui_text::tr_label("Updating the preview"));
    ui.interact(place, ui.scope_id().with("preview_state"), Sense::hover()).backing_on_hover_text(doing);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
}

/// A hairline at each end of a scrolled body that hides something beyond it.
fn scroll_edges<R>(ui: &Ui, shown: &ScrollAreaOutput<R>) {
    let above = shown.state.clamped_offset().y;
    let below = shown.content_size.y - shown.inner_rect.height() - above;
    let ink: Color32 = Tokens::get().dialog_rule;
    for (hidden, y) in [(above, shown.inner_rect.top()), (below, shown.inner_rect.bottom())] {
        if hidden > 0.5 {
            Tokens::get().secondary_hline(ui.painter(), shown.inner_rect.x_range(), y, ink);
        }
    }
}

impl Panel<'_> {
    /// Actions pinned at the foot of what `ui` shows next, in the same card. `rows` is how many
    /// rows of controls they take.
    pub fn pinned_footer<R>(ui: &mut Ui, key: &'static str, rows: usize, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
        let t = Tokens::get();
        let host = crate::Container::new(ui.ctx(), crate::Surface::Viewport);
        let height = t.control_height * rows.clamp(1, 8) as f32 + t.space_24 + t.space_8;
        host.edge(key, crate::Edge::Bottom).exact_size(height).resizable(false).frame(host.edge_frame(Color32::TRANSPARENT)).show(ui, add)
    }

    /// A strip of choices that scrolls sideways, with fixed controls at its right end.
    pub fn strip_contents(ui: &mut Ui, right: impl FnOnce(&mut Ui), choices: impl FnOnce(&mut Ui)) {
        use egui::{Layout, ScrollArea, scroll_area::ScrollBarVisibility::AlwaysHidden};
        ui.spacing_mut().item_spacing.x = Tokens::get().space_8;
        ui.horizontal_centered(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                right(ui);
                ScrollArea::horizontal().id_salt("strip_choices").scroll_bar_visibility(AlwaysHidden).show(ui, |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), choices);
                });
            });
        });
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
