//! The card of a command over the model: a heading, the fields and what accepts or cancels them.
use crate::frame::{Side, drag_dock};
use crate::metrics::header_height;
use crate::{Action, Container, DockEdges, Footer, LayoutMode, Surface, scope, scope_grow};
use egui::{Context, Frame, Id, Margin, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect};

use super::heading::{ActionHeading, collapsible_header, header};
use super::{ComputeStatus, DialogButtons, scroll_edges, spinner, within};

/// Widest a table's card is, in ordinary cards.
const WIDE_CARDS: f32 = 3.0;
/// The most control rows a manager's body can be capped at.
const MAX_ROWS: f32 = 32.0;

/// A card over the model, held inside `viewport` whatever its anchor. Its id stays the caller's,
/// so moving or docking the card does not take the focus from the field being typed in.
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

pub struct FeatureOptions<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    /// The dock offset the heading drags; empty for a card that stays in its place.
    pub drag_key: &'a str,
    pub moved: Vec2,
    pub docked: Pos2,
    pub apply_label: Option<&'a str>,
}

/// The parts of a palette its caller draws.
pub enum Part {
    Header,
    Body,
    Footer,
}

/// What a card measured last frame, for a caller that lets its user resize it.
#[derive(Clone, Copy, Default)]
struct Measured {
    height: f32,
    /// The body while something of it is out of sight, so with a scroll bar on its right edge.
    scrolling: Option<Rect>,
}

impl<'a> Panel<'a> {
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

    /// The surface of a command card for this layout.
    pub fn feature_frame(ctx: &Context, layout: LayoutMode, side: Side) -> Frame {
        Container::for_layout(layout, Surface::Feature).frame(ctx, Tokens::get().dialog_body, side).inner_margin(0.0)
    }

    /// The sides of the card that touch the window or a docked surface; its other corners are
    /// the only ones rounded in the compact layout.
    pub fn joined(self, edges: DockEdges) -> Self {
        Self { joined: Some(edges), ..self }
    }

    /// Start at the first section: for the frame a manager opens on. After it, the scroll is the
    /// user's.
    pub fn reset_scroll(self, reset: bool) -> Self {
        Self { reset_scroll: reset, ..self }
    }

    pub fn width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// A card for a table.
    pub fn wide(self) -> Self {
        self.width(Tokens::get().form_card_width * WIDE_CARDS)
    }

    /// The form publishes the width its labels need under `key`, so the card can grow for the
    /// language in use (#10620).
    pub fn grow_label(self, key: Id) -> Self {
        Self { grow_key: Some(key), ..self }
    }

    /// The words of the accepting and the closing action. Without `ok` the card only closes.
    pub fn actions(self, ok: &'a str, cancel: &'a str) -> Self {
        Self { ok, cancel, ..self }
    }

    /// At most `rows` controls high before the body scrolls; less where the view is shorter.
    pub fn body_rows(self, rows: f32) -> Self {
        let rows = if rows.is_finite() { Some(rows.clamp(1.0, MAX_ROWS)) } else { self.body_rows };
        Self { body_rows: rows, ..self }
    }

    /// The height its user gave the body. It wins over [`Self::body_rows`], not over a short view.
    pub fn body_height(self, height: Option<f32>) -> Self {
        Self { body_height: height.filter(|height| height.is_finite() && *height > 0.0), ..self }
    }

    fn measured(&self, ctx: &Context) -> Option<Measured> {
        ctx.data(|data| data.get_temp(self.id.with("measured_body")))
    }

    /// The height the body had last frame.
    pub fn last_body_height(&self, ctx: &Context) -> Option<f32> {
        self.measured(ctx).map(|body| body.height)
    }

    /// Where the body was last frame if it had a scroll bar, which runs down its right edge. A
    /// resize grip on that edge keeps out of it.
    pub fn last_body_scrollbar(&self, ctx: &Context) -> Option<Rect> {
        self.measured(ctx).and_then(|body| body.scrolling)
    }

    fn gap(ctx: &Context) -> f32 {
        Container::new(ctx, Surface::Feature).gap()
    }

    /// The width the card really gets in its view.
    fn fitted_width(&self) -> f32 {
        self.width.min(self.viewport.width().max(0.0))
    }

    /// The card's corner (its right one on the right side) after keeping it in the view, with
    /// room for its heading and its actions.
    pub fn bounded_anchor(&self, ctx: &Context) -> Pos2 {
        let t = Tokens::get();
        let (view, gap, width) = (self.viewport, Self::gap(ctx), self.fitted_width());
        let x = match self.side {
            Side::Left => within(self.anchor.x, view.left(), view.right() - width),
            Side::Right => {
                let nearest = view.left() + width;
                let clear = if gap > 0.0 { t.space_8 } else { 0.0 };
                within(self.anchor.x, nearest, (view.right() - clear).max(nearest))
            }
        };
        let least = header_height() + t.form_footer_height + t.form_gap_y * 2.0 + self.frame.total_margin().sum().y + gap;
        pos2(x, within(self.anchor.y, view.top(), view.bottom() - least))
    }

