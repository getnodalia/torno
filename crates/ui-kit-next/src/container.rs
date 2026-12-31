// SPDX-License-Identifier: MIT OR Apache-2.0
//! Surfaces: the only place of the kit that opens a host of its own over the window.
//!
//! A [`Container`] says what kind of surface and under which layout; it hands out the matching
//! `Frame` and the matching host. Behind a translucent surface the backing of [`crate::blur`] is
//! painted.

mod feature;
mod ground;
mod layout;
mod ledger;
mod modal;
mod popup;
mod tips;
pub(crate) mod value_hosts;

use egui::containers::menu::SubMenu;
use egui::epaint::{Shadow, Shape};
use egui::layers::ShapeIdx;
use egui::{
    Align, Align2, CentralPanel, Color32, Context, CornerRadius, Frame, Id, InnerResponse, Layout, Order, Painter, Panel, Pos2, Rect, Stroke,
    StrokeKind, Ui, WidgetText, vec2,
};
use torno_theme::{BorderRole, Tokens};

pub use egui::Area;
pub use feature::FeatureWindow;
pub use ground::Background;
pub use layout::{DockEdges, Edge, LayoutMode, SHELL_GAP, input_blocked, is_canvas, set_input_blocked};
pub use modal::ModalHost;
pub use popup::BackingPopup;
pub use tips::BackingTooltipExt;

use crate::frame::Side;
use crate::style;

/// What a surface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Panel,
    Feature,
    Palette,
    Chrome,
    ApplicationBar,
    Window,
    Popup,
    Canvas,
    Toast,
    Navigation,
    ViewportStatus,
    Viewport,
    InputShield,
}

/// A kind of surface under a layout.
#[derive(Clone, Copy)]
pub struct Container {
    surface: Surface,
    layout: LayoutMode,
    edges: Option<DockEdges>,
}

/// An outline as a margin: whole points, at most what a margin holds.
fn whole(width: f32) -> i8 {
    crate::dimension(width).ceil().min(f32::from(i8::MAX)) as i8
}

fn outline(t: &Tokens) -> Stroke {
    Stroke::new(style::LINE, t.dialog_border)
}

impl Container {
    pub fn new(ctx: &Context, surface: Surface) -> Self {
        Self::for_layout(LayoutMode::current(ctx), surface)
    }

    pub fn for_layout(layout: LayoutMode, surface: Surface) -> Self {
        Self { surface, layout, edges: None }
    }

    /// A card that floats whatever the layout.
    pub fn floating_card(surface: Surface) -> Self {
        Self::for_layout(LayoutMode::Floating, surface)
    }

    /// This surface, touching its neighbours on `edges` (docked layout).
    pub fn joined(mut self, edges: DockEdges) -> Self {
        self.edges = Some(edges);
        self
    }

    pub fn floating(self) -> bool {
        self.layout == LayoutMode::Floating
    }

    /// The space around the surface.
    pub fn gap(self) -> f32 {
        if self.floating() { SHELL_GAP } else { 0.0 }
    }

