//! Everything that floats or docks: panels, windows, menus, tooltips and cards.
//!
//! A host says what it is, a [`Surface`], and [`Container`] decides what it looks like in the
//! workspace layout of the moment. Nothing else in the application may build one of egui's hosts,
//! so that no window forgets the layout, the blocked input or the blur.
use crate::frame::Side;
/// The area type behind a [`Container`], for the hosts that adjust one before showing it.
pub(crate) use egui::Area;
use egui::menu::SubMenu;
use egui::{
    CentralPanel, Color32, Context, CornerRadius, Frame, Id, InnerResponse, Margin, Order, Painter, Panel, Rect, Shape, Stroke, StrokeKind, Ui,
    WidgetText,
};
use torno_theme::Tokens;

mod cards;
mod feature;
mod ground;
mod layout;
mod ledger;
mod modal;
mod popup;
mod tips;

pub use feature::FeatureWindow;
pub use ground::Background;
use ground::Ground;
pub use layout::{DockEdges, Edge, LayoutMode, SHELL_GAP, input_blocked, is_canvas, set_input_blocked};
pub use modal::ModalHost;
pub use popup::BackingPopup;
pub(super) use popup::show_combo;
pub use tips::BackingTooltipExt;

/// What a host is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// A panel of the workspace: the browser, the history.
    Panel,
    /// A form of a feature, or the assistant.
    Feature,
    /// The options of a sketch.
    Palette,
    /// The ribbon and its cards.
    Chrome,
    /// The bars along the top and the bottom of the window. They are the same in every layout.
    ApplicationBar,
    /// A dialog or a window that can be moved about.
    Window,
    /// A menu, a list of completions, a name being edited.
    Popup,
    /// An editor or a readout attached to the model.
    Canvas,
    /// A notice.
    Toast,
    /// The controls of the view.
    Navigation,
    /// The status pills over the model.
    ViewportStatus,
    /// A whole page, or the model itself.
    Viewport,
    /// Something that stops the input on purpose, and so keeps its own when it is blocked.
    InputShield,
}

impl Surface {
    /// Whether it is a card when the workspace floats and part of the edge when it is docked.
    fn follows_layout(self) -> bool {
        matches!(self, Self::Panel | Self::Feature | Self::Palette | Self::Chrome)
    }

    /// A surface with fields to fill in has the outline of dialogs.
    fn is_form(self) -> bool {
        matches!(self, Self::Feature | Self::Window)
    }
}

/// How one surface is hosted.
#[derive(Clone, Copy)]
pub struct Container {
    surface: Surface,
    layout: LayoutMode,
    joined: Option<DockEdges>,
}

impl Container {
    pub fn new(ctx: &Context, surface: Surface) -> Self {
        Self::for_layout(LayoutMode::current(ctx), surface)
    }

    pub fn for_layout(layout: LayoutMode, surface: Surface) -> Self {
        Self { surface, layout, joined: None }
    }

    /// A card, whatever the layout.
    pub fn floating_card(surface: Surface) -> Self {
        Self::for_layout(LayoutMode::Floating, surface)
    }

    /// Says which of its edges touch something. The corners between them are square.
    pub fn joined(self, edges: DockEdges) -> Self {
        Self { joined: Some(edges), ..self }
    }

    pub fn floating(self) -> bool {
        self.surface.follows_layout() && self.layout == LayoutMode::Floating
    }

    fn docked(self) -> bool {
        self.surface.follows_layout() && !self.floating()
    }

    /// The room around it.
    pub fn gap(self) -> f32 {
        if self.floating() { SHELL_GAP } else { 0.0 }
    }

    /// A strip of `height` along the bottom of `available`.
    pub fn bottom_strip_rect(self, available: Rect, height: f32) -> Rect {
        let mut strip = available.shrink(self.gap());
        strip.min.y = strip.min.y.max(strip.max.y - height);
        strip
    }

    /// The surface itself. A caller may change its padding, not put another card in it.
    pub fn frame(self, ctx: &Context, fill: Color32, side: Side) -> Frame {
        let t = Tokens::get();
        let fill = self.fill(fill);
        let outline = t.primary_border(if self.surface.is_form() { t.dialog_border } else { t.border });
        if self.docked() {
            // A form or a palette hangs from one side; anything else fills its place.
            let form = matches!(self.surface, Surface::Feature | Surface::Palette);
            let edges =
                if form { DockEdges { left: side == Side::Left, right: side == Side::Right, ..DockEdges::default() } } else { DockEdges::ALL };
            let outline = if form { t.primary_border(t.dialog_border) } else { outline };
            return docked_frame(fill, outline, self.joined.unwrap_or(edges));
        }
        let flat = Frame::NONE.fill(fill);
        let card = |radius: u8| flat.stroke(outline).corner_radius(radius);
        match self.surface {
            Surface::Feature | Surface::Window | Surface::Palette => card(t.radius_xl).shadow(t.shell_shadow()),
            Surface::Panel | Surface::Chrome => card(t.radius_lg).shadow(t.shell_shadow()),
            Surface::Toast => card(t.radius_md).shadow(t.shell_shadow()),
            Surface::Navigation => card(t.radius_md),
            // As round as it is tall, with its padding.
            Surface::ViewportStatus => card((t.control_height / 2.0 + t.space_4) as u8),
            Surface::Popup => Self::popup_frame(&ctx.global_style()).fill(fill),
            Surface::ApplicationBar | Surface::Canvas | Surface::Viewport | Surface::InputShield => flat,
        }
    }

