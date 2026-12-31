// SPDX-License-Identifier: MIT OR Apache-2.0
//! Docked and floating feature command cards and tool palettes.

use egui::{Align2, Context, Frame, Id, IdSalt, Margin, Order, Pos2, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect};

use super::heading::{ActionHeading, collapsible_header, header};
use super::{ComputeStatus, DialogButtons, scroll_edges, spinner, within};
use crate::actions::{Action, Footer, footer_with_left};
use crate::container::FeatureWindow;
use crate::frame::{Side, drag_dock};
use crate::{Container, DockEdges, LayoutMode, Surface, header_height, scope, scope_grow};

const WIDE_CARDS: f32 = 3.0;
const MAX_ROWS: f32 = 32.0;

#[derive(Clone, Copy, Default)]
struct Measured {
    height: f32,
    scrolling: Option<Rect>,
}

/// Configuration for a feature dialog or docked tool palette surface.
pub struct Panel<'a> {
    pub title: &'a str,
    pub id: Id,
    pub anchor: Pos2,
    pub viewport: Rect,
    pub side: Side,
    pub frame: Frame,
    pub width: f32,
    pub body_rows: Option<f32>,
    pub body_height: Option<f32>,
    pub ok: &'a str,
    pub cancel: &'a str,
    pub reset_scroll: bool,
    pub joined: Option<DockEdges>,
    pub grow_key: Option<Id>,
}

/// Heading metadata and dock-drag state for [`Panel::feature`] and [`Panel::feature_collapsible`].
pub struct FeatureOptions<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    pub drag_key: &'a str,
    pub moved: Vec2,
    pub docked: Pos2,
    pub apply_label: Option<&'a str>,
}

/// Structural section passed to [`Panel::palette`].
pub enum Part {
    Header,
    Body,
    Footer,
}

impl<'a> Panel<'a> {
    /// Creates a feature/palette panel anchored in `viewport` with default single-card width.
    pub fn new(title: &'a str, id: Id, anchor: Pos2, viewport: Rect, side: Side, frame: Frame) -> Self {
        Self {
            title,
            id,
            anchor,
            viewport,
            side,
            frame,
            width: Tokens::get().form_card_width,
            body_rows: None,
            body_height: None,
            ok: "OK",
            cancel: "Cancel",
            reset_scroll: false,
            joined: None,
            grow_key: None,
        }
    }

    /// Standard zero-margin frame for a feature card under `layout` on `side`.
    pub fn feature_frame(ctx: &Context, layout: LayoutMode, side: Side) -> Frame {
        Container::for_layout(layout, Surface::Feature).frame(ctx, Tokens::get().dialog_body, side).inner_margin(0.0)
    }

    pub fn joined(mut self, edges: DockEdges) -> Self {
        self.joined = Some(edges);
        self
    }

    pub fn reset_scroll(mut self, reset: bool) -> Self {
        self.reset_scroll = reset;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Widens the panel to three card widths for tabular editors.
    pub fn wide(mut self) -> Self {
        self.width = Tokens::get().form_card_width * WIDE_CARDS;
        self
    }

    pub fn grow_label(mut self, key: Id) -> Self {
        self.grow_key = Some(key);
        self
    }

    pub fn actions(mut self, ok: &'a str, cancel: &'a str) -> Self {
        self.ok = ok;
        self.cancel = cancel;
        self
    }

    pub fn body_rows(mut self, rows: f32) -> Self {
        if rows.is_finite() {
            self.body_rows = Some(rows.clamp(1.0, MAX_ROWS));
        }
        self
    }

    pub fn body_height(mut self, height: Option<f32>) -> Self {
        self.body_height = height.filter(|h| h.is_finite() && *h > 0.0);
        self
    }

    /// Returns the last measured visible body height, if recorded.
    pub fn last_body_height(&self, ctx: &Context) -> Option<f32> {
        ctx.data(|d| d.get_temp::<Measured>(self.id.with("measured_body"))).map(|m| m.height)
    }

    /// Returns the last scrolling body viewport rect when content overflowed vertically.
    pub fn last_body_scrollbar(&self, ctx: &Context) -> Option<Rect> {
        ctx.data(|d| d.get_temp::<Measured>(self.id.with("measured_body"))).and_then(|m| m.scrolling)
    }

    fn gap(ctx: &Context) -> f32 {
        Container::new(ctx, Surface::Feature).gap()
    }

    fn fitted_width(&self) -> f32 {
        self.width.min(self.viewport.width().max(0.0))
    }

    /// Clamps `self.anchor` inside `self.viewport`, surviving inverted or tiny viewports.
    pub fn bounded_anchor(&self, ctx: &Context) -> Pos2 {
        let t = Tokens::get();
        let view = self.viewport;
        let width = self.fitted_width();
        let gap = Self::gap(ctx);
        let x = match self.side {
            Side::Left => within(self.anchor.x, view.left(), view.right() - width),
            Side::Right => {
                let nearest = view.left() + width;
                let clear = if gap > 0.0 { t.space_8 } else { 0.0 };
                within(self.anchor.x, nearest, (view.right() - clear).max(nearest))
            }
        };
        let least = header_height() + t.form_footer_height + t.form_gap_y * 2.0 + self.frame.total_margin().sum().y + gap;
        let y = within(self.anchor.y, view.top(), view.bottom() - least);
        pos2(x, y)
    }

    /// Resolves the surface frame adjusted for docked edge contact at the panel's bounded position.
    pub fn positioned_frame(&self, ctx: &Context) -> Frame {
        let corner = self.bounded_anchor(ctx).x;
        let right = if self.side == Side::Right { corner } else { corner + self.fitted_width() };
        let mut host = Container::new(ctx, Surface::Feature);
        if let Some(edges) = self.joined {
            host = host.joined(edges);
        }
        host.tool_frame(self.frame, right >= self.viewport.right() - 0.5)
    }

    /// Builds a [`FeatureWindow`] positioned at this panel's bounded anchor.
    pub fn window(&self, ctx: &Context) -> FeatureWindow<'a> {
        self.window_placed(ctx, None)
    }