    /// The strip of `height` at the bottom of `available`, inside the gap. Never inverted.
    pub fn bottom_strip_rect(self, available: Rect, height: f32) -> Rect {
        if !available.is_finite() {
            return available;
        }
        let gap = self.gap();
        let left = available.left() + gap;
        let right = (available.right() - gap).max(left);
        let bottom = (available.bottom() - gap).max(available.top());
        let top = (bottom - crate::dimension(height)).max(available.top());
        Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))
    }

    /// Gives `frame` the corners, shadow and outline of this kind of surface.
    fn dress(self, frame: Frame, side: Side) -> Frame {
        let t = Tokens::get();
        let floating = self.floating();
        let shadow = t.shell_shadow();
        let primary = |fallback| t.borders.stroke(BorderRole::Primary, fallback);
        // A docked form hangs from one side: only the corners away from it are rounded.
        let hanging = |radius: u8| match side {
            Side::Right => CornerRadius { nw: radius, sw: radius, ne: 0, se: 0 },
            Side::Left => CornerRadius { ne: radius, se: radius, nw: 0, sw: 0 },
        };
        let mut frame = match self.surface {
            Surface::Panel | Surface::Chrome if floating => frame.corner_radius(t.radius_lg).shadow(shadow).stroke(primary(outline(&t))),
            Surface::Panel | Surface::Chrome => frame.corner_radius(0).shadow(Shadow::NONE).stroke(primary(Stroke::new(style::LINE, t.border))),
            Surface::Palette if floating => frame.corner_radius(t.radius_xl).shadow(shadow).stroke(primary(outline(&t))),
            Surface::Palette => frame.corner_radius(hanging(t.radius_lg)).shadow(Shadow::NONE).stroke(primary(outline(&t))),
            Surface::Feature if floating => frame.corner_radius(t.radius_xl).shadow(shadow).stroke(primary(outline(&t))),
            Surface::Feature => frame.corner_radius(hanging(t.radius_lg)).shadow(Shadow::NONE).stroke(primary(outline(&t))),
            Surface::Window => frame.corner_radius(t.radius_xl).shadow(shadow).stroke(primary(outline(&t))),
            Surface::Popup => frame.corner_radius(t.radius_md).stroke(primary(Stroke::new(style::LINE, t.border))),
            Surface::Toast => frame.corner_radius(t.radius_md).shadow(shadow).stroke(primary(outline(&t))),
            Surface::Navigation => frame.corner_radius(t.radius_md).shadow(Shadow::NONE).stroke(primary(outline(&t))),
            Surface::ViewportStatus => {
                let pill = crate::dimension(t.control_height / 2.0 + t.space_4).min(255.0) as u8;
                frame.corner_radius(pill)
            }
            Surface::ApplicationBar | Surface::Canvas | Surface::Viewport | Surface::InputShield => frame.corner_radius(0).shadow(Shadow::NONE),
        };
        if let Some(edges) = self.edges
            && !floating
        {
            let free = |a: bool, b: bool| if a || b { 0 } else { t.radius_lg };
            frame.corner_radius = CornerRadius {
                nw: free(edges.left, edges.top),
                ne: free(edges.right, edges.top),
                sw: free(edges.left, edges.bottom),
                se: free(edges.right, edges.bottom),
            };
            // Neighbouring outlines lie over one another and read as one line.
            if edges.left {
                frame.outer_margin.left = -whole(frame.stroke.width);
            }
            if edges.top {
                frame.outer_margin.top = -whole(frame.stroke.width);
            }
        }
        frame
    }

    /// The frame of this surface, filled with `fill`.
    pub fn frame(self, ctx: &Context, fill: Color32, side: Side) -> Frame {
        let t = Tokens::get();
        match self.surface {
            Surface::Popup => Self::popup_frame(&ctx.global_style()).fill(fill).corner_radius(t.radius_md),
            _ => self.dress(Frame::new().fill(fill), side),
        }
    }

    /// The frame of a tool palette docked at the right or left.
    pub fn tool_frame(self, frame: Frame, right_docked: bool) -> Frame {
        let t = Tokens::get();
        if self.floating() {
            return self.dress(frame, Side::Left);
        }
        let mut dressed = self.dress(frame, if right_docked { Side::Right } else { Side::Left });
        if !right_docked {
            dressed.corner_radius = CornerRadius::same(t.radius_lg);
        }
        dressed
    }

    /// The zero-margin flat frame of an edge or viewport strip filled with `fill`.
    pub fn edge_frame(self, fill: Color32) -> Frame {
        let _ = self;
        Frame::new().fill(fill)
    }

    /// egui's popup frame, outlined in the theme's primary border colour.
    pub fn popup_frame(style: &egui::Style) -> Frame {
        let t = Tokens::get();
        Frame::popup(style).stroke(t.borders.stroke(BorderRole::Primary, Stroke::new(style::LINE, t.border)))
    }

    /// The frame of menus.
    pub fn menu_frame() -> Frame {
        let t = Tokens::get();
        let stroke = t.borders.stroke(BorderRole::Primary, outline(&t));
        Frame::new().fill(t.dialog_body).stroke(stroke).corner_radius(t.radius_xl).inner_margin(t.space_6).shadow(t.shell_shadow())
    }

    /// Paints `frame` behind content of unknown size, inside `bounds`.
    pub fn show_frame<R>(self, ui: &mut Ui, frame: Frame, bounds: Rect, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.show_frame_background(ui, frame, bounds, None, body)
    }

    /// As [`Self::show_frame`]; `background` replaces the shape of the frame.
    pub fn show_frame_background<R>(
        self,
        ui: &mut Ui,
        mut frame: Frame,
        bounds: Rect,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let slot = (background.is_some() || crate::blur::enabled()).then(|| ui.painter().add(Shape::Noop));
        let mut prepared = frame.begin(ui);
        let inner = body(&mut prepared.content_ui);
        let response = prepared.allocate_space(ui);
        let widget = response.rect - frame.outer_margin;
        if !self.floating()
            && let Some(mut edges) = self.edges
            && bounds.is_finite()
            && widget.is_finite()
        {
            edges.left |= (widget.left() - bounds.left()).abs() <= 1.0;
            edges.top |= (widget.top() - bounds.top()).abs() <= 1.0;
            edges.right |= (widget.right() - bounds.right()).abs() <= 1.0;
            edges.bottom |= (widget.bottom() - bounds.bottom()).abs() <= 1.0;
            let r = Tokens::get().radius_lg;
            let free = |a: bool, b: bool| if a || b { 0 } else { r };
            frame.corner_radius = CornerRadius {
                nw: free(edges.left, edges.top),
                ne: free(edges.right, edges.top),
                sw: free(edges.left, edges.bottom),
                se: free(edges.right, edges.bottom),
            };
            prepared.frame.corner_radius = frame.corner_radius;
        }
        let content = prepared.content_ui.min_rect();
        prepared.paint(ui);
        if let Some(slot) = slot {
            ground::marker_slot(ui.painter(), slot, frame, content, background);
        }
        Self::paint_inset(ui.painter(), widget, frame);
        InnerResponse::new(inner, response)
    }

    /// Paints `frame` behind content of unknown size.
    pub fn show_backing<R>(ui: &mut Ui, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        ground::backed(ui, frame, None, |ui, frame| frame.show(ui, body))
    }

    pub fn show_central<R>(ui: &mut Ui, panel: CentralPanel, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        ground::backed(ui, frame, None, |ui, frame| panel.frame(frame).show(ui, body))
    }

    /// Fills a shape slot reserved before the content with the surface around `content`.
    pub fn set_backing(painter: &Painter, slot: ShapeIdx, frame: Frame, content: Rect) {
        ground::fill_slot(painter, slot, frame, content, None);
    }

    /// Paints the surface of `frame` around `content`.
    pub fn paint_frame(painter: &Painter, frame: Frame, content: Rect) {
        if content.is_finite() {
            painter.add(ground::surface_shape(painter, frame, content, None));
        }
    }

    /// [`Self::paint_frame`] with the theme's inset line, if it has one.
    pub fn paint_background(self, painter: &Painter, frame: Frame, content: Rect) {
        Self::paint_frame(painter, frame, content);
        if content.is_finite() {
            inset_line(painter, frame.widget_rect(content), frame.corner_radius, frame.stroke.width);
        }
    }

    /// Closes off a surface's content with the theme's bevel, if it has one.
    pub fn finish_content(ui: &Ui, frame: Frame) {
        let t = Tokens::get();
        let content = ui.min_rect();
        if let Some(bevel) = t.borders.bevel
            && content.is_finite()
        {
            bevel.paint(ui.painter(), frame.widget_rect(content), frame.corner_radius, false, ui.is_enabled());
        }
    }

    /// Draws `frame` as a well around a widget already drawn.
    pub fn paint_inset(painter: &Painter, widget: Rect, frame: Frame) {
        if !widget.is_finite() {
            return;
        }
        let t = Tokens::get();
        if let Some(bevel) = t.borders.bevel {
            bevel.paint(painter, widget, frame.corner_radius, true, true);
        }
        inset_line(painter, widget, frame.corner_radius, frame.stroke.width);
    }

    /// [`Self::paint_inset`], clipped to `outer_clip` instead of the painter's clip.
    pub fn paint_inset_clipped(painter: &Painter, widget: Rect, frame: Frame, outer_clip: Rect) {
        let mut painter = painter.clone();
        painter.set_clip_rect(outer_clip);
        Self::paint_inset(&painter, widget, frame);
    }

    pub fn area(self, id: Id) -> Area {
        let order = match self.surface {
            Surface::Panel | Surface::ViewportStatus => Order::Background,
            _ => Order::Middle,
        };
        if self.surface == Surface::Canvas {
            layout::remember_canvas(egui::LayerId::new(order, id));
        }
        Area::new(id).order(order).enabled(self.surface == Surface::InputShield || !input_blocked())
    }

    pub fn edge(self, salt: impl egui::AsIdSalt, edge: Edge) -> Panel {
        match edge {
            Edge::Left => Panel::left(salt),
            Edge::Right => Panel::right(salt),
            Edge::Top => Panel::top(salt),
            Edge::Bottom => Panel::bottom(salt),
        }
    }

    pub fn show_edge<R>(self, ui: &mut Ui, panel: Panel, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Self::show_edge_background(ui, panel, frame, None, body)
    }

    /// As [`Self::show_edge`]; `background` replaces the shape of the frame.
    pub fn show_edge_background<R>(
        ui: &mut Ui,
        panel: Panel,
        frame: Frame,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        if background.is_none() && !crate::blur::enabled() {
            return panel.frame(frame).show(ui, body);
        }
        let slot = ui.painter().add(Shape::Noop);
        let mut outer_clip = ui.clip_rect();
        let mut content = Rect::NOTHING;
        let shown = panel.frame(frame).show(ui, |ui| {
            outer_clip = ui.clip_rect();
            let inner = body(ui);
            content = ui.min_rect();
            inner
        });
        let painter = ui.painter().with_clip_rect(outer_clip);
        ground::marker_slot(&painter, slot, frame, content, background);
        shown
    }

    pub fn window<'a>(self, title: impl Into<WidgetText>) -> egui::Window<'a> {
        let t = Tokens::get();
        let frame = self.dress(Frame::new().fill(t.dialog_body).inner_margin(t.space_8), Side::Left);
        egui::Window::new(title).frame(frame)
    }

    pub fn submenu(self) -> SubMenu {
        SubMenu::new()
    }

    pub fn central(self) -> CentralPanel {
        CentralPanel::default_margins()
    }

    /// A small floating card of view controls pinned at `anchor`.
    pub fn navigation_card<R>(ctx: &Context, id: Id, anchor: Pos2, pivot: Align2, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let host = Container::new(ctx, Surface::Navigation);
        let shown = host.area(id).fixed_pos(finite(anchor)).pivot(pivot).show(ctx, |ui| host.navigation_body(ui, add));
        InnerResponse::new(shown.inner, shown.response)
    }

    fn navigation_body<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let t = Tokens::get();
        let frame = self.dress(Frame::new().fill(t.dialog_body).inner_margin(t.space_6), Side::Left);
        Self::show_backing(ui, frame, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = nodalia_theme::space::XS;
                add(ui)
            })
            .inner
        })
        .inner
    }

    /// A navigation card drawn where the host's `ui` stands, for contents of any height.
    ///
    /// The contents stack from the top and see all the room the host gave, so a scrolled card
    /// inside is as tall as what it holds. The response covers the card.
    pub fn navigation_contents<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let t = Tokens::get();
        let host = Container::new(ui.ctx(), Surface::Navigation);
        let frame = host.dress(Frame::new().fill(t.dialog_body).inner_margin(t.space_6), Side::Left);
        Self::show_backing(ui, frame, |ui| {
            let room = ui.available_size();
            ui.allocate_ui_with_layout(room, Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.x = nodalia_theme::space::XS;
                add(ui)
            })
            .inner
        })
    }

    /// The area left under one navigation row at the top of `bounds`.
    pub fn below_navigation_row(bounds: Rect) -> Rect {
        if !bounds.is_finite() {
            return bounds;
        }
        let t = Tokens::get();
        let row = t.control_height + 2.0 * t.space_6 + SHELL_GAP;
        let top = (bounds.top() + row).min(bounds.bottom()).max(bounds.top());
        Rect::from_min_max(egui::pos2(bounds.left(), top), bounds.max)
    }

    /// A card at `anchor` for what is selected, kept inside `bounds`.
    pub fn selection_card<R>(ctx: &Context, id: Id, anchor: Pos2, bounds: Rect, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let host = Container::new(ctx, Surface::Navigation);
        // It sits over the anchor, so it does not cover what it is about.
        let mut area = host.area(id).fixed_pos(finite(anchor)).pivot(Align2::CENTER_BOTTOM);
        if bounds.is_finite() && bounds.is_positive() {
            area = area.constrain_to(bounds);
        }
        let shown = area.show(ctx, |ui| host.navigation_body(ui, add));
        InnerResponse::new(shown.inner, shown.response)
    }
}