    /// `frame` for a sheet that can be dragged to the right edge and away from it.
    pub fn tool_frame(self, frame: Frame, right_docked: bool) -> Frame {
        if self.surface != Surface::Feature || self.floating() {
            return frame;
        }
        let edges = self.joined.unwrap_or(DockEdges { right: right_docked, ..DockEdges::default() });
        frame.corner_radius(edges.rounding())
    }

    /// The surface of something that lies along an edge, which when it floats is a part of a
    /// card and has no outline of its own.
    pub fn edge_frame(self, fill: Color32) -> Frame {
        let t = Tokens::get();
        let fill = self.fill(fill);
        if self.docked() { docked_frame(fill, t.primary_border(t.border), self.joined.unwrap_or(DockEdges::ALL)) } else { Frame::NONE.fill(fill) }
    }

    fn fill(self, fill: Color32) -> Color32 {
        if self.surface.follows_layout() { crate::blur::panel_fill(fill) } else { fill }
    }

    /// The surface of an editor over the drawing, in the style of what it is in.
    pub fn popup_frame(style: &egui::Style) -> Frame {
        let frame = Frame::popup(style);
        frame.stroke(Tokens::get().borders.stroke(torno_theme::BorderRole::Primary, frame.stroke))
    }

    /// The surface of a menu.
    pub fn menu_frame() -> Frame {
        let t = Tokens::get();
        let shadow = egui::Shadow { offset: [0, 14], blur: 36, spread: 0, color: t.app_bar.gamma_multiply(0.18) };
        Frame::NONE.fill(t.dialog_body).stroke(t.primary_border(t.dialog_border)).corner_radius(t.radius_xl).inner_margin(t.space_6).shadow(shadow)
    }

    /// `body` on `frame`. When it is docked, `bounds` tells which of its edges it reached.
    pub fn show_frame<R>(self, ui: &mut Ui, frame: Frame, bounds: Rect, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.show_frame_background(ui, frame, bounds, ground::background(ui.ctx(), frame), body)
    }

    pub(super) fn show_frame_background<R>(
        self,
        ui: &mut Ui,
        frame: Frame,
        bounds: Rect,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let under = background.map(|paint| (paint, ui.painter().add(Shape::Noop)));
        let mut card = frame.begin(ui);
        let inner = body(&mut card.content_ui);
        let content = card.content_ui.min_rect();
        if self.docked() {
            let reached = DockEdges::reached(card.frame.outer_rect(content), bounds);
            card.frame.corner_radius = self.joined.unwrap_or(DockEdges::ALL).and(reached).rounding();
        }
        let frame = card.frame;
        if let Some((paint, slot)) = under
            && ui.is_rect_visible(frame.widget_rect(content))
        {
            ui.painter().set(slot, paint(ui.painter(), frame, content, Shape::Noop));
        }
        let response = card.end(ui);
        Self::paint_inset(ui.painter(), response.rect - frame.outer_margin, frame);
        InnerResponse { inner, response }
    }

    /// `body` on `frame` inside something else, with the blur a translucent fill needs.
    pub fn show_backing<R>(ui: &mut Ui, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let ground = Ground::for_frame(ui, frame);
        let mut card = frame.begin(ui);
        let inner = body(&mut card.content_ui);
        ground.fill(ui.painter(), frame, card.content_ui.min_rect());
        InnerResponse { inner, response: card.end(ui) }
    }

    pub fn show_central<R>(ui: &mut Ui, panel: CentralPanel, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let ground = Ground::for_frame(ui, frame);
        panel.frame(frame).show(ui, |ui| ground.under(ui, body))
    }

    /// Paints a card around `content` whose shape was kept free with `slot`.
    pub fn set_backing(painter: &Painter, slot: egui::layers::ShapeIdx, frame: Frame, content: Rect) {
        painter.set(slot, crate::blur::decorate(painter, frame, content, frame.paint(content)));
    }

    /// Paints a card around `content`.
    pub fn paint_frame(painter: &Painter, frame: Frame, content: Rect) {
        painter.add(crate::blur::decorate(painter, frame, content, frame.paint(content)));
        Self::paint_inset(painter, frame.widget_rect(content), frame);
    }