    /// The card's surface where it stands: square where it touches the edge of the view.
    pub fn positioned_frame(&self, ctx: &Context) -> Frame {
        let corner = self.bounded_anchor(ctx).x;
        let right = if self.side == Side::Right { corner } else { corner + self.fitted_width() };
        let host = Container::new(ctx, Surface::Feature);
        let host = self.joined.map_or(host, |edges| host.joined(edges));
        host.tool_frame(self.frame, right >= self.viewport.right() - 0.5)
    }

    pub fn window(&self, ctx: &Context) -> crate::container::FeatureWindow<'a> {
        self.window_placed(ctx, None)
    }

    /// The window of the card. `outer_width` is the width its contents hold it to when that is
    /// not the card's own.
    pub fn window_placed(&self, ctx: &Context, outer_width: Option<f32>) -> crate::container::FeatureWindow<'a> {
        let frame = self.positioned_frame(ctx);
        let anchor = self.bounded_anchor(ctx);
        let margin = frame.total_margin().sum();
        let width = (self.fitted_width() - margin.x).max(0.0);
        let height = (self.viewport.bottom() - anchor.y - Self::gap(ctx) - margin.y).max(0.0);
        // Always placed by its left edge, from the width it is held to. Hanging it from its right
        // edge subtracts the width measured last frame, and at a fractional scale rounding one
        // changes the other: the card hopped a pixel on every repaint (#9457).
        let left = match self.side {
            Side::Left => anchor.x,
            Side::Right => anchor.x - outer_width.unwrap_or(width),
        };
        let window = Container::new(ctx, Surface::Feature)
            .window(self.title)
            .id(self.id)
            .order(egui::Order::Middle)
            .pivot(egui::Align2::LEFT_TOP)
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
        crate::container::FeatureWindow::new(window, self.id, frame)
    }

    /// Draws the card in its window: heading, scrolling fields, actions. Returns whether its
    /// close control was pressed, and the action asked for.
    pub fn feature(
        &self,
        ui: &mut Ui,
        heading: FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        self.card(ui, |ui| self.feature_card(ui, &heading, disabled, valid, None, body))
    }

    /// [`Self::feature`] with a fold its caller keeps.
    pub fn feature_collapsible(
        &self,
        ui: &mut Ui,
        heading: FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        collapsed: &mut bool,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        self.card(ui, |ui| self.feature_card(ui, &heading, disabled, valid, Some(collapsed), body))
    }

    fn card<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        match self.grow_key {
            Some(key) => scope_grow(ui, key, add),
            None => scope(ui, add),
        }
    }

    fn feature_card(
        &self,
        ui: &mut Ui,
        heading: &FeatureOptions<'_>,
        disabled: bool,
        valid: bool,
        mut collapsed: Option<&mut bool>,
        body: impl FnOnce(&mut Ui) -> ComputeStatus,
    ) -> (bool, Action) {
        self.drag_band(ui, heading);
        let mut closed = false;
        let on_top = DialogButtons::current(ui.ctx()) == DialogButtons::Top;
        let mut top = on_top.then(|| ActionHeading::new(ui, self.ok, heading.apply_label, self.cancel, collapsed.as_deref_mut()));
        match (&top, collapsed.as_deref_mut()) {
            (Some(top), _) => closed = top.closed,
            (None, Some(collapsed)) => collapsible_header(ui, heading.icon, heading.title, collapsed, || closed = true),
            (None, None) => header(ui, heading.icon, heading.title, || closed = true),
        }
        let state = if collapsed.is_some_and(|collapsed| *collapsed) {
            publish_count("dialog:body:content_height", 0.0);
            // What is out of sight is not computed; a card already busy stays so.
            ComputeStatus { text: None, busy: disabled, applying: disabled }
        } else {
            self.fields(ui, !on_top, disabled, body)
        };
        let valid = valid && !state.applying;
        let action = match &mut top {
            Some(top) => top.finish(ui, heading.icon, heading.title, &state, valid),
            None => self.actions_row(ui, heading.apply_label, &state, valid),
        };
        Container::finish_content(ui, self.positioned_frame(ui.ctx()));
        (closed, action)
    }

    /// The heading moves the card. Laid under the heading's controls, which keep their clicks.
    fn drag_band(&self, ui: &Ui, heading: &FeatureOptions<'_>) {
        let band = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), header_height()));
        if heading.drag_key.is_empty() {
            publish_handle("dialog:title", band.center());
        } else {
            let applied = self.bounded_anchor(ui.ctx()) - heading.docked;
            drag_dock(ui, band, heading.drag_key, heading.moved, applied);
        }
    }

    /// The height the body may take from the cursor down, with `footer` still to come.
    fn body_room(&self, ui: &Ui, footer: bool) -> f32 {
        let t = Tokens::get();
        let floor = self.viewport.bottom() - Self::gap(ui.ctx()) - self.frame.inner_margin.bottomf() - self.frame.stroke.width;
        let below = if footer { t.form_footer_height } else { 0.0 } + ui.spacing().item_spacing.y;
        let room = (floor - ui.cursor().top() - below).max(0.0);
        let asked = self.body_height.or_else(|| self.body_rows.map(|rows| rows * t.control_height + t.space_12 * 2.0));
        asked.map_or(room, |asked| room.min(asked))
    }

    fn fields(&self, ui: &mut Ui, footer: bool, disabled: bool, body: impl FnOnce(&mut Ui) -> ComputeStatus) -> ComputeStatus {
        let height = self.body_room(ui, footer);
        let place = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
        ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
            let salt = "feature_fields";
            if self.reset_scroll {
                // Position, animation and momentum of the last time it was open.
                egui::scroll_area::State::default().store(ui.ctx(), ui.make_persistent_id(egui::IdSalt::new(salt)));
            }
            let shown = ScrollArea::vertical()
                .id_salt(salt)
                .max_height(height)
                .min_scrolled_height(0.0)
                // A height its user chose is held even when the fields need less.
                .auto_shrink([true, self.body_height.is_none()])
                .show(ui, |ui| {
                    if disabled {
                        ui.disable();
                    }
                    Frame::NONE.inner_margin(Margin::same(Tokens::get().space_12 as i8)).show(ui, body).inner
                });
            let seen = shown.inner_rect;
            let scrolling = (shown.content_size.y > seen.height() + 0.5).then_some(seen);
            ui.data_mut(|data| data.insert_temp(self.id.with("measured_body"), Measured { height: seen.height(), scrolling }));
            publish_rect("dialog:body:viewport", seen);
            publish_count("dialog:body:content_height", f64::from(shown.content_size.y));
            publish_count("dialog:body:scroll_y", f64::from(shown.state.clamped_offset().y));
            scroll_edges(ui, &shown);
            shown.inner
        })
        .inner
    }

    /// The actions under the fields, with what the preview is doing at their left.
    fn actions_row(&self, ui: &mut Ui, apply: Option<&str>, state: &ComputeStatus, valid: bool) -> Action {
        let corners = self.positioned_frame(ui.ctx()).corner_radius;
        let footer = Footer { apply, status: state.text.as_deref(), corners: Some(corners), ..Default::default() };
        crate::actions::footer_with_left(ui, self.ok, self.cancel, valid, footer, |ui| {
            if state.busy {
                let (place, _) = ui.allocate_exact_size(vec2(Tokens::get().space_16, ui.available_height()), Sense::hover());
                publish_rect("dialog:footer:spinner", place);
                spinner(ui, place, state);
            }
        })
    }

    /// A palette: its caller draws the heading, the options and the actions, and the options
    /// scroll between the other two. In a view too short for that, all of it scrolls together.
    pub fn palette(&self, ui: &mut Ui, bottom: f32, top: f32, mut add: impl FnMut(&mut Ui, Part)) {
        let t = Tokens::get();
        let on_top = DialogButtons::current(ui.ctx()) == DialogButtons::Top;
        let height = (bottom - top - self.frame.total_margin().sum().y).max(0.0);
        let short = height < t.space_24 * 6.0;
        let list =
            |id: &'static str, height: f32| ScrollArea::vertical().id_salt(id).max_height(height).min_scrolled_height(0.0).auto_shrink([false, true]);
        ui.set_max_height((bottom - ui.cursor().top()).max(0.0));
        scope(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut parts = |ui: &mut Ui| {
                add(ui, Part::Header);
                if on_top {
                    add(ui, Part::Footer);
                }
                let mut options = |ui: &mut Ui| {
                    let inset = Margin::symmetric(t.space_10 as i8, t.space_4 as i8);
                    Frame::NONE.inner_margin(inset).show(ui, |ui| add(ui, Part::Body));
                };
                if short {
                    options(ui);
                } else {
                    let footer = if on_top { 0.0 } else { t.form_footer_height };
                    let room = (bottom - ui.cursor().top() - footer).max(0.0);
                    let place = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), room));
                    ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                        let shown = list("sc_palette_options", room).show(ui, options);
                        publish_rect("sketch_palette:options", shown.inner_rect);
                        scroll_edges(ui, &shown);
                    });
                }
                if !on_top {
                    add(ui, Part::Footer);
                }
            };
            if short {
                let shown = list("palette_whole", height).show(ui, parts);
                publish_rect("sketch_palette:options", shown.inner_rect);
            } else {
                parts(ui);
            }
            Container::finish_content(ui, self.positioned_frame(ui.ctx()));
        });
    }
}