/// `at`, or the origin if it is not a place.
fn finite(at: Pos2) -> Pos2 {
    if at.x.is_finite() && at.y.is_finite() { at } else { Pos2::ZERO }
}

/// The second line inside an outline that some themes draw.
pub(crate) fn inset_line(painter: &Painter, rect: Rect, radius: CornerRadius, outer_stroke: f32) {
    if let Some(inset) = Tokens::get().borders.primary_inset {
        let offset = outer_stroke.max(0.0) + inset.gap.max(0.0);
        let inner = rect.shrink2(vec2(offset, offset));
        if inner.is_finite() && inner.is_positive() {
            painter.add(Shape::rect_stroke(inner, radius, inset.stroke, StrokeKind::Inside));
        }
    }
}

/// What the frame of a [`floating`] popup adds around its contents.
pub(crate) fn floating_margin(ui: &Ui) -> egui::epaint::MarginF32 {
    Frame::popup(ui.style()).total_margin()
}

/// A framed popup at `at`, above everything, that does not take the keyboard. Returns what `add`
/// returned and where the popup is.
pub(crate) fn floating<R>(ctx: &Context, id: Id, at: Pos2, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let shown = Area::new(id).order(Order::Tooltip).fixed_pos(finite(at)).constrain(true).show(ctx, |ui| {
        let frame = Frame::popup(ui.style());
        Container::show_backing(ui, frame, add).inner
    });
    (shown.inner, shown.response.rect)
}

/// A popup the click on `trigger` opens and closes, which stays open while what is inside is
/// used.
pub(crate) fn toggle<R>(trigger: &egui::Response, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    let popup = egui::Popup::from_toggle_button_response(trigger).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    BackingPopup::new(popup).show(add)
}

/// The menu a right click on `target` opens.
pub(crate) fn context_menu<R>(target: &egui::Response, id: Id, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    BackingPopup::new(egui::Popup::context_menu(target).id(id)).show(add).map(|shown| shown.inner)
}