    /// [`Self::paint_frame`] without what the theme draws inside the outline.
    pub fn paint_background(self, painter: &Painter, frame: Frame, content: Rect) {
        painter.add(crate::blur::decorate(painter, frame, content, frame.paint(content)));
    }

    /// Draws what the theme has inside a surface's outline, once the content of `ui` is there.
    pub fn finish_content(ui: &Ui, frame: Frame) {
        Self::paint_inset(ui.painter(), frame.widget_rect(ui.min_rect()), frame);
    }

    /// What some themes draw inside an outline: a bevel, or a second line. It takes no room.
    pub fn paint_inset(painter: &Painter, widget: Rect, frame: Frame) {
        // The painter is usually clipped to the content, and this goes in the padding.
        Self::paint_inset_clipped(painter, widget, frame, painter.ctx().content_rect());
    }

    /// [`Self::paint_inset`] for a card that `outer_clip` may show only a part of.
    pub fn paint_inset_clipped(painter: &Painter, widget: Rect, frame: Frame, outer_clip: Rect) {
        let borders = Tokens::get().borders;
        let mut painter = painter.clone();
        painter.set_clip_rect(widget.intersect(painter.ctx().content_rect()).intersect(outer_clip));
        if let Some(bevel) = borders.bevel {
            bevel.paint(&painter, widget, frame.corner_radius, false, true);
        }
        let Some(line) = borders.primary_inset.filter(|line| line.stroke.width > 0.0) else { return };
        let depth = frame.stroke.width + line.gap;
        let rect = widget.shrink(depth);
        if rect.is_finite() && rect.size().min_elem() > 2.0 * line.stroke.width {
            painter.rect_stroke(rect, frame.corner_radius - CornerRadius::same(depth.ceil() as u8), line.stroke, StrokeKind::Inside);
        }
    }

    pub fn area(self, id: Id) -> egui::Area {
        if self.surface == Surface::Canvas {
            layout::remember_canvas(id);
        }
        // Panels and the status pills stay under the windows even after a click on them.
        let low = matches!(self.surface, Surface::Panel | Surface::ViewportStatus);
        egui::Area::new(id).enabled(self.takes_input()).order(if low { Order::Background } else { Order::Middle })
    }

    /// A panel along `edge`; `salt` tells it from the others of the same parent.
    pub fn edge(self, salt: impl egui::AsIdSalt, edge: Edge) -> Panel {
        let panel = match edge {
            Edge::Left => Panel::left(salt),
            Edge::Right => Panel::right(salt),
            Edge::Top => Panel::top(salt),
            Edge::Bottom => Panel::bottom(salt),
        };
        // Its own outline is the line.
        if self.docked() { panel.show_separator_line(false) } else { panel }
    }

    pub fn show_edge<R>(self, ui: &mut Ui, panel: Panel, frame: Frame, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let background = ground::background(ui.ctx(), frame);
        Self::show_edge_background(ui, panel, frame, background, body)
    }

    pub fn show_edge_background<R>(
        ui: &mut Ui,
        panel: Panel,
        frame: Frame,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let under = background.map(|paint| (paint, ui.painter().add(Shape::Noop)));
        let mut drawn = None;
        let shown = panel.frame(frame).show(ui, |ui| {
            // Taken now: the body may narrow its clip or fade.
            let painter = ui.painter().clone();
            let inner = body(ui);
            drawn = Some((painter, ui.min_rect()));
            inner
        });
        if let (Some((paint, slot)), Some((painter, content))) = (under, drawn)
            && ground::shows(&painter, frame.widget_rect(content))
        {
            painter.set(slot, paint(&painter, frame, content, Shape::Noop));
        }
        shown
    }

    pub fn window<'a>(self, title: impl Into<WidgetText>) -> egui::Window<'a> {
        egui::Window::new(title).enabled(self.takes_input())
    }

    pub fn submenu(self) -> SubMenu {
        SubMenu::new()
    }

    pub fn central(self) -> CentralPanel {
        CentralPanel::default()
    }

    fn takes_input(self) -> bool {
        self.surface == Surface::InputShield || !input_blocked()
    }
}

/// A surface against an edge. Neighbours share one line: the outline of the left and the top is
/// drawn over what is before it, and of the right and the bottom inside its own place.
fn docked_frame(fill: Color32, outline: Stroke, edges: DockEdges) -> Frame {
    let over = -(outline.width.ceil() as i8);
    let margin = Margin { left: over, top: over, right: 0, bottom: 0 };
    Frame::NONE.fill(fill).stroke(outline).outer_margin(margin).corner_radius(edges.rounding())
}

#[cfg(test)]
#[path = "container_tests.rs"]
mod tests;