    /// Builds a [`FeatureWindow`] with an optional explicit outer width for right-anchored placement.
    pub fn window_placed(&self, ctx: &Context, outer_width: Option<f32>) -> FeatureWindow<'a> {
        let frame = self.positioned_frame(ctx);
        let anchor = self.bounded_anchor(ctx);
        let margin = frame.total_margin().sum();
        let gap = Self::gap(ctx);
        let width = (self.fitted_width() - margin.x).max(0.0);
        let height = (self.viewport.bottom() - anchor.y - gap - margin.y).max(0.0);
        let left = match self.side {
            Side::Left => anchor.x,
            Side::Right => anchor.x - outer_width.unwrap_or(width),
        };
        let window = Container::new(ctx, Surface::Feature)
            .window(self.title)
            .id(self.id)
            .order(Order::Middle)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(pos2(left, anchor.y))
            .constrain(false)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .scroll(false)
            .fade_in(false)
            .fade_out(false)
            .min_width(width)
            .default_width(width)
            .max_width(width)
            .min_height(0.0)
            .default_height(0.0)
            .max_height(height)
            .frame(frame);
        FeatureWindow::new(window, self.id, frame)
    }

    fn body_room(&self, ui: &Ui, footer: bool) -> f32 {
        let t = Tokens::get();
        let gap = Self::gap(ui.ctx());
        let floor = self.viewport.bottom() - gap - self.frame.inner_margin.bottomf() - self.frame.stroke.width;
        let below = (if footer { t.form_footer_height } else { 0.0 }) + ui.spacing().item_spacing.y;
        let room = (floor - ui.cursor().top() - below).max(0.0);
        let asked = self.body_height.or_else(|| self.body_rows.map(|rows| rows * t.control_height + t.space_12 * 2.0));
        asked.map_or(room, |a| room.min(a))
    }

    /// Renders a non-collapsible feature command card and returns `(closed, action)`.
    pub fn feature(
        &self,
        ui: &mut Ui,
        heading: FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        self.feature_inner(ui, heading, disabled, valid, None, body)
    }

    /// Renders a collapsible feature command card and returns `(closed, action)`.
    pub fn feature_collapsible(
        &self,
        ui: &mut Ui,
        heading: FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        collapsed: &mut bool,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        self.feature_inner(ui, heading, disabled, valid, Some(collapsed), body)
    }

    fn feature_inner(
        &self,
        ui: &mut Ui,
        heading: FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        mut collapsed: Option<&mut bool>,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        let run = |ui: &mut Ui| {
            let t = Tokens::get();
            let band = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), header_height()));
            if heading.drag_key.is_empty() {
                publish_handle("dialog:title", band.center());
            } else {
                let applied = self.bounded_anchor(ui.ctx()) - heading.docked;
                drag_dock(ui, band, heading.drag_key, heading.moved, applied);
            }

            let on_top = DialogButtons::current(ui.ctx()) == DialogButtons::Top;
            let mut closed = false;
            let mut top_actions = if on_top {
                let top = ActionHeading::new(ui, self.ok, heading.apply_label, self.cancel, collapsed.as_deref_mut());
                closed = top.closed;
                Some(top)
            } else {
                if let Some(flag) = collapsed.as_deref_mut() {
                    collapsible_header(ui, heading.title, flag, || closed = true);
                } else {
                    header(ui, heading.title, || closed = true);
                }
                None
            };

            let state = if matches!(collapsed.as_deref(), Some(true)) {
                publish_count("dialog:body:content_height", 0.0);
                ComputeStatus { text: None, busy: disabled, applying: disabled }
            } else {
                let height = self.body_room(ui, !on_top);
                let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    let salt = "feature_fields";
                    if self.reset_scroll {
                        let scroll_id = ui.make_persistent_id(IdSalt::new(salt));
                        egui::scroll_area::State::default().store(ui.ctx(), scroll_id);
                    }
                    let shown = ScrollArea::vertical()
                        .id_salt(salt)
                        .max_height(height)
                        .min_scrolled_height(0.0)
                        .auto_shrink([true, self.body_height.is_none()])
                        .show(ui, |ui| {
                            if disabled {
                                ui.disable();
                            }
                            Frame::NONE.inner_margin(Margin::same(t.space_12 as i8)).show(ui, body).inner
                        });
                    let seen = shown.inner_rect;
                    let measured = Measured { height: seen.height(), scrolling: (shown.content_size.y > seen.height() + 0.5).then_some(seen) };
                    ui.ctx().data_mut(|d| d.insert_temp(self.id.with("measured_body"), measured));
                    publish_rect("dialog:body:viewport", seen);
                    publish_count("dialog:body:content_height", f64::from(shown.content_size.y));
                    publish_count("dialog:body:scroll_y", f64::from(shown.state.clamped_offset().y));
                    scroll_edges(ui, &shown);
                    shown.inner
                })
                .inner
            };

            let effective_valid = valid && !state.applying;
            let action = if let Some(ref mut top) = top_actions {
                top.finish(ui, heading.icon, heading.title, &state, effective_valid)
            } else {
                if state.busy {
                    // Beside the close button, so the answers keep their places while it turns.
                    let side = t.space_16;
                    let right = band.right() - t.space_8 - t.form_close_size - t.space_4;
                    let place = Rect::from_center_size(pos2(right - side / 2.0, band.center().y), vec2(side, side));
                    publish_rect("dialog:footer:spinner", place);
                    spinner(ui, place, &state);
                }
                let frame_corners = self.positioned_frame(ui.ctx()).corner_radius;
                footer_with_left(
                    ui,
                    self.ok,
                    self.cancel,
                    effective_valid,
                    Footer {
                        apply: heading.apply_label,
                        status: state.text.as_deref(),
                        corners: Some(frame_corners),
                        wide: true,
                        ..Footer::default()
                    },
                    |_| {},
                )
            };

            Container::finish_content(ui, self.positioned_frame(ui.ctx()));
            (closed, action)
        };

        if let Some(key) = self.grow_key { scope_grow(ui, key, run) } else { scope(ui, run) }
    }

    /// Renders a three-part tool palette with automatic whole-panel scrolling on short viewports.
    pub fn palette(&self, ui: &mut Ui, bottom: f32, top: f32, mut add: impl FnMut(&mut Ui, Part)) {
        let t = Tokens::get();
        let on_top = DialogButtons::current(ui.ctx()) == DialogButtons::Top;
        let height = (bottom - top - self.frame.total_margin().sum().y).max(0.0);
        let short = height < t.space_24 * 6.0;
        ui.set_max_height((bottom - ui.cursor().top()).max(0.0));

        scope(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let body_inset = Frame::NONE.inner_margin(Margin::symmetric(t.space_10 as i8, t.space_4 as i8));
            if short {
                let shown =
                    ScrollArea::vertical().id_salt("palette_whole").max_height(height).min_scrolled_height(0.0).auto_shrink([false, true]).show(
                        ui,
                        |ui| {
                            add(ui, Part::Header);
                            if on_top {
                                add(ui, Part::Footer);
                            }
                            body_inset.show(ui, |ui| add(ui, Part::Body));
                            if !on_top {
                                add(ui, Part::Footer);
                            }
                        },
                    );
                publish_rect("sketch_palette:options", shown.inner_rect);
            } else {
                add(ui, Part::Header);
                if on_top {
                    add(ui, Part::Footer);
                }
                let footer_h = if on_top { 0.0 } else { t.form_footer_height };
                let room = (bottom - ui.cursor().top() - footer_h).max(0.0);
                let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), room));
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    let shown = ScrollArea::vertical()
                        .id_salt("sc_palette_options")
                        .max_height(room)
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            body_inset.show(ui, |ui| add(ui, Part::Body));
                        });
                    publish_rect("sketch_palette:options", shown.inner_rect);
                    scroll_edges(ui, &shown);
                });
                if !on_top {
                    add(ui, Part::Footer);
                }
            }
            Container::finish_content(ui, self.positioned_frame(ui.ctx()));
        });
    }
}
